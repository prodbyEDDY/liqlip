//! Files dropped on the page. An HTML drop hides the path of a file, and Tauri's own drop handler
//! would take the reordering of folders away from the window (`disable_drag_drop_handler`). WebView2
//! has a third way: the page posts the `File` objects, and the native side sees their paths.
//! https://learn.microsoft.com/microsoft-edge/webview2/reference/javascript/webview

use std::path::PathBuf;

use tauri::{AppHandle, WebviewWindow};
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2File, ICoreWebView2WebMessageReceivedEventArgs, ICoreWebView2WebMessageReceivedEventArgs2};
use webview2_com::{take_pwstr, WebMessageReceivedEventHandler};
use windows_core_webview::{Interface, PWSTR};

/// What `src/lib/ipc/dropFiles.ts` posts along with the files.
const MESSAGE: &str = r#"{"liqlip":"transcribe"}"#;

/// Wry's handler sees the message, too, and leaves it: the calls of Tauri are strings, this is not.
pub fn accept_drops(app: &AppHandle, window: &WebviewWindow) {
    let app = app.clone();
    let attached = window.with_webview(move |view| {
        let handler = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                // SAFETY: COM calls on the arguments of this event, on the thread it came on.
                let paths = unsafe { paths(&args) }?;
                if !paths.is_empty() {
                    super::add(&app, paths);
                }
            }
            Ok(())
        }));
        // SAFETY: on the main thread, where WebView2 lives (`with_webview`); the token is only
        // needed to remove the handler, which stays as long as the window.
        let added = unsafe { view.controller().CoreWebView2().and_then(|w| w.add_WebMessageReceived(&handler, &mut 0)) };
        if let Err(e) = added {
            crate::logx::warn("transcribe", &format!("dropping files: {e}"));
        }
    });
    if let Err(e) = attached {
        crate::logx::warn("transcribe", &format!("dropping files: {e}"));
    }
}

unsafe fn paths(args: &ICoreWebView2WebMessageReceivedEventArgs) -> windows_core_webview::Result<Vec<PathBuf>> {
    unsafe {
        let mut json = PWSTR::null();
        args.WebMessageAsJson(&mut json)?;
        if take_pwstr(json) != MESSAGE {
            return Ok(Vec::new());
        }
        let objects = args.cast::<ICoreWebView2WebMessageReceivedEventArgs2>()?.AdditionalObjects()?;
        let mut count = 0;
        objects.Count(&mut count)?;
        let mut out = Vec::new();
        for i in 0..count {
            // Anything that is not a file is simply not one.
            let Ok(file) = objects.GetValueAtIndex(i).and_then(|o| o.cast::<ICoreWebView2File>()) else { continue };
            let mut path = PWSTR::null();
            file.Path(&mut path)?;
            out.push(PathBuf::from(take_pwstr(path)));
        }
        Ok(out)
    }
}
