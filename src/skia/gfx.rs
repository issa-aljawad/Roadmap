//! Drawing with Skia, on the processor: it looks the same on every system, and needs
//! nothing of the graphics card.

use super::layout::Layout;
use crate::gfx::{Pt, Rect, Rgb};
use skia_safe::{
    AlphaType, BlendMode, Canvas, ClipOp, Color4f, ColorType, Data, FilterMode, Image, ImageInfo,
    Matrix, MipmapMode, Paint, PaintCap, PaintJoin, PaintStyle, Path, PathBuilder, PathEffect,
    Point, RRect, SamplingOptions, TileMode, images, surfaces,
};
use std::cell::RefCell;
use std::collections::HashMap;

fn v((x, y): Pt) -> Point {
    Point::new(x as f32, y as f32)
}

pub fn rect(r: &Rect) -> skia_safe::Rect {
    skia_safe::Rect::from_xywh(r.x as f32, r.y as f32, r.w as f32, r.h as f32)
}

fn rounded(r: &Rect, rad: f64) -> RRect {
    let rad = rad.min(r.w / 2.0).min(r.h / 2.0).max(0.0) as f32;
    RRect::new_rect_xy(rect(r), rad, rad)
}

fn fill(c: Rgb, a: f64) -> Paint {
    let c = Color4f::new(c.0 as f32, c.1 as f32, c.2 as f32, a.clamp(0.0, 1.0) as f32);
    let mut p = Paint::new(c, None);
    p.set_anti_alias(true);
    p
}

/// A line `w` wide, with round ends and corners.
fn line(c: Rgb, a: f64, w: f64) -> Paint {
    let mut p = fill(c, a);
    p.set_style(PaintStyle::Stroke);
    p.set_stroke_width(w as f32);
    p.set_stroke_cap(PaintCap::Round);
    p.set_stroke_join(PaintJoin::Round);
    p
}

fn dashed(c: Rgb, a: f64, w: f64) -> Paint {
    let mut p = line(c, a, w);
    let d = (w * 2.0) as f32;
    p.set_path_effect(PathEffect::dash(&[d, d], 0.0));
    p
}

fn path(p: &[Pt], close: bool) -> Path {
    let mut b = PathBuilder::new();
    for (n, q) in p.iter().enumerate() {
        if n == 0 {
            b.move_to(v(*q));
        } else {
            b.line_to(v(*q));
        }
    }
    if close {
        b.close();
    }
    b.detach()
}

thread_local! {
    /// Pictures read so far, by name; None when a file can't be shown.
    static PICTURES: RefCell<HashMap<String, Option<Image>>> = RefCell::default();
}

/// One frame being drawn.
pub struct Gfx<'a> {
    pub c: &'a Canvas,
}

impl Gfx<'_> {
    pub fn clear(&self, c: Rgb, a: f64) {
        let mut p = fill(c, a);
        p.set_blend_mode(BlendMode::Src);
        self.c.draw_paint(&p);
    }

    pub fn fill_rect(&self, r: &Rect, c: Rgb, a: f64) {
        self.c.draw_rect(rect(r), &fill(c, a));
    }

    pub fn fill_round(&self, r: &Rect, rad: f64, c: Rgb, a: f64) {
        self.c.draw_rrect(rounded(r, rad), &fill(c, a));
    }

    pub fn stroke_round(&self, r: &Rect, rad: f64, c: Rgb, a: f64, w: f64) {
        let mut p = line(c, a, w);
        p.set_stroke_join(PaintJoin::Miter);
        self.c.draw_rrect(rounded(r, rad), &p);
    }

    pub fn fill_circle(&self, at: Pt, rad: f64, c: Rgb, a: f64) {
        self.c.draw_circle(v(at), rad as f32, &fill(c, a));
    }

    pub fn stroke_circle(&self, at: Pt, rad: f64, c: Rgb, a: f64, w: f64) {
        self.c.draw_circle(v(at), rad as f32, &line(c, a, w));
    }

    /// Lines through `p`, with rounded ends and corners.
    pub fn lines(&self, p: &[Pt], c: Rgb, a: f64, w: f64) {
        self.c.draw_path(&path(p, false), &line(c, a, w));
    }

    pub fn dashed_lines(&self, p: &[Pt], c: Rgb, a: f64, w: f64) {
        self.c.draw_path(&path(p, false), &dashed(c, a, w));
    }

    /// The outline of a shape.
    pub fn outline(&self, p: &[Pt], c: Rgb, a: f64, w: f64) {
        self.c.draw_path(&path(p, true), &line(c, a, w));
    }

    pub fn polygon(&self, p: &[Pt], c: Rgb, a: f64) {
        self.c.draw_path(&path(p, true), &fill(c, a));
    }

    pub fn curve(&self, p: &[Pt; 4], c: Rgb, a: f64, w: f64, dashes: bool) {
        let mut b = PathBuilder::new();
        b.move_to(v(p[0])).cubic_to(v(p[1]), v(p[2]), v(p[3]));
        let how = if dashes { dashed } else { line };
        self.c.draw_path(&b.detach(), &how(c, a, w));
    }

    /// Strokes of a drawing made for a 24 by 24 square, `size` across and centred on `at`.
    pub fn strokes(&self, all: &[Path], at: Pt, size: f64, c: Rgb, a: f64, w: f64) {
        let k = size / 24.0;
        self.c.save();
        self.c.translate(v((at.0 - size / 2.0, at.1 - size / 2.0)));
        self.c.scale((k as f32, k as f32));
        let ink = line(c, a, w / k);
        for p in all {
            self.c.draw_path(p, &ink);
        }
        self.c.restore();
    }

    /// Draws laid-out text with its top left at `at`, `zoom` times as large.
    pub fn text(&self, l: &Layout, at: Pt, zoom: f64, c: Rgb, a: f64) {
        self.c.save();
        self.c.translate(v(at));
        self.c.scale((zoom as f32, zoom as f32));
        l.paint(self.c, &fill(c, a));
        self.c.restore();
    }

    /// Draws with everything turned by `angle` (radians, clockwise) around `at`.
    pub fn turned(&self, angle: f64, at: Pt, f: impl FnOnce()) {
        self.c.save();
        self.c.rotate(angle.to_degrees() as f32, Some(v(at)));
        f();
        self.c.restore();
    }

    /// Draws with everything moved by `by`.
    pub fn moved(&self, by: Pt, f: impl FnOnce()) {
        self.c.save();
        self.c.translate(v(by));
        f();
        self.c.restore();
    }

    /// Draws with everything outside `r` cut off.
    pub fn clip(&self, r: &Rect, f: impl FnOnce()) {
        self.c.save();
        self.c.clip_rect(rect(r), ClipOp::Intersect, true);
        f();
        self.c.restore();
    }

    /// A soft shadow around something floating, `depth` being how far off it is.
    pub fn shadow(&self, r: &Rect, rad: f64, depth: f64, dark: bool) {
        let steps = 12;
        let a = if dark { 0.03 } else { 0.0075 };
        for k in 1..=steps {
            // Closer together near the edge, so it fades out.
            let t = k as f64 / steps as f64;
            let g = depth * t * t;
            let s = Rect::new(r.x - g, r.y - g + depth * 0.3, r.w + 2.0 * g, r.h + 2.0 * g);
            self.fill_round(&s, rad + g, (0.0, 0.0, 0.0), a);
        }
    }

    /// Picture `name` filling `r` with rounded corners, cropped to its shape if need be.
    /// False when there's no such picture to show.
    pub fn picture(&self, name: &str, r: &Rect, rad: f64) -> bool {
        let found = PICTURES.with(|p| {
            p.borrow_mut()
                .entry(name.to_string())
                .or_insert_with(|| read(name))
                .clone()
        });
        let Some(img) = found else { return false };
        let (iw, ih) = (img.width() as f64, img.height() as f64);
        let k = (r.w / iw).max(r.h / ih);
        let mut m = Matrix::translate(v((r.x + (r.w - iw * k) / 2.0, r.y + (r.h - ih * k) / 2.0)));
        m.pre_scale((k as f32, k as f32), None);
        let how = SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear);
        let Some(s) = img.to_shader((TileMode::Clamp, TileMode::Clamp), how, &m) else {
            return false;
        };
        let mut p = fill((0.0, 0.0, 0.0), 1.0);
        p.set_shader(s);
        self.c.draw_rrect(rounded(r, rad), &p);
        true
    }
}

/// How the pixels of pictures and of the window are written.
pub fn pixels(w: u32, h: u32) -> ImageInfo {
    let size = (w as i32, h as i32);
    ImageInfo::new(size, ColorType::BGRA8888, AlphaType::Premul, None)
}

fn read(name: &str) -> Option<Image> {
    let (px, w, h) = crate::images::pixels(name)?;
    let i = images::raster_from_data(&pixels(w, h), Data::new_copy(&px), w as usize * 4)?;
    // With smaller copies of itself, to draw it well when it's small.
    Some(i.with_default_mipmaps().unwrap_or(i))
}

/// What `f` draws on a picture `w` by `h`: blue-green-red-alpha pixels.
pub fn draw_to_pixels(w: u32, h: u32, f: impl FnOnce(&Gfx)) -> Result<Vec<u8>, String> {
    let mut px = vec![0; w as usize * h as usize * 4];
    let Some(mut s) = surfaces::wrap_pixels(&pixels(w, h), &mut px, None, None) else {
        return Err("Couldn’t make the picture".into());
    };
    f(&Gfx { c: s.canvas() });
    drop(s);
    Ok(px)
}
