//! Drawing with Direct2D: the few shapes the space is made of, in its colours.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_canvas::{
    Brush, CapStyle, ColorF, DashStyle, DrawingSession, Ellipse, GpuDevice, LineJoin, PathBuilder,
    RoundedRect, StrokeStyle, StrokeStyleBuilder,
};
use windows_core::Result;
use windows_numerics::{Matrix3x2, Vector2};
use windows_text::TextLayout;

pub type Rgb = (f64, f64, f64);
pub type Pt = (f64, f64);

#[derive(Clone, Copy, Debug, PartialEq)]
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

fn v((x, y): Pt) -> Vector2 {
    Vector2 {
        x: x as f32,
        y: y as f32,
    }
}

fn rounded(r: &Rect, rad: f64) -> RoundedRect {
    let rad = rad.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    RoundedRect::uniform(rect(r), rad as f32)
}

fn rect(r: &Rect) -> windows_canvas::Rect {
    windows_canvas::Rect::from_xywh(r.x as f32, r.y as f32, r.w as f32, r.h as f32)
}

/// Pictures sent to the graphics card, by name; None when a file can't be shown. They go
/// with the device they were made on.
#[derive(Default)]
pub struct Pictures(RefCell<HashMap<String, Option<Picture>>>);

/// A picture with its width and height.
type Picture = (ID2D1Bitmap1, u32, u32);

impl Pictures {
    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }
}

/// One frame being drawn.
pub struct Gfx<'a> {
    s: &'a DrawingSession<'a>,
    device: &'a GpuDevice,
    brush: Brush,
    pictures: &'a Pictures,
    round: StrokeStyle,
    dashed: StrokeStyle,
    /// How everything drawn now is turned (see `turned`).
    turn: Cell<Matrix3x2>,
}

impl<'a> Gfx<'a> {
    pub fn new(
        s: &'a DrawingSession<'a>,
        device: &'a GpuDevice,
        pictures: &'a Pictures,
    ) -> Result<Gfx<'a>> {
        let round = StrokeStyleBuilder::new()
            .caps(CapStyle::Round)
            .line_join(LineJoin::Round);
        let dashed = StrokeStyleBuilder::new()
            .caps(CapStyle::Round)
            .dash_style(DashStyle::Dash);
        Ok(Gfx {
            s,
            device,
            brush: s.create_solid_brush(ColorF::BLACK)?,
            pictures,
            round: device.create_stroke_style(&round)?,
            dashed: device.create_stroke_style(&dashed)?,
            turn: Cell::new(Matrix3x2::identity()),
        })
    }

    fn ink(&self, c: Rgb, a: f64) -> &Brush {
        self.brush.set_color(ColorF::new(
            c.0 as f32,
            c.1 as f32,
            c.2 as f32,
            a.clamp(0.0, 1.0) as f32,
        ));
        &self.brush
    }

    pub fn clear(&self, c: Rgb, a: f64) {
        self.s
            .clear(ColorF::new(c.0 as f32, c.1 as f32, c.2 as f32, a as f32));
    }

    pub fn fill_rect(&self, r: &Rect, c: Rgb, a: f64) {
        self.s.fill_rect(&rect(r), self.ink(c, a));
    }

    pub fn fill_round(&self, r: &Rect, rad: f64, c: Rgb, a: f64) {
        self.s.fill_rounded_rect(&rounded(r, rad), self.ink(c, a));
    }

    pub fn stroke_round(&self, r: &Rect, rad: f64, c: Rgb, a: f64, w: f64) {
        self.s
            .draw_rounded_rect(&rounded(r, rad), self.ink(c, a), w as f32);
    }

    pub fn fill_circle(&self, at: Pt, rad: f64, c: Rgb, a: f64) {
        self.s
            .fill_ellipse(&Ellipse::circle(v(at), rad as f32), self.ink(c, a));
    }

    pub fn stroke_circle(&self, at: Pt, rad: f64, c: Rgb, a: f64, w: f64) {
        self.s.draw_ellipse(
            &Ellipse::circle(v(at), rad as f32),
            self.ink(c, a),
            w as f32,
        );
    }

    /// Lines through `p`, with rounded ends and corners.
    pub fn lines(&self, p: &[Pt], c: Rgb, a: f64, w: f64) {
        self.polyline(p, c, a, w, &self.round);
    }

    pub fn dashed_lines(&self, p: &[Pt], c: Rgb, a: f64, w: f64) {
        self.polyline(p, c, a, w, &self.dashed);
    }

    fn polyline(&self, p: &[Pt], c: Rgb, a: f64, w: f64, style: &StrokeStyle) {
        let [first, rest @ ..] = p else { return };
        let Ok(b) = PathBuilder::new(self.device) else {
            return;
        };
        let fig = rest
            .iter()
            .fold(b.begin_hollow(v(*first)), |f, q| f.line_to(v(*q)));
        if let Ok(path) = fig.end_open().build() {
            self.s
                .draw_path_styled(&path, self.ink(c, a), w as f32, style);
        }
    }

    /// The outline of a shape.
    pub fn outline(&self, p: &[Pt], c: Rgb, a: f64, w: f64) {
        if let Ok(path) =
            PathBuilder::new(self.device).and_then(|b| b.polygon(p.iter().map(|q| v(*q))))
        {
            self.s
                .draw_path_styled(&path, self.ink(c, a), w as f32, &self.round);
        }
    }

    pub fn polygon(&self, p: &[Pt], c: Rgb, a: f64) {
        if let Ok(path) =
            PathBuilder::new(self.device).and_then(|b| b.polygon(p.iter().map(|q| v(*q))))
        {
            self.s.fill_path(&path, self.ink(c, a));
        }
    }

    pub fn curve(&self, p: &[Pt; 4], c: Rgb, a: f64, w: f64, dashed: bool) {
        let Ok(b) = PathBuilder::new(self.device) else {
            return;
        };
        let fig = b.begin_hollow(v(p[0])).bezier_to(v(p[1]), v(p[2]), v(p[3]));
        if let Ok(path) = fig.end_open().build() {
            let style = if dashed { &self.dashed } else { &self.round };
            self.s
                .draw_path_styled(&path, self.ink(c, a), w as f32, style);
        }
    }

    /// Draws laid-out text with its top left at `at`, `zoom` times as large.
    pub fn text(&self, l: &TextLayout, at: Pt, zoom: f64, c: Rgb, a: f64) {
        let m = Matrix3x2::scale(zoom as f32, zoom as f32)
            * Matrix3x2::translation(at.0 as f32, at.1 as f32)
            * self.turn.get();
        self.s.with_transform(&m, || {
            self.s.draw_text_layout(v((0.0, 0.0)), l, self.ink(c, a));
        });
    }

    /// Draws with everything turned by `angle` (radians, clockwise) around `at`.
    pub fn turned(&self, angle: f64, at: Pt, f: impl FnOnce()) {
        if angle == 0.0 {
            return f();
        }
        let (sin, cos) = (angle.sin() as f32, angle.cos() as f32);
        let (x, y) = (at.0 as f32, at.1 as f32);
        let m = Matrix3x2 {
            m11: cos,
            m12: sin,
            m21: -sin,
            m22: cos,
            m31: x - cos * x + sin * y,
            m32: y - sin * x - cos * y,
        };
        let before = self.turn.replace(m * self.turn.get());
        self.s.with_transform(&self.turn.get(), f);
        self.turn.set(before);
    }

    /// Draws with everything outside `r` cut off.
    pub fn clip(&self, r: &Rect, f: impl FnOnce()) {
        self.s.with_clip(&rect(r), f);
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
        let ctx: &ID2D1DeviceContext = self.s.as_interface();
        let mut kept = self.pictures.0.borrow_mut();
        let found = kept
            .entry(name.to_string())
            .or_insert_with(|| upload(ctx, name));
        let Some((bitmap, w, h)) = found else {
            return false;
        };
        let (iw, ih) = (*w as f64, *h as f64);
        let k = (r.w / iw).max(r.h / ih);
        let m = Matrix3x2::scale(k as f32, k as f32)
            * Matrix3x2::translation(
                (r.x + (r.w - iw * k) / 2.0) as f32,
                (r.y + (r.h - ih * k) / 2.0) as f32,
            );
        let how = D2D1_BITMAP_BRUSH_PROPERTIES1 {
            extendModeX: D2D1_EXTEND_MODE_CLAMP,
            extendModeY: D2D1_EXTEND_MODE_CLAMP,
            interpolationMode: if k < 0.9 {
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC
            } else {
                D2D1_INTERPOLATION_MODE_LINEAR
            },
        };
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: r.x as f32,
                top: r.y as f32,
                right: r.right() as f32,
                bottom: r.bottom() as f32,
            },
            radiusX: rad as f32,
            radiusY: rad as f32,
        };
        unsafe {
            let Ok(brush) = ctx.CreateBitmapBrush(&*bitmap, Some(&how), None) else {
                return false;
            };
            brush.SetTransform(&m);
            ctx.FillRoundedRectangle(&rr, &brush);
        }
        true
    }
}

fn upload(ctx: &ID2D1DeviceContext, name: &str) -> Option<(ID2D1Bitmap1, u32, u32)> {
    let (pixels, w, h) = crate::images::pixels(name)?;
    let p = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        ..Default::default()
    };
    let size = D2D_SIZE_U {
        width: w,
        height: h,
    };
    let b = unsafe { ctx.CreateBitmap(size, Some(pixels.as_ptr().cast()), w * 4, &p) };
    b.ok().map(|b| (b, w, h))
}
