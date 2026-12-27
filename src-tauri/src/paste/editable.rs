//! Is there a text field under the caret? (docs/dictation.md §3.10)
//!
//! A paste into a page, a list or a button is accepted by the system and goes nowhere, so the
//! focused element is asked what it is: UI Automation on Windows, Accessibility on a Mac. The two
//! answers do not weigh the same: "no" for a real field would keep a text out of it, so only what
//! certainly takes no text is [`Field::No`], and everything unclear is pasted into as before.

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    Yes,
    No,
    /// The app does not say, or not in time.
    Unknown,
}

/// A hung app must not hold up the text.
const LIMIT: Duration = Duration::from_millis(400);
/// A browser builds its tree when it is first asked; until then the focus may be on the page.
const AGAIN: Duration = Duration::from_millis(80);

/// Certainly nothing to type into in the window in front. Blocking (≤ 1 s, usually 10 ms).
pub(crate) fn nowhere() -> bool {
    if ask() != Field::No {
        return false;
    }
    std::thread::sleep(AGAIN);
    ask() == Field::No
}

/// Ask once ahead of time: browsers and Electron apps switch their accessibility on at the first
/// question, and by the end of the speech the answer is there. Returns at once.
pub(crate) fn warm() {
    let _ = std::thread::Builder::new().name("liqlip-field-warm".into()).spawn(ask);
}

/// On a thread of its own: the question may outlive the wait.
fn ask() -> Field {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let spawned = std::thread::Builder::new().name("liqlip-field".into()).spawn(move || {
        let _ = tx.send(imp::focused());
    });
    if spawned.is_err() {
        return Field::Unknown;
    }
    rx.recv_timeout(LIMIT).unwrap_or(Field::Unknown)
}

#[cfg(windows)]
mod imp {
    use super::Field;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::UI::Accessibility::*;

    /// Milliseconds an app gets for one answer.
    const TIMEOUT: u32 = 300;

    pub fn focused() -> Field {
        // SAFETY: COM is initialized and balanced on this thread; every interface is dropped
        // inside `look`, before `CoUninitialize`.
        unsafe {
            let init = CoInitializeEx(None, COINIT_MULTITHREADED);
            let field = look().unwrap_or(Field::Unknown);
            if init.is_ok() {
                CoUninitialize();
            }
            field
        }
    }

    /// https://learn.microsoft.com/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomation-getfocusedelement
    unsafe fn look() -> windows::core::Result<Field> {
        let uia: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        uia.SetAutoSetFocus(false)?;
        uia.SetConnectionTimeout(TIMEOUT)?;
        uia.SetTransactionTimeout(TIMEOUT)?;
        let e = uia.GetFocusedElement()?;
        // An absent pattern is an error here: the pointer is null.
        let value: Option<IUIAutomationValuePattern> = e.GetCurrentPatternAs(UIA_ValuePatternId).ok();
        let read_only = value.and_then(|v| v.CurrentIsReadOnly().ok()).map(|b| b.as_bool());
        let field = judge(e.CurrentControlType()?, read_only);
        // Rich editors live in a frame whose whole page is editable: the page has the focus and
        // calls itself read-only, but the text at its caret does not.
        if field == Field::No && e.CurrentControlType()? == UIA_DocumentControlTypeId && editable_page(&e) {
            return Ok(Field::Yes);
        }
        Ok(field)
    }

    /// https://learn.microsoft.com/windows/win32/winauto/uiauto-textattribute-ids (IsReadOnly)
    unsafe fn editable_page(e: &IUIAutomationElement) -> bool {
        let takes_text = |r: IUIAutomationTextRange| {
            // Mixed or unsupported is an object, not a boolean.
            r.GetAttributeValue(UIA_IsReadOnlyAttributeId).is_ok_and(|v| bool::try_from(&v) == Ok(false))
        };
        let Ok(text) = e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) else { return false };
        text.GetSelection().and_then(|s| s.GetElement(0)).is_ok_and(takes_text) || text.DocumentRange().is_ok_and(takes_text)
    }

    #[cfg(test)]
    pub fn describe() -> String {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let Ok(uia) = CoCreateInstance::<_, IUIAutomation2>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) else { return "no uia".into() };
            let Ok(e) = uia.GetFocusedElement() else { return "no focus".into() };
            let ro = |r: windows::core::Result<IUIAutomationTextRange>| {
                r.map(|r| (r.GetText(40).map(|t| t.to_string()), r.GetAttributeValue(UIA_IsReadOnlyAttributeId).map(|v| bool::try_from(&v))))
            };
            let t = e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId);
            format!(
                "{:?} name={:?} class={:?} sel={:?} doc={:?}",
                e.CurrentControlType(),
                e.CurrentName().map(|n| n.to_string()),
                e.CurrentClassName().map(|n| n.to_string()),
                t.clone().map(|t| ro(t.GetSelection().and_then(|s| s.GetElement(0)))),
                t.map(|t| ro(t.DocumentRange())),
            )
        }
    }

    /// `read_only` — the Value pattern's word, `None` without the pattern.
    pub(super) fn judge(kind: UIA_CONTROLTYPE_ID, read_only: Option<bool>) -> Field {
        #[allow(non_upper_case_globals)] // constants of the SDK
        match (kind, read_only) {
            // An Excel cell is a DataItem, and it takes text.
            (_, Some(false)) => Field::Yes,
            // The page itself has the focus. Word and terminals are documents too, without the pattern.
            (UIA_DocumentControlTypeId, Some(true)) => Field::No,
            (
                UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId | UIA_CheckBoxControlTypeId | UIA_RadioButtonControlTypeId
                | UIA_HyperlinkControlTypeId | UIA_ImageControlTypeId | UIA_ListControlTypeId | UIA_ListItemControlTypeId
                | UIA_TreeControlTypeId | UIA_TreeItemControlTypeId | UIA_TabControlTypeId | UIA_TabItemControlTypeId
                | UIA_MenuControlTypeId | UIA_MenuBarControlTypeId | UIA_MenuItemControlTypeId | UIA_SliderControlTypeId
                | UIA_ScrollBarControlTypeId | UIA_ToolBarControlTypeId,
                _,
            ) => Field::No,
            // A read-only Edit among them: editors that draw their own text say so of a live field.
            _ => Field::Unknown,
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::Field;
    use crate::mac::{self, app};

    pub fn focused() -> Field {
        let h = app::foreground();
        // Our own windows answer on the main thread, which may be waiting for us.
        if h == 0 || mac::is_window(h) || !app::trusted() {
            return Field::Unknown;
        }
        app::focused_role(mac::pid_of(h)).map_or(Field::Unknown, |(role, writable)| judge(&role, writable))
    }

    /// `writable` — the element lets its value be set.
    pub(super) fn judge(role: &str, writable: bool) -> Field {
        match role {
            "AXTextField" | "AXTextArea" | "AXComboBox" | "AXSearchField" => Field::Yes,
            _ if writable => Field::Yes,
            "AXWebArea" | "AXButton" | "AXCheckBox" | "AXRadioButton" | "AXPopUpButton" | "AXMenuButton" | "AXLink" | "AXImage"
            | "AXStaticText" | "AXHeading" | "AXList" | "AXTable" | "AXOutline" | "AXBrowser" | "AXRow" | "AXMenu" | "AXMenuItem"
            | "AXSlider" | "AXScrollBar" | "AXToolbar" | "AXTabGroup" => Field::No,
            _ => Field::Unknown,
        }
    }
}

#[cfg(not(native))]
mod imp {
    pub fn focused() -> super::Field {
        super::Field::Unknown
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use windows::Win32::UI::Accessibility::*;

    #[test]
    fn only_what_certainly_takes_no_text_is_a_no() {
        let judge = imp::judge;
        assert_eq!(judge(UIA_DocumentControlTypeId, Some(true)), Field::No, "a web page");
        assert_eq!(judge(UIA_DocumentControlTypeId, None), Field::Unknown, "Word, a terminal");
        assert_eq!(judge(UIA_EditControlTypeId, Some(false)), Field::Yes);
        assert_eq!(judge(UIA_EditControlTypeId, Some(true)), Field::Unknown);
        assert_eq!(judge(UIA_DataItemControlTypeId, Some(false)), Field::Yes, "an Excel cell");
        assert_eq!(judge(UIA_ListItemControlTypeId, None), Field::No, "a file in Explorer");
        assert_eq!(judge(UIA_GroupControlTypeId, None), Field::Unknown);
        assert_eq!(judge(UIA_PaneControlTypeId, None), Field::Unknown, "an app that says nothing");
    }

    /// What the window in front says: `cargo test live_front -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_front() {
        let first = ask();
        std::thread::sleep(Duration::from_secs(2));
        println!("first {first:?}, then {:?}, nowhere {}", ask(), nowhere());
    }

    /// The real thing: `cargo test live_browser -- --ignored --nocapture`, with Edge installed and
    /// nobody at the keyboard.
    #[test]
    #[ignore]
    fn live_browser() {
        let edge = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
        let dir = std::env::temp_dir().join("liqlip-field");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut wrong = Vec::new();
        for (name, body, nowhere_wanted) in [
            ("page", "<p>Just a page</p>", true),
            ("link", "<a href='#' id=f>link</a>", true),
            ("button", "<button id=f>button</button>", true),
            ("input", "<input id=f>", false),
            ("textarea", "<textarea id=f></textarea>", false),
            ("contenteditable", "<div id=f contenteditable>text</div>", false),
            ("paragraphs", "<div id=f contenteditable><p>one</p><p>two</p></div>", false),
            ("textbox", "<div id=f contenteditable role=textbox aria-multiline=true>text</div>", false),
            ("iframe", "<iframe id=f srcdoc=\"<body contenteditable>text</body>\"></iframe>", false),
            ("frame body", "<iframe id=g srcdoc=\"<body contenteditable><p>text</p></body>\"></iframe><script>addEventListener('load',()=>{const d=g.contentDocument;g.focus();d.body.focus();d.getSelection().collapse(d.querySelector('p').firstChild,2)})</script>", false),
            ("design mode", "<iframe id=g srcdoc=\"<p>text</p>\"></iframe><script>addEventListener('load',()=>{const d=g.contentDocument;d.designMode='on';g.contentWindow.focus();d.getSelection().collapse(d.querySelector('p').firstChild,2)})</script>", false),
            ("plain frame", "<iframe id=f srcdoc=\"<p>text</p>\"></iframe>", true),
            ("page with a field", "<p id=p>Just a page</p><input><script>addEventListener('load',()=>getSelection().selectAllChildren(p))</script>", true),
            ("edit context", "<div id=f tabindex=0 role=textbox>text</div><script>f.editContext=new EditContext()</script>", false),
        ] {
            let page = dir.join(format!("{}.html", name.replace(' ', "-")));
            std::fs::write(&page, format!("<!doctype html><title>{name}</title>{body}<script>onload=()=>window.f&&f.focus()</script>")).unwrap();
            let mut child = std::process::Command::new(edge)
                .args(["--no-first-run", "--no-default-browser-check", "--disable-features=msEdgeSidebarV2"])
                .arg(format!("--user-data-dir={}", dir.join(name.replace(' ', "-")).display()))
                .arg(format!("--app=file:///{}", page.display().to_string().replace('\\', "/")))
                .spawn()
                .unwrap();
            std::thread::sleep(Duration::from_secs(6));
            let first = ask();
            std::thread::sleep(Duration::from_secs(1));
            let (field, none) = (ask(), nowhere());
            println!("   {}", imp::describe());
            println!("{name}: first {first:?}, then {field:?}, nowhere {none}");
            if none != nowhere_wanted || (!nowhere_wanted && first == Field::No) {
                wrong.push(name);
            }
            let _ = child.kill();
            let _ = child.wait();
            std::thread::sleep(Duration::from_millis(500));
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn only_what_certainly_takes_no_text_is_a_no() {
        assert_eq!(imp::judge("AXTextArea", false), Field::Yes);
        assert_eq!(imp::judge("AXWebArea", false), Field::No);
        assert_eq!(imp::judge("AXCell", true), Field::Yes);
        assert_eq!(imp::judge("AXGroup", false), Field::Unknown);
    }
}
