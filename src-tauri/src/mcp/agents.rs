//! Liqlip in the settings of the agents. There is no common place where agents look for servers:
//! each has a file of its own, and Liqlip adds one entry to it, `liqlip`, and changes nothing else.
//!
//! - **Claude Code**: `mcpServers` of `~/.claude.json` (user scope, every project).
//!   https://code.claude.com/docs/en/mcp
//! - **Codex** (CLI, IDE extension, desktop app): `[mcp_servers.liqlip]` of `~/.codex/config.toml`.
//!   https://learn.chatgpt.com/docs/extend/mcp
//!
//! An entry the user takes out of such a file stays out: `mcp.json` in the data folder remembers
//! where Liqlip has already been seen. A file that cannot be read as what it should be is not touched.

use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::value::RawValue;

use super::{link, FLAG};
use crate::model::{McpAgent, McpAgentLink, McpAgentState};

const NAME: &str = "liqlip";
const MARKS: &str = "mcp.json";
pub const ALL: [McpAgent; 2] = [McpAgent::ClaudeCode, McpAgent::Codex];

/// Where the agents keep their settings.
pub struct Homes {
    pub home: PathBuf,
    /// `CLAUDE_CONFIG_DIR`, `CODEX_HOME`
    pub claude: Option<PathBuf>,
    pub codex: Option<PathBuf>,
}

impl Homes {
    pub fn of_user() -> Option<Homes> {
        let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        Some(Homes { home: std::env::home_dir()?, claude: var("CLAUDE_CONFIG_DIR"), codex: var("CODEX_HOME") })
    }

    /// The file to write to; `None` = the agent is not on this computer (or was never started).
    fn file(&self, agent: McpAgent) -> Option<PathBuf> {
        match agent {
            McpAgent::ClaudeCode => {
                let folder = self.claude.clone().unwrap_or_else(|| self.home.join(".claude"));
                // An early version kept it there, and Claude Code still prefers that file.
                let old = folder.join(".config.json");
                let new = self.claude.as_ref().unwrap_or(&self.home).join(".claude.json");
                let filled = |p: &Path| fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0);
                [old, new].into_iter().find(|p| filled(p))
            }
            McpAgent::Codex => {
                let folder = self.codex.clone().unwrap_or_else(|| self.home.join(".codex"));
                folder.is_dir().then(|| folder.join("config.toml"))
            }
        }
    }
}

/// What to do about the agents.
pub struct Wish<'a> {
    /// The setting: Liqlip has to be there, or must not.
    pub on: bool,
    /// Only look: this copy of Liqlip will not stay where it is (a debug build, a disk image).
    pub look_only: bool,
    /// The user asks for this one again after taking Liqlip out of it.
    pub again: Option<McpAgent>,
    pub exe: &'a str,
}

/// Brings the settings of every agent in line with the wish.
pub fn sync(homes: &Homes, data: &Path, wish: &Wish) -> Vec<McpAgentLink> {
    let before = marks(data);
    let mut seen = before.clone();
    let links = ALL
        .into_iter()
        .map(|agent| {
            let mut known = seen.contains(&agent) && wish.again != Some(agent);
            let state = one(homes, agent, wish, &mut known).unwrap_or_else(|e| {
                crate::logx::warn("mcp", &format!("{agent:?}: {e}"));
                McpAgentState::Failed
            });
            seen.retain(|a| *a != agent);
            if known {
                seen.push(agent);
            }
            McpAgentLink { agent, state }
        })
        .collect();
    if seen != before {
        if let Err(e) = mark(data, &seen) {
            crate::logx::warn("mcp", &format!("{MARKS}: {e}"));
        }
    }
    links
}

/// The agents Liqlip has been seen in.
fn marks(data: &Path) -> Vec<McpAgent> {
    fs::read(data.join(MARKS)).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default()
}

fn mark(data: &Path, seen: &[McpAgent]) -> Result<(), String> {
    let raw = serde_json::to_vec(seen).map_err(|e| e.to_string())?;
    crate::fsx::write_atomic(&data.join(MARKS), &raw)
}

fn one(homes: &Homes, agent: McpAgent, wish: &Wish, seen: &mut bool) -> Result<McpAgentState, String> {
    let Some(file) = homes.file(agent) else {
        *seen = false; // installed again some day, it gets Liqlip again
        return Ok(McpAgentState::Missing);
    };
    let found = find(agent, &read(&file)?)?;
    let there = matches!(&found, Found::Ours(exe) if exe == wish.exe);
    Ok(match (wish.on, found) {
        (true, _) if there => {
            *seen = true;
            McpAgentState::Connected
        }
        (true, Found::Foreign) => return Err("another server is called liqlip there".into()),
        (true, Found::Nothing) if *seen || wish.look_only => McpAgentState::Disconnected,
        (true, _) if wish.look_only => McpAgentState::Connected,
        (true, _) => {
            change(agent, &file, |text| put(agent, text, wish.exe))?;
            McpAgentState::Connected
        }
        (false, found) => {
            if matches!(found, Found::Ours(_)) && !wish.look_only {
                change(agent, &file, |text| take(agent, text))?;
            }
            *seen = false;
            McpAgentState::Off
        }
    })
}

/// `liqlip --mcp-forget`: the uninstaller.
pub fn forget() {
    if let (Some(homes), Some(data)) = (Homes::of_user(), link::data_dir()) {
        forget_in(&homes, &data);
    }
}

/// The next install connects the agents again, except those the user took Liqlip out of.
fn forget_in(homes: &Homes, data: &Path) {
    let mut seen = marks(data);
    for agent in ALL {
        let Some(file) = homes.file(agent) else { continue };
        let done = read(&file).and_then(|text| match find(agent, &text)? {
            Found::Ours(_) => {
                seen.retain(|a| *a != agent);
                change(agent, &file, |text| take(agent, text))
            }
            _ => Ok(()),
        });
        if let Err(e) = done {
            eprintln!("liqlip: {agent:?}: {e}");
        }
    }
    // The folder is there when the app has ever run; without it there is nothing to remember.
    if data.is_dir() {
        let _ = mark(data, &seen);
    }
}

/// The entry for an agent that is not here, the way most of them want it.
pub fn sample(exe: &str) -> String {
    format!("{:#}", serde_json::json!({ "mcpServers": { NAME: { "command": exe, "args": [FLAG] } } }))
}

// ── the entry ───────────────────────────────────────────────────────────────

#[derive(Debug, PartialEq)]
enum Found {
    Nothing,
    /// Written by Liqlip, for the program at this path.
    Ours(String),
    Foreign,
}

fn found(command: Option<&str>, first_arg: Option<&str>) -> Found {
    match command {
        // By hand, not `Path::file_stem`: it does not know `\` everywhere.
        Some(exe) if first_arg == Some(FLAG) && exe.rsplit(['/', '\\']).next().is_some_and(|f| f.to_lowercase().trim_end_matches(".exe") == NAME) => Found::Ours(exe.into()),
        _ => Found::Foreign,
    }
}

fn find(agent: McpAgent, text: &str) -> Result<Found, String> {
    match agent {
        McpAgent::ClaudeCode => {
            #[derive(Deserialize)]
            struct Entry {
                command: Option<String>,
                #[serde(default)]
                args: Vec<String>,
            }
            let Some(servers) = Object::parse(text)?.member("mcpServers")? else { return Ok(Found::Nothing) };
            let Some(raw) = servers.get(NAME) else { return Ok(Found::Nothing) };
            Ok(serde_json::from_str::<Entry>(raw.get()).map_or(Found::Foreign, |e| found(e.command.as_deref(), e.args.first().map(String::as_str))))
        }
        McpAgent::Codex => {
            let doc = toml(text)?;
            let Some(entry) = doc.get("mcp_servers").and_then(|s| s.get(NAME)) else { return Ok(Found::Nothing) };
            let first = entry.get("args").and_then(|a| a.as_array()).and_then(|a| a.get(0)).and_then(|a| a.as_str());
            Ok(found(entry.get("command").and_then(|c| c.as_str()), first))
        }
    }
}

/// The text with Liqlip in it. An entry that is there keeps what the user has added to it.
fn put(agent: McpAgent, text: &str, exe: &str) -> Result<String, String> {
    match agent {
        McpAgent::ClaudeCode => {
            let mut top = Object::parse(text)?;
            let mut servers = top.member("mcpServers")?.unwrap_or_default();
            let mut entry = servers.member(NAME)?.unwrap_or_else(|| {
                let mut new = Object::default();
                new.set("type", &"stdio");
                new.set("command", &exe);
                new.set("args", &[FLAG]);
                new.set("env", &serde_json::json!({}));
                new
            });
            entry.set("command", &exe);
            servers.set_raw(NAME, entry.render(2));
            top.set_raw("mcpServers", servers.render(1));
            Ok(top.around(text))
        }
        McpAgent::Codex => {
            let mut doc = toml(text)?;
            let servers = doc.entry("mcp_servers").or_insert_with(|| {
                let mut table = toml_edit::Table::new();
                table.set_implicit(true); // no empty [mcp_servers] line
                toml_edit::Item::Table(table)
            });
            let servers = servers.as_table_like_mut().ok_or("mcp_servers is not a table")?;
            match servers.get_mut(NAME).and_then(|e| e.as_table_like_mut()) {
                Some(entry) => {
                    entry.insert("command", toml_edit::value(exe));
                }
                None => {
                    let mut entry = toml_edit::Table::new();
                    entry.insert("command", toml_edit::value(exe));
                    entry.insert("args", toml_edit::value(toml_edit::Array::from_iter([FLAG])));
                    servers.insert(NAME, toml_edit::Item::Table(entry));
                }
            }
            Ok(written(&doc, text))
        }
    }
}

fn take(agent: McpAgent, text: &str) -> Result<String, String> {
    match agent {
        McpAgent::ClaudeCode => {
            let mut top = Object::parse(text)?;
            let mut servers = top.member("mcpServers")?.unwrap_or_default();
            servers.0.retain(|(k, _)| k != NAME);
            top.set_raw("mcpServers", servers.render(1));
            Ok(top.around(text))
        }
        McpAgent::Codex => {
            let mut doc = toml(text)?;
            if let Some(servers) = doc.get_mut("mcp_servers").and_then(|s| s.as_table_like_mut()) {
                servers.remove(NAME);
            }
            Ok(written(&doc, text))
        }
    }
}

fn toml(text: &str) -> Result<toml_edit::DocumentMut, String> {
    text.parse().map_err(|_| "not TOML".into()) // the error quotes the file: not for the log
}

/// `toml_edit` ends every line with `\n`; a file from Notepad stays the way it is.
fn written(doc: &toml_edit::DocumentMut, old: &str) -> String {
    let new = doc.to_string();
    if old.contains("\r\n") { new.replace("\r\n", "\n").replace('\n', "\r\n") } else { new }
}

/// A JSON object whose values stay the text they were: numbers, order and escapes of a file that
/// belongs to somebody else come out as they went in.
#[derive(Default)]
struct Object(Vec<(String, Box<RawValue>)>);

impl<'de> Deserialize<'de> for Object {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Object, D::Error> {
        struct Members;
        impl<'de> Visitor<'de> for Members {
            type Value = Object;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Object, A::Error> {
                let mut out = Vec::new();
                while let Some(member) = map.next_entry()? {
                    out.push(member);
                }
                Ok(Object(out))
            }
        }
        d.deserialize_map(Members)
    }
}

impl Object {
    fn parse(text: &str) -> Result<Object, String> {
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("not a JSON object, line {}", e.line()))
    }

    /// The last one of a name counts, as in JavaScript.
    fn get(&self, key: &str) -> Option<&RawValue> {
        self.0.iter().rev().find(|(k, _)| k == key).map(|(_, v)| &**v)
    }

    /// A member that is an object itself; `null` = there is none.
    fn member(&self, key: &str) -> Result<Option<Object>, String> {
        self.get(key).filter(|v| v.get() != "null").map(|v| Object::parse(v.get()).map_err(|_| format!("{key} is not an object"))).transpose()
    }

    fn set(&mut self, key: &str, value: &impl serde::Serialize) {
        self.set_raw(key, serde_json::to_string(value).expect("plain data"));
    }

    fn set_raw(&mut self, key: &str, json: String) {
        let raw = RawValue::from_string(json).expect("written by us");
        match self.0.iter_mut().rev().find(|(k, _)| k == key) {
            Some((_, v)) => *v = raw,
            None => self.0.push((key.into(), raw)),
        }
    }

    /// Two spaces a level, as the agents write it.
    fn render(&self, depth: usize) -> String {
        if self.0.is_empty() {
            return "{}".into();
        }
        let pad = "  ".repeat(depth);
        let members: Vec<String> = self.0.iter().map(|(k, v)| format!("{pad}  {}: {}", serde_json::Value::from(k.as_str()), v.get())).collect();
        format!("{{\n{}\n{pad}}}", members.join(",\n"))
    }

    /// The whole file, with what stood before and after the object.
    fn around(&self, text: &str) -> String {
        let bom = if text.starts_with('\u{feff}') { "\u{feff}" } else { "" };
        format!("{bom}{}{}", self.render(0), &text[text.trim_end().len()..])
    }
}

// ── the file ────────────────────────────────────────────────────────────────

/// A file that is not there yet is an empty one.
fn read(file: &Path) -> Result<String, String> {
    match fs::read(file) {
        Ok(raw) => String::from_utf8(raw).map_err(|_| "not UTF-8".into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("read: {e}")),
    }
}

/// Reads, changes and writes the file as one step for everybody who keeps to the lock.
fn change(agent: McpAgent, file: &Path, edit: impl Fn(&str) -> Result<String, String>) -> Result<(), String> {
    let _lock = match agent {
        McpAgent::ClaudeCode => Some(Lock::take(file)?),
        McpAgent::Codex => None, // Codex has none
    };
    let old = read(file)?;
    let new = edit(&old)?;
    if new == old {
        return Ok(());
    }
    // What goes into somebody else's file has to be readable for them.
    find(agent, &new)?;
    replace(file, new.as_bytes()).map_err(|e| format!("write: {e}"))
}

/// Claude Code writes this file all the time and guards it with a folder `<file>.lock`; one that is
/// old was left by a process that died (npm `proper-lockfile`, seen in 2.1.358).
struct Lock(PathBuf);

impl Lock {
    fn take(file: &Path) -> Result<Lock, String> {
        let mut name = file.as_os_str().to_owned();
        name.push(".lock");
        let path = PathBuf::from(name);
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Lock(path)),
                Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(format!("lock: {e}")),
                Err(_) => {}
            }
            let age = fs::metadata(&path).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
            if age.is_some_and(|a| a > Duration::from_secs(60)) {
                let _ = fs::remove_dir(&path);
            } else if Instant::now() >= until {
                return Err("busy".into());
            } else {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}

/// In one step, so that a crash or a full disk never leaves half a file. A link is followed, the
/// rights stay: such a file holds keys, and nobody else may read it.
fn replace(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let real = fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let rights = fs::metadata(&real).ok().map(|m| m.permissions());
    if rights.as_ref().is_some_and(|r| r.readonly()) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut name = real.as_os_str().to_owned();
    name.push(format!(".liqlip-{}", std::process::id()));
    let temp = PathBuf::from(name);
    let write = || {
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut out = options.open(&temp)?;
        out.write_all(bytes)?;
        out.sync_all()?;
        drop(out);
        if let Some(rights) = rights {
            fs::set_permissions(&temp, rights)?;
        }
        // Windows: an antivirus or the agent may be reading it this very moment.
        let mut tries = 0;
        loop {
            match fs::rename(&temp, &real) {
                Err(_) if cfg!(windows) && tries < 10 => std::thread::sleep(Duration::from_millis(50)),
                done => return done,
            }
            tries += 1;
        }
    };
    let done = write();
    if done.is_err() {
        let _ = fs::remove_file(&temp);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Users\Иван\AppData\Local\Liqlip\liqlip.exe";

    /// As Claude Code writes it, with things `serde_json::Value` would not give back.
    const CLAUDE: &str = r#"{
  "numStartups": 12,
  "lastCost": 1.0,
  "big": 123456789012345678901234567890,
  "cut": "\ud83d",
  "projects": {
    "C:/Код": {
      "allowedTools": [],
      "mcpServers": {}
    }
  },
  "mcpServers": {
    "github": {
      "type": "http",
      "url": "https://api.example.com/mcp"
    }
  },
  "userID": "abc"
}"#;

    struct Place(PathBuf);
    impl Place {
        fn new(name: &str) -> Place {
            let dir = std::env::temp_dir().join(format!("liqlip-mcp-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(dir.join("data")).unwrap();
            Place(dir)
        }
        fn sync(&self, on: bool, exe: &str, again: Option<McpAgent>) -> [McpAgentState; 2] {
            let homes = Homes { home: self.0.clone(), claude: None, codex: None };
            let links = sync(&homes, &self.0.join("data"), &Wish { on, look_only: false, again, exe });
            [links[0].state, links[1].state]
        }
        fn write(&self, file: &str, text: &str) {
            fs::create_dir_all(self.0.join(file).parent().unwrap()).unwrap();
            fs::write(self.0.join(file), text).unwrap();
        }
        fn read(&self, file: &str) -> String {
            fs::read_to_string(self.0.join(file)).unwrap()
        }
    }
    impl Drop for Place {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    use McpAgentState::*;

    #[test]
    fn only_our_entry_changes() {
        let new = put(McpAgent::ClaudeCode, CLAUDE, EXE).unwrap();
        assert_eq!(find(McpAgent::ClaudeCode, &new).unwrap(), Found::Ours(EXE.into()));
        let added = ",\n    \"liqlip\": {\n      \"type\": \"stdio\",\n      \"command\": \"C:\\\\Users\\\\Иван\\\\AppData\\\\Local\\\\Liqlip\\\\liqlip.exe\",\n      \"args\": [\"--mcp\"],\n      \"env\": {}\n    }";
        assert_eq!(new.replace(added, ""), CLAUDE, "the rest is the same to the last character");
        assert_eq!(take(McpAgent::ClaudeCode, &new).unwrap(), CLAUDE);

        let bare = put(McpAgent::ClaudeCode, "\u{feff}{}\r\n", EXE).unwrap();
        assert!(bare.starts_with("\u{feff}{\n  \"mcpServers\"") && bare.ends_with("}\r\n"), "{bare}");
        for broken in ["", "[]", "{", r#"{"mcpServers": []}"#] {
            assert!(put(McpAgent::ClaudeCode, broken, EXE).is_err(), "{broken}");
        }
        assert!(put(McpAgent::ClaudeCode, r#"{"mcpServers": null}"#, EXE).is_ok());
    }

    #[test]
    fn a_config_of_codex_keeps_its_comments() {
        let old = "# my settings\nmodel = \"gpt\"  # the good one\n\n[mcp_servers.docs]\ncommand = \"npx\"\n\n[projects.'C:\\Код']\ntrust_level = \"trusted\"\n";
        let new = put(McpAgent::Codex, old, EXE).unwrap();
        assert_eq!(find(McpAgent::Codex, &new).unwrap(), Found::Ours(EXE.into()));
        assert!(old.lines().all(|l| new.contains(l)), "{new}");
        assert_eq!(take(McpAgent::Codex, &new).unwrap(), old);

        let fresh = put(McpAgent::Codex, "", EXE).unwrap();
        assert!(fresh.starts_with("[mcp_servers.liqlip]\n"), "{fresh}");
        assert_eq!(take(McpAgent::Codex, &fresh).unwrap(), "");
        let inline = put(McpAgent::Codex, "mcp_servers = { a = { command = \"b\" } }\n", EXE).unwrap();
        assert_eq!(find(McpAgent::Codex, &inline).unwrap(), Found::Ours(EXE.into()), "{inline}");
        let windows = put(McpAgent::Codex, "a = 1\r\n[b]\r\nc = 2\r\n", EXE).unwrap();
        assert!(windows.contains("a = 1\r\n[b]\r\nc = 2\r\n"), "{windows:?}");
        assert!(put(McpAgent::Codex, "\u{feff}a = 1\n", EXE).unwrap().contains("a = 1\n"));
        assert!(put(McpAgent::Codex, "a = ", EXE).is_err());
    }

    #[test]
    fn agents_get_liqlip_and_lose_it_with_the_setting() {
        let p = Place::new("switch");
        assert_eq!(p.sync(true, EXE, None), [Missing, Missing], "nothing is created for an agent that is not here");
        assert!(!p.0.join(".claude.json").exists() && !p.0.join(".codex").exists());

        p.write(".claude.json", CLAUDE);
        fs::create_dir(p.0.join(".codex")).unwrap();
        assert_eq!(p.sync(true, EXE, None), [Connected, Connected]);
        assert!(p.read(".claude.json").contains("\"liqlip\"") && p.read(".codex/config.toml").contains("[mcp_servers.liqlip]"));
        assert!(!p.0.join(".claude.json.lock").exists());

        assert_eq!(p.sync(false, EXE, None), [Off, Off]);
        assert_eq!((p.read(".claude.json").as_str(), p.read(".codex/config.toml").as_str()), (CLAUDE, ""));
        assert_eq!(p.sync(true, EXE, None), [Connected, Connected], "back with the switch");
    }

    #[test]
    fn what_the_user_took_out_stays_out() {
        let p = Place::new("taken");
        p.write(".claude.json", CLAUDE);
        assert_eq!(p.sync(true, EXE, None)[0], Connected);
        p.write(".claude.json", CLAUDE); // lost right away: Claude Code wrote the file at the same time
        assert_eq!(p.sync(true, EXE, None)[0], Connected);
        assert_eq!(p.sync(true, EXE, None)[0], Connected, "seen");
        p.write(".claude.json", CLAUDE);
        assert_eq!(p.sync(true, EXE, None)[0], Disconnected);
        assert_eq!(p.read(".claude.json"), CLAUDE);
        assert_eq!(p.sync(true, EXE, Some(McpAgent::Codex))[0], Disconnected, "another one was meant");
        assert_eq!(p.sync(true, EXE, Some(McpAgent::ClaudeCode))[0], Connected, "asked for again");
    }

    #[test]
    fn a_new_install_connects_all_but_what_the_user_took_out() {
        let p = Place::new("forget");
        p.write(".claude.json", CLAUDE);
        fs::create_dir(p.0.join(".codex")).unwrap();
        p.sync(true, EXE, None);
        assert_eq!(p.sync(true, EXE, None), [Connected, Connected]);
        p.write(".codex/config.toml", "");
        forget_in(&Homes { home: p.0.clone(), claude: None, codex: None }, &p.0.join("data"));
        assert_eq!(p.read(".claude.json"), CLAUDE);
        assert_eq!(p.sync(true, EXE, None), [Connected, Disconnected]);
    }

    #[test]
    fn a_moved_app_is_followed_and_a_foreign_entry_is_left_alone() {
        let p = Place::new("moved");
        p.write(".claude.json", r#"{"mcpServers": {"liqlip": {"command": "D:\\Old\\Liqlip.exe", "args": ["--mcp"], "timeout": 5000}}}"#);
        p.write(".codex/config.toml", "[mcp_servers.liqlip]\ncommand = \"node\"\nargs = [\"mine.js\"]\n");
        assert_eq!(p.sync(true, EXE, None), [Connected, Failed]);
        let claude = p.read(".claude.json");
        assert!(claude.contains("Иван") && claude.contains("5000") && !claude.contains("Old"), "{claude}");
        assert!(p.read(".codex/config.toml").contains("mine.js"));
        assert_eq!(p.sync(false, EXE, None), [Off, Off]);
        assert!(p.read(".codex/config.toml").contains("mine.js"));
    }

    #[test]
    fn a_broken_file_is_not_touched() {
        let p = Place::new("broken");
        p.write(".claude.json", "{ \"a\": ");
        p.write(".codex/config.toml", "a = [");
        assert_eq!(p.sync(true, EXE, None), [Failed, Failed]);
        assert_eq!((p.read(".claude.json").as_str(), p.read(".codex/config.toml").as_str()), ("{ \"a\": ", "a = ["));
    }

    #[test]
    fn waits_for_claude_code_to_finish_writing() {
        let p = Place::new("lock");
        p.write(".claude.json", CLAUDE);
        let lock = p.0.join(".claude.json.lock");
        fs::create_dir(&lock).unwrap();
        let held = lock.clone();
        let other = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            fs::remove_dir(held).unwrap();
        });
        let begun = Instant::now();
        assert_eq!(p.sync(true, EXE, None)[0], Connected);
        assert!(begun.elapsed() >= Duration::from_millis(250));
        other.join().unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn a_link_stays_a_link_and_the_rights_stay_the_same() {
        use std::os::unix::fs::PermissionsExt;
        let p = Place::new("link");
        p.write("dotfiles/claude.json", CLAUDE);
        fs::set_permissions(p.0.join("dotfiles/claude.json"), fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(p.0.join("dotfiles/claude.json"), p.0.join(".claude.json")).unwrap();
        assert_eq!(p.sync(true, EXE, None)[0], Connected);
        assert!(fs::symlink_metadata(p.0.join(".claude.json")).unwrap().is_symlink());
        let real = p.0.join("dotfiles/claude.json");
        assert!(fs::read_to_string(&real).unwrap().contains("liqlip"));
        assert_eq!(fs::metadata(real).unwrap().permissions().mode() & 0o777, 0o600);
    }
}
