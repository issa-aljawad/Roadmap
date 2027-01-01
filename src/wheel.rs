//! The mouse wheel and touchpad scrolling, which WinUI for Rust doesn't pass on: read
//! from the window's input directly.

use crate::gfx::Pt;
use crate::island::{ContentIsland, InputPointerSource};
use std::cell::RefCell;

/// The wheel turned: where (in the window), how far (120 is a notch), and how.
#[derive(Clone, Copy, Debug)]
pub struct Turn {
    pub at: Pt,
    pub delta: i32,
    pub sideways: bool,
    pub ctrl: bool,
    pub shift: bool,
}

type Heard = Box<dyn Fn(Turn)>;

thread_local! {
    /// Who to tell. The event comes on the window's own thread, but as far as Windows'
    /// interfaces say it could be any, so this can't go along with the handler itself.
    static HEARD: RefCell<Option<Heard>> = const { RefCell::new(None) };
    /// What keeps it listening.
    static KEEP: RefCell<Vec<windows_core::EventRevoker>> = const { RefCell::new(vec![]) };
}

/// Calls `f` whenever the wheel turns over the window (once it's open).
pub fn listen(f: impl Fn(Turn) + 'static) {
    HEARD.with(|h| *h.borrow_mut() = Some(Box::new(f)));
    let Ok(islands) = ContentIsland::FindAllForCurrentThread() else {
        return;
    };
    for island in islands.iter().flatten() {
        let turned = InputPointerSource::GetForIsland(island).and_then(|s| {
            s.PointerWheelChanged(|_, a| {
                let Some(a) = a.as_ref() else { return };
                let read = || -> windows_core::Result<Turn> {
                    let p = a.CurrentPoint()?;
                    let (at, how) = (p.Position()?, p.Properties()?);
                    let keys = a.KeyModifiers()?.0;
                    Ok(Turn {
                        at: (at.x as f64, at.y as f64),
                        delta: how.MouseWheelDelta()?,
                        sideways: how.IsHorizontalMouseWheel()?,
                        ctrl: keys & 1 != 0,
                        shift: keys & 4 != 0,
                    })
                };
                if let Ok(t) = read() {
                    HEARD.with(|h| {
                        if let Some(f) = &*h.borrow() {
                            f(t);
                        }
                    });
                }
            })
        });
        if let Ok(r) = turned {
            KEEP.with(|k| k.borrow_mut().push(r));
        }
    }
}
