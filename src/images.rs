//! Pictures on image cards. Each is copied into the `images` folder next to the
//! roadmaps, so a roadmap keeps working when the original moves.

use image::{DynamicImage, GenericImageView, ImageReader, RgbaImage};
use std::cell::RefCell;
use std::path::{Path, PathBuf};

/// The kinds of picture that can be shown.
pub const KINDS: [&str; 8] = ["png", "jpg", "jpeg", "tif", "tiff", "gif", "webp", "bmp"];

thread_local! {
    static DIR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Bigger pictures are kept at this size (longest side) for drawing.
const MAX_SIDE: u32 = 1600;

/// The images folder (made if need be).
pub fn set_dir(dir: PathBuf) {
    let _ = std::fs::create_dir_all(&dir);
    DIR.with(|d| *d.borrow_mut() = Some(dir));
}

/// Where image `name` is kept.
pub fn path(name: &str) -> Option<PathBuf> {
    // Names are made here, but a roadmap file could say anything: no folders.
    if name.contains(['/', '\\', ':']) || name.starts_with('.') {
        return None;
    }
    DIR.with(|d| d.borrow().as_ref().map(|d| d.join(name)))
}

/// Reads a picture file by what's in it, whatever it's called.
fn read(path: &Path) -> Option<DynamicImage> {
    ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()
}

/// Image `name` ready to draw: blue-green-red-alpha pixels (colours times alpha), and its
/// width and height. None when its file is missing or can't be read.
pub fn pixels(name: &str) -> Option<(Vec<u8>, u32, u32)> {
    let mut img = read(&path(name)?)?;
    if img.width().max(img.height()) > MAX_SIDE {
        img = img.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Triangle);
    }
    let (w, h) = img.dimensions();
    let mut px = img.into_rgba8().into_raw();
    for p in px.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        let by = |c: u8| ((c as u32 * a + 127) / 255) as u8;
        *p = [by(p[2]), by(p[1]), by(p[0]), p[3]];
    }
    Some((px, w, h))
}

/// The shape of a picture: its height over its width.
fn aspect(w: u32, h: u32) -> f64 {
    h as f64 / w.max(1) as f64
}

/// Keeps a pasted picture (red-green-blue-alpha pixels) as a new PNG. Returns its name and
/// shape.
pub fn save_pixels(w: u32, h: u32, rgba: Vec<u8>) -> Option<(String, f64)> {
    if w == 0 || h == 0 {
        return None;
    }
    let name = format!("{}.png", crate::model::uid());
    RgbaImage::from_raw(w, h, rgba)?.save(path(&name)?).ok()?;
    Some((name, aspect(w, h)))
}

/// Copies picture file `src` in, if it's one that can be shown. Returns its name and
/// shape.
pub fn import_file(src: &Path) -> Option<(String, f64)> {
    let (w, h) = read(src)?.dimensions();
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| e.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or("png")
        .to_lowercase();
    let name = format!("{}.{ext}", crate::model::uid());
    std::fs::copy(src, path(&name)?).ok()?;
    Some((name, aspect(w, h)))
}

/// Is `p` named like a picture file?
pub fn looks_like_image(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| KINDS.contains(&e.to_lowercase().as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_kept_and_read_back() {
        let dir = std::env::temp_dir().join(format!("roadmap-images-{}", std::process::id()));
        set_dir(dir.clone());
        // Two pixels across, one down: red, and blue at half strength.
        let (name, shape) = save_pixels(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 128]).unwrap();
        assert_eq!(shape, 0.5);
        let (px, w, h) = pixels(&name).unwrap();
        assert_eq!((w, h), (2, 1));
        assert_eq!(px, [0, 0, 255, 255, 128, 0, 0, 128]);
        // A copied file keeps its kind; anything else is turned down.
        let (copy, _) = import_file(&path(&name).unwrap()).unwrap();
        assert!(copy.ends_with(".png") && copy != name);
        let text = dir.join("notes.png");
        std::fs::write(&text, "not a picture").unwrap();
        assert!(import_file(&text).is_none());
        assert!(path("..\\x.png").is_none() && path("C:x.png").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
