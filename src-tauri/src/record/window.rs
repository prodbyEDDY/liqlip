//! What is seen while a recording runs, and is in no picture: the bar with the time and the
//! buttons (window `recorder`, page `src/windows/recorder/`) and the frame around an area.
//! Like the update notice (§19), the bar never takes the focus and is built when it is needed.

use crate::screenshot::qao::clickthrough::{self, Hit};
use crate::screenshot::windows::{self as w, Mon, PxRect};
use crate::{events, logx};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

/// Logical px: the bar and its shadow margin (`Recorder.svelte`: `--w`, `--h`, `--bleed`).
const BAR: (f64, f64) = (292.0, 52.0);
const BLEED: f64 = 24.0;
/// Between the bar and the recorded area.
const GAP: f64 = 12.0;
/// Above the taskbar when all of the screen is recorded: over the place of the dictation.
const LIFT: f64 = 96.0;

static OPEN: AtomicBool = AtomicBool::new(false);
static OUTLINE: AtomicIsize = AtomicIsize::new(0);

/// Not on the main thread (`screenshot/windows.rs`: a build there hangs the app).
pub fn open(app: &AppHandle, monitor: &str, area: Option<PxRect>) -> Result<(), String> {
    w::may_build()?;
    // The one of the last recording may still be on its way out.
    for _ in 0..100 {
        if app.get_webview_window(events::RECORDER).is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let monitor = monitor.to_string();
    let win = WebviewWindowBuilder::new(app, events::RECORDER, WebviewUrl::App("recorder.html".into()))
        .title("Liqlip Recorder")
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focusable(false)
        .focused(false)
        .visible(false)
        .inner_size(BAR.0 + 2.0 * BLEED, BAR.1 + 2.0 * BLEED)
        .theme(w::native_theme(app))
        .additional_browser_args(w::BROWSER_ARGS)
        .on_navigation(w::navigation_guard(app))
        .disable_drag_drop_handler()
        .on_page_load(move |win, payload| {
            if payload.event() == PageLoadEvent::Finished {
                show(win.app_handle(), &monitor, area);
            }
        })
        .build()
        .map_err(|e| format!("failed: {e}"))?;
    OPEN.store(true, Ordering::Release);
    if let Err(e) = w::exclude_from_capture(&win) {
        logx::warn("record", &format!("bar affinity: {e}"));
    }
    win.on_window_event(|event| match event {
        // Alt+F4 through a focused child: the recording goes on, so does its bar.
        WindowEvent::CloseRequested { api, .. } => api.prevent_close(),
        WindowEvent::Destroyed => OPEN.store(false, Ordering::Release),
        _ => {}
    });
    #[cfg(windows)]
    if let Some(area) = area {
        let _ = app.run_on_main_thread(move || {
            let old = OUTLINE.swap(super::win::outline::show(area), Ordering::AcqRel);
            super::win::outline::hide(old);
        });
    }
    Ok(())
}

fn show(app: &AppHandle, monitor: &str, area: Option<PxRect>) {
    let (app2, monitor) = (app.clone(), monitor.to_string());
    let _ = app.run_on_main_thread(move || {
        let Some(win) = app2.get_webview_window(events::RECORDER) else { return };
        let Some(h) = w::hwnd(&win) else { return };
        let mons = w::monitors(&app2);
        let Some(mon) = w::pick_monitor(&mons, Some(&monitor), w::cursor_pos()) else { return };
        let r = place(mon, area);
        w::place(&win, r);
        w::apply_toolwindow(h);
        w::show_no_activate(h);
        // A DPI change deferred to the first show of a window moved while hidden: re-assert.
        w::place(&win, r);
        clickthrough::watch(&app2, h, |rect, cursor| {
            if !OPEN.load(Ordering::Acquire) {
                return Hit::Gone;
            }
            let margin = w::px(BLEED, f64::from(rect.w) / (BAR.0 + 2.0 * BLEED));
            match cursor {
                Some(c) if clickthrough::inset(rect, margin).contains(c) => Hit::Take,
                _ => Hit::Pass,
            }
        });
    });
}

pub fn close(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(events::RECORDER) {
        if let Err(e) = win.destroy() {
            logx::warn("record", &format!("bar: {e}"));
        }
    }
    #[cfg(windows)]
    let _ = app.run_on_main_thread(|| super::win::outline::hide(OUTLINE.swap(0, Ordering::AcqRel)));
}

/// Under the recorded area, else above it, else inside at its lower edge; for a screen or a window
/// in the middle at the bottom of the monitor.
fn place(mon: &Mon, area: Option<PxRect>) -> PxRect {
    let (s, wa) = (mon.scale, mon.work);
    let (bw, bh, gap) = (w::px(BAR.0, s), w::px(BAR.1, s), w::px(GAP, s));
    let (x, y) = match area {
        Some(a) => {
            let under = a.y + a.h + gap;
            let above = a.y - gap - bh;
            let y = if under + bh <= wa.y + wa.h {
                under
            } else if above >= wa.y {
                above
            } else {
                a.y + a.h - gap - bh
            };
            (a.x + (a.w - bw) / 2, y)
        }
        None => (wa.x + (wa.w - bw) / 2, wa.y + wa.h - w::px(LIFT, s) - bh),
    };
    let x = x.clamp(wa.x, (wa.x + wa.w - bw).max(wa.x));
    let y = y.clamp(wa.y, (wa.y + wa.h - bh).max(wa.y));
    let bleed = w::px(BLEED, s);
    PxRect { x: x - bleed, y: y - bleed, w: bw + 2 * bleed, h: bh + 2 * bleed }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_stands_clear_of_the_area_when_it_can() {
        let r = |x, y, w, h| PxRect { x, y, w, h };
        let mon = Mon { name: None, rect: r(0, 0, 1920, 1080), work: r(0, 0, 1920, 1032), scale: 1.0 };
        // Without the margin of 24: 292 × 52.
        let bar = |a| {
            let p = place(&mon, a);
            assert_eq!((p.w, p.h), (340, 100));
            (p.x + 24, p.y + 24)
        };
        assert_eq!(bar(Some(r(400, 200, 800, 600))), (654, 812));
        assert_eq!(bar(Some(r(400, 400, 800, 600))), (654, 336));
        assert_eq!(bar(Some(r(0, 20, 1920, 1000))), (814, 956));
        assert_eq!(bar(Some(r(0, 200, 100, 100))), (0, 312), "never over the edge");
        assert_eq!(bar(None), (814, 884));
    }
}
