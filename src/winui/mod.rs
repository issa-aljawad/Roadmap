//! The app's window on Windows: WinUI 3, with a canvas drawn by Direct2D and DirectWrite.

pub mod gfx;
#[allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    clippy::all
)]
mod island;
pub mod layout;
mod skin;
mod ui;
mod wheel;
mod win;
#[allow(non_snake_case, non_camel_case_types)]
mod xaml;

/// Opens the window, and returns once it's closed.
pub fn run() -> Result<(), String> {
    windows_reactor::App::run_component::<ui::Ui>(()).map_err(|e| format!("{e:?}"))
}
