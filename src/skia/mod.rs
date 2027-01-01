//! The app's window on macOS and Linux, all drawn with Skia.
//!
//! - `window`: the window as the system sees it
//! - `ui`: what the mouse and the keys do in it
//! - `draw`, `pen`, `icons`: what its bars, lists and dialogs look like
//! - `field`: text boxes
//! - `tab`: using it with the keys alone
//! - `access`: what screen readers are told
//! - `gfx`, `layout`: shapes and text
//! - `trial`: trying it all out

mod access;
mod draw;
mod field;
pub mod gfx;
mod icons;
pub mod layout;
#[cfg(target_os = "macos")]
mod mac;
mod pen;
mod tab;
mod trial;
mod ui;
mod window;

pub use window::run;
