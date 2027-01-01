//! What drawing is done with: colours, points and rectangles, and `Gfx`, which draws the few
//! shapes everything is made of. On Windows that's Direct2D; elsewhere it's Skia.

#[cfg(not(winui))]
pub use crate::skia::gfx::{Gfx, draw_to_pixels};
#[cfg(winui)]
pub use crate::winui::gfx::{Gfx, draw_to_pixels};

pub type Rgb = (f64, f64, f64);
pub type Pt = (f64, f64);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
    pub fn mid_y(&self) -> f64 {
        self.y + self.h / 2.0
    }
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn grow(&self, d: f64) -> Rect {
        Rect::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }
}

/// `a` mixed into `b`: t = 1 is all `a`.
pub fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    (
        a.0 * t + b.0 * (1.0 - t),
        a.1 * t + b.1 * (1.0 - t),
        a.2 * t + b.2 * (1.0 - t),
    )
}
