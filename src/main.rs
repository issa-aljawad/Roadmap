#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Roadmap: a live, interactive roadmap builder for any project, with themes that change
//! the whole look of it (see `theme`). What it does is in `app`, the same everywhere; what
//! it's shown with isn't: WinUI 3 and Direct2D on Windows (`winui`), and a window drawn with
//! Skia on macOS and Linux (`skia`). The `portable` feature uses the second on Windows too.
//!
//! For trying it without the mouse:
//! - `ROADMAP_DATA_DIR=<folder>` keeps everything there instead of in the usual place
//! - `ROADMAP_THEME=studio|nodes|sketch|bold` starts in that theme
//! - `ROADMAP_EXPORT=<file.md|file.png|file.canvas>` exports the open roadmap, then quits
//! - `ROADMAP_SCRIPT=<steps>` does things one after another (see `script`)
//! - `ROADMAP_FAKE_CLIPBOARD=1` keeps copying and pasting inside the app
//! - `ROADMAP_UNSEEN=<w>x<h>[@scale]` does the steps without a window (`skia` only)
//! - `ROADMAP_LIKE_MAC=1` looks and names keys as on a Mac elsewhere too (`skia` only)

mod app;
mod clip;
mod export;
mod gfx;
mod images;
mod look;
mod model;
mod progress;
mod script;
#[cfg(not(winui))]
mod skia;
mod space;
mod space_draw;
mod store;
mod text;
mod theme;
#[cfg(winui)]
mod winui;

#[cfg(not(winui))]
use skia as window;
#[cfg(winui)]
use winui as window;

fn main() {
    if let Some(path) = std::env::var_os("ROADMAP_EXPORT") {
        let path = std::path::PathBuf::from(path);
        let mut a = app::App::open(store::Store::open());
        let what = match path.extension().and_then(|e| e.to_str()) {
            Some("png") => app::Export::Picture,
            Some("canvas") => app::Export::Canvas,
            _ => app::Export::Markdown,
        };
        a.export(what, &path);
        println!("{}", a.toast.map(|t| t.text).unwrap_or_default());
        return;
    }
    if let Err(e) = window::run() {
        eprintln!("Roadmap couldn’t start: {e}");
        std::process::exit(1);
    }
}
