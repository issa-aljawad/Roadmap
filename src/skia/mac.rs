//! What only a Mac needs.

use objc2_app_kit::{NSView, NSWindowButton};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

/// Puts the window's own buttons (close, minimize, zoom) in the middle of the strip at the
/// top, which is `tall`: by themselves they're right at the window's edge.
pub fn place_buttons(w: &Window, tall: f64) {
    let Ok(h) = w.window_handle() else { return };
    let RawWindowHandle::AppKit(h) = h.as_raw() else {
        return;
    };
    // SAFETY: winit's view is there for as long as its window, and this is the main thread.
    let view: &NSView = unsafe { h.ns_view.cast().as_ref() };
    let Some(window) = view.window() else { return };
    let all = [
        NSWindowButton::NSWindowCloseButton,
        NSWindowButton::NSWindowMiniaturizeButton,
        NSWindowButton::NSWindowZoomButton,
    ];
    let all: Vec<_> = all
        .into_iter()
        .filter_map(|b| window.standardWindowButton(b))
        .collect();
    let [close, mini, _] = &all[..] else { return };
    // SAFETY: only the views' places are read and changed.
    unsafe {
        let Some(strip) = close.superview().and_then(|v| v.superview()) else {
            return;
        };
        let in_place = close.frame().origin.x == 16.0 && strip.frame().size.height == tall;
        if in_place {
            return;
        }
        let mut f = strip.frame();
        f.size.height = tall;
        f.origin.y = window.frame().size.height - tall;
        strip.setFrame(f);
        let apart = mini.frame().origin.x - close.frame().origin.x;
        for (n, b) in all.iter().enumerate() {
            let mut at = b.frame().origin;
            at.x = 16.0 + n as f64 * apart;
            at.y = (tall - b.frame().size.height) / 2.0;
            b.setFrameOrigin(at);
        }
    }
}
