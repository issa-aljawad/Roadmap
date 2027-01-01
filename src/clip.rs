//! The clipboard. With `ROADMAP_FAKE_CLIPBOARD` set (and in tests) it's only inside the
//! app, so trying things out never touches what the user has copied.

use std::cell::RefCell;
use std::path::PathBuf;

/// What's been copied, in the order it's looked for.
pub enum Clip {
    Files(Vec<PathBuf>),
    /// Width, height and red-green-blue-alpha pixels.
    Picture(u32, u32, Vec<u8>),
    Text(String),
    Nothing,
}

thread_local! {
    static FAKE: RefCell<String> = const { RefCell::new(String::new()) };
}

fn fake() -> bool {
    cfg!(test) || std::env::var_os("ROADMAP_FAKE_CLIPBOARD").is_some()
}

/// Does something with the system's clipboard. It's kept open: on Linux, what's copied is
/// only there for as long as the app that has it.
fn with<T>(
    f: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>,
) -> Result<T, arboard::Error> {
    thread_local! {
        static OPEN: RefCell<Option<arboard::Clipboard>> = const { RefCell::new(None) };
    }
    if cfg!(windows) {
        return f(&mut arboard::Clipboard::new()?);
    }
    OPEN.with(|o| {
        let mut o = o.borrow_mut();
        if o.is_none() {
            *o = Some(arboard::Clipboard::new()?);
        }
        f(o.as_mut().expect("just opened"))
    })
}

pub fn set_text(s: &str) -> Result<(), String> {
    if fake() {
        FAKE.with(|f| *f.borrow_mut() = s.to_string());
        return Ok(());
    }
    with(|c| c.set_text(s)).map_err(|e| e.to_string())
}

pub fn get() -> Clip {
    if fake() {
        return Clip::Text(FAKE.with(|f| f.borrow().clone()));
    }
    with(|c| {
        if let Ok(files) = c.get().file_list()
            && !files.is_empty()
        {
            return Ok(Clip::Files(files));
        }
        // Text first when there is any: Office copies a picture of its text along with it.
        if let Ok(t) = c.get_text()
            && !t.trim().is_empty()
        {
            return Ok(Clip::Text(t));
        }
        let i = c.get_image()?;
        let (w, h) = (i.width as u32, i.height as u32);
        Ok(Clip::Picture(w, h, i.bytes.into_owned()))
    })
    .unwrap_or(Clip::Nothing)
}
