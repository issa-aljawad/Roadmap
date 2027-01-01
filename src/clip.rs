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

pub fn set_text(s: &str) -> Result<(), String> {
    if fake() {
        FAKE.with(|f| *f.borrow_mut() = s.to_string());
        return Ok(());
    }
    arboard::Clipboard::new()
        .and_then(|mut c| c.set_text(s))
        .map_err(|e| e.to_string())
}

pub fn get() -> Clip {
    if fake() {
        return Clip::Text(FAKE.with(|f| f.borrow().clone()));
    }
    let Ok(mut c) = arboard::Clipboard::new() else {
        return Clip::Nothing;
    };
    if let Ok(files) = c.get().file_list()
        && !files.is_empty()
    {
        return Clip::Files(files);
    }
    // Text first when there is any: Office copies a picture of its text along with it.
    if let Ok(t) = c.get_text()
        && !t.trim().is_empty()
    {
        return Clip::Text(t);
    }
    match c.get_image() {
        Ok(i) => Clip::Picture(i.width as u32, i.height as u32, i.bytes.into_owned()),
        Err(_) => Clip::Nothing,
    }
}
