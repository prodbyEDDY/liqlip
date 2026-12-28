# Security policy

A clipboard manager sees passwords, keys and personal data, so security reports are taken
seriously.

## Reporting a vulnerability

**Please don't open a public issue.** Report the problem privately through GitHub: go to the
repository's **Security** tab and choose **Report a vulnerability**.

Include:
- the Liqlip version (Settings → About Liqlip) and your Windows version;
- what an attacker could do, and the steps to reproduce it;
- a proof of concept, if you have one.

You will get a reply within a week. Once a fix is released, you will be credited unless you
prefer not to be.

## Scope

Examples of issues that matter:
- clipboard content that should have been excluded by a privacy marker, the ignore list or the
  secret detector, but was saved;
- clipboard content written to logs, or left on disk after a deletion;
- an API key or dictated text in logs, backups or error messages, or sent to any host other than
  the one of the chosen service (listed below);
- input sent to a window other than the confirmed paste target;
- a way for web content in Liqlip's windows to reach the IPC layer or the file system.

## What leaves the computer

Liqlip goes online to look for updates, to download the dictation model on the first launch, and once to count the
install:
- **Updates.** From 1.3.1 on, Liqlip fetches one small file with the number of the latest version from
  GitHub once a day (Settings → About turns it off); older versions do it only when you press **Check**.
  The request says nothing about you; like any server, GitHub sees the IP address it came from. An
  update is downloaded only when you say so and is installed only with our signature.
- **The install counter.** From 1.4.0 on, a new copy downloads `installed.txt` of the release
  [`installs`](https://github.com/prodbyEDDY/liqlip/releases/tag/installs) once, at least a minute after
  the first setup is finished; GitHub's number of downloads of that file is all we see. The request has no
  ID, no version and nothing about you or the computer; GitHub sees the IP address. Updates are not
  counted. Turn it off in the first setup or in Settings → Privacy.
- **Speech models.** The first launch downloads a small one, others only when you ask. Nothing about you is sent.
- **AI cleanup** (optional, needs your own API key) sends the recognized text of a dictation, your
  instructions and your vocabulary over HTTPS to the one service you chose: `api.anthropic.com`,
  `api.openai.com`, `generativelanguage.googleapis.com`, `api.deepseek.com` or `openrouter.ai`. What the
  service does with the text is up to its own terms. Audio,
  clipboard history and screenshots are never sent. Opening the connection early sends no text and
  no key.
- **Changing the selected text by voice** uses the same service and key. Only when you hold its key, the
  text selected at that moment, your spoken request as text and your vocabulary are sent.

**AI agents on the same computer** (Settings → MCP, on by default). Liqlip adds a server named `liqlip` to the settings
of Claude Code and Codex, so that they can have a recording transcribed. Liqlip itself sends nothing: the file stays,
and the agent that asked gets the text, which it usually passes to its own AI service. There is no network port:
agents start `liqlip --mcp` and it talks to the app over a named pipe of the current user (a socket on a Mac). An
agent can only have files transcribed and save a transcript as a new `.txt`, `.md` or `.srt` file; clipboard history,
dictations and settings are out of its reach.

API keys are encrypted with Windows DPAPI for the current user (on a Mac they are in the Keychain), are never shown again in full,
and are kept out of settings, backups and logs.

## Supported versions

Only the latest release receives fixes.
