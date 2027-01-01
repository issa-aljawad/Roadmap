#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Roadmap: a live, interactive roadmap builder for any project, with themes that change
//! the whole look of it (see `theme`). The window is WinUI 3, the canvas Direct2D.
//!
//! For trying it without the mouse:
//! - `ROADMAP_DATA_DIR=<folder>` keeps everything there instead of in %APPDATA%
//! - `ROADMAP_THEME=studio|nodes|sketch|bold` starts in that theme
//! - `ROADMAP_EXPORT=<file.md|file.png|file.canvas>` exports the open roadmap, then quits
//! - `ROADMAP_SCRIPT=<steps>` does things one after another (see `ui::script_step`)
//! - `ROADMAP_FAKE_CLIPBOARD=1` keeps copying and pasting inside the app

mod app;
mod clip;
mod export;
mod gfx;
mod images;
#[allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    clippy::all
)]
mod island;
mod model;
mod progress;
mod skin;
mod space;
mod space_draw;
mod store;
mod text;
mod theme;
mod ui;
mod wheel;
mod win;
#[allow(non_snake_case, non_camel_case_types)]
mod xaml;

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
    if let Err(e) = windows_reactor::App::run_component::<ui::Ui>(()) {
        eprintln!("Roadmap couldn’t start: {e:?}");
        std::process::exit(1);
    }
}
