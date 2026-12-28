//! Starting the app for an agent. Not as a child of the agent's process: agents end the whole tree
//! of a server when a session is over, and Liqlip with the clipboard history would go with it.

use super::BACKGROUND;

const FAILED: &str = "Liqlip is not running and could not be started. Ask the user to start it.";

/// Through the desktop, as if the user had started it: the parent is Explorer, and the rights are
/// those of the user even when the agent runs as administrator.
/// https://devblogs.microsoft.com/oldnewthing/20131118-00/?p=2643
#[cfg(windows)]
pub fn app() -> Result<(), String> {
    use windows::core::{Interface, BSTR};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, IDispatch, IServiceProvider, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Shell::{
        IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellWindows, SID_STopLevelBrowser, ShellWindows, CSIDL_DESKTOP, SVGIO_BACKGROUND, SWC_DESKTOP,
        SWFO_NEEDDISPATCH,
    };

    let run = || -> windows::core::Result<()> {
        let exe = std::env::current_exe().map_err(|e| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, e.to_string()))?;
        // SAFETY: COM calls on interfaces that live through them, in the apartment entered below.
        unsafe {
            let shells: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
            let mut hwnd = 0;
            let desktop = shells.FindWindowSW(&VARIANT::from(CSIDL_DESKTOP as i32), &VARIANT::default(), SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
            let browser: IShellBrowser = desktop.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
            let items: IDispatch = browser.QueryActiveShellView()?.GetItemObject(SVGIO_BACKGROUND)?;
            let shell: IShellDispatch2 = items.cast::<IShellFolderViewDual>()?.Application()?.cast()?;
            let none = VARIANT::default();
            shell.ShellExecute(&BSTR::from(exe.to_string_lossy().as_ref()), &VARIANT::from(BSTR::from(BACKGROUND)), &none, &none, &none)
        }
    };
    // SAFETY: this thread belongs to the tool call; every interface is gone before the apartment is.
    let entered = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let started = run();
    if entered {
        unsafe { CoUninitialize() };
    }
    started.map_err(|e| {
        eprintln!("liqlip: start: {e}");
        FAILED.into()
    })
}

/// Through Launch Services: a direct child would also borrow the permissions of the agent's terminal
/// instead of having its own.
#[cfg(target_os = "macos")]
pub fn app() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|_| FAILED)?;
    // Liqlip.app/Contents/MacOS/liqlip
    let bundle = exe.ancestors().nth(3).filter(|b| b.extension().is_some_and(|e| e == "app")).ok_or(FAILED)?;
    let opened = std::process::Command::new("/usr/bin/open").arg("-g").arg(bundle).args(["--args", BACKGROUND]).stdin(std::process::Stdio::null()).output();
    match opened {
        Ok(o) if o.status.success() => Ok(()),
        _ => Err(FAILED.into()),
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn app() -> Result<(), String> {
    let _ = BACKGROUND;
    Err(FAILED.into())
}
