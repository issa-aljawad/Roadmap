//! Laying a paragraph out with Skia, and finding places in it for a text box.

use crate::text::{How, Mark, Rich};
use crate::theme::Theme;
use skia_safe::font_style::{Slant, Weight, Width};
use skia_safe::textlayout::{
    FontCollection, Paragraph, ParagraphBuilder, ParagraphStyle, RectHeightStyle, RectWidthStyle,
    TextAlign, TextBox, TextDirection, TextStyle, TypefaceFontProvider,
};
use skia_safe::{Canvas, Data, Font, FontMgr, FontStyle, GlyphId, Paint, Point};
use std::cell::RefCell;
use std::collections::HashMap;
use unicode_segmentation::UnicodeSegmentation;

/// What letters the theme's font hasn't are written in, and code: the first of these there
/// is. (Any other font that has them is used after these.)
const OTHERS: [&str; 6] = [
    "Segoe UI",
    "Helvetica Neue",
    "Noto Sans",
    "Ubuntu",
    "DejaVu Sans",
    "sans-serif",
];
const CODE: [&str; 9] = [
    "Cascadia Mono",
    "SF Mono",
    "Menlo",
    "Consolas",
    "JetBrains Mono",
    "Ubuntu Mono",
    "Noto Sans Mono",
    "DejaVu Sans Mono",
    "monospace",
];

/// The theme's fonts, and the system's.
fn fonts() -> FontCollection {
    thread_local! {
        static SYSTEM: FontMgr = FontMgr::new();
        static FONTS: RefCell<HashMap<Theme, FontCollection>> = RefCell::default();
    }
    let t = Theme::now();
    FONTS.with(|f| {
        f.borrow_mut()
            .entry(t)
            .or_insert_with(|| {
                let system = SYSTEM.with(FontMgr::clone);
                let mut own = TypefaceFontProvider::new();
                for data in t.font_files() {
                    if let Some(face) = system.new_from_data(Data::new_copy(data), None) {
                        own.register_typeface(face, t.font());
                    }
                }
                let mut all = FontCollection::new();
                all.set_asset_font_manager(FontMgr::from(own));
                all.set_default_font_manager(system, None);
                all
            })
            .clone()
    })
}

/// Letters next to each other in one font.
struct Run {
    font: Font,
    glyphs: Vec<GlyphId>,
    at: Vec<Point>,
    from: Point,
}

/// A paragraph laid out, ready to draw.
pub struct Layout {
    p: Paragraph,
    runs: Vec<Run>,
    /// Lines under letters, or through them: left, right, height, and how thick.
    rules: Vec<(f32, f32, f32, f32)>,
}

impl Layout {
    pub fn new(r: &Rich, how: &How) -> Layout {
        let mut base = TextStyle::new();
        let weight = |strong: bool| if strong { Weight::BOLD } else { Weight::NORMAL };
        let mut families = vec![Theme::now().font()];
        families.extend(OTHERS);
        base.set_font_size(how.size as f32);
        base.set_font_families(&families);
        base.set_font_style(FontStyle::new(
            weight(how.strong),
            Width::NORMAL,
            Slant::Upright,
        ));
        base.set_subpixel(true);
        let mut style = ParagraphStyle::new();
        style.set_text_style(&base);
        style.set_apply_rounding_hack(false);
        style.set_text_align(TextAlign::Start);
        style.set_text_direction(if how.rtl {
            TextDirection::RTL
        } else {
            TextDirection::LTR
        });
        if how.cut {
            style.set_max_lines(1);
            style.set_ellipsis("…");
        }
        let mut b = ParagraphBuilder::new(&style, fonts());
        // Each stretch with the same marks.
        let mut ends: Vec<usize> = r.marks.iter().flat_map(|m| [m.0, m.1]).collect();
        ends.extend([0, r.text.len()]);
        ends.sort_unstable();
        ends.dedup();
        for w in ends.windows(2) {
            let has = |m: Mark| {
                r.marks
                    .iter()
                    .any(|x| x.2 == m && x.0 <= w[0] && x.1 >= w[1])
            };
            let mut s = base.clone();
            s.set_font_style(FontStyle::new(
                weight(how.strong || has(Mark::Bold)),
                Width::NORMAL,
                if has(Mark::Italic) {
                    Slant::Italic
                } else {
                    Slant::Upright
                },
            ));
            if has(Mark::Code) {
                s.set_font_families(&CODE);
                s.set_font_size(how.code as f32);
            }
            b.push_style(&s);
            b.add_text(&r.text[w[0]..w[1]]);
            b.pop();
        }
        let mut p = b.build();
        p.layout(how.w.max(1.0) as f32);

        let mut runs = vec![];
        p.visit(|_, run| {
            if let Some(r) = run {
                runs.push(Run {
                    font: r.font().clone(),
                    glyphs: r.glyphs().to_vec(),
                    at: r.positions().to_vec(),
                    from: r.origin(),
                });
            }
        });
        let mut rules = vec![];
        let size = how.size as f32;
        for &(from, to, mark) in &r.marks {
            let up = match mark {
                Mark::Strike => size * 0.27,
                Mark::Link => -size * 0.12,
                _ => continue,
            };
            for b in boxes(&p, utf16(&r.text, from), utf16(&r.text, to)) {
                // (A line's letters stand this far above its bottom.)
                let (_, m) = p.get_font_at(from).metrics();
                let base = b.rect.top - m.ascent;
                rules.push((b.rect.left, b.rect.right, base - up, size * 0.06));
            }
        }
        Layout { p, runs, rules }
    }

    pub fn paint(&self, c: &Canvas, ink: &Paint) {
        for r in &self.runs {
            c.draw_glyphs_at(&r.glyphs, &r.at[..], r.from, &r.font, ink);
        }
        for &(x0, x1, y, h) in &self.rules {
            c.draw_rect(skia_safe::Rect::new(x0, y, x1, y + h), ink);
        }
    }

    /// Where each line starts in the text (bytes), and how far down it ends.
    pub fn lines(&self) -> Vec<(usize, f64)> {
        // (Skia says nothing of a line without text on it.)
        if self.p.line_number() == 0 || self.runs.is_empty() {
            return vec![(0, self.p.height() as f64)];
        }
        let mut y = 0.0;
        let all = self.p.get_line_metrics().into_iter().enumerate();
        all.map(|(n, m)| {
            y += m.height;
            (self.p.get_actual_text_range(n, true).start, y)
        })
        .collect()
    }

    /// Its width and height.
    pub fn size(&self) -> (f64, f64) {
        let w = self.p.longest_line();
        (w.ceil() as f64, self.p.height() as f64)
    }

    // ---------- For a text box, whose text this is ----------

    /// What covers the letters from byte `from` to `to` of `s`: left, top, width, height.
    pub fn covers(&self, s: &str, from: usize, to: usize) -> Vec<(f64, f64, f64, f64)> {
        boxes(&self.p, utf16(s, from), utf16(s, to))
            .iter()
            .map(|b| {
                let r = b.rect;
                let size = (r.width() as f64, r.height() as f64);
                (r.left as f64, r.top as f64, size.0, size.1)
            })
            .collect()
    }

    /// Where the caret is before byte `i` of `s`: its middle, top and height. `w` is how
    /// wide the text was wrapped.
    pub fn caret(&self, s: &str, i: usize, w: f64, rtl: bool) -> (f64, f64, f64) {
        let edge = |from: usize, to: usize, before: bool| {
            let b = boxes(&self.p, utf16(s, from), utf16(s, to));
            let b = if before { b.first() } else { b.last() }?;
            let left = (b.direct == TextDirection::LTR) == before;
            let x = if left { b.rect.left } else { b.rect.right };
            Some((x as f64, b.rect.top as f64, b.rect.height() as f64))
        };
        // Against the letter after it; at the end of a line, against the one before.
        let next = s[i..].graphemes(true).next().filter(|g| *g != "\n");
        let last = s[..i].graphemes(true).next_back().filter(|g| *g != "\n");
        next.and_then(|g| edge(i, i + g.len(), true))
            .or_else(|| last.and_then(|g| edge(i - g.len(), i, false)))
            .unwrap_or_else(|| {
                // A line with nothing on it.
                let n = s[..i].matches('\n').count();
                let above = self.lines();
                let hard = self.p.get_line_metrics();
                let mut line = above.len().saturating_sub(1);
                let mut seen = 0;
                for (k, m) in hard.iter().enumerate() {
                    if seen == n {
                        line = k;
                        break;
                    }
                    seen += m.hard_break as usize;
                }
                let top = if line > 0 { above[line - 1].1 } else { 0.0 };
                let h = above.get(line).map_or(20.0, |l| l.1 - top);
                (if rtl { w } else { 0.0 }, top, h)
            })
    }

    /// The place between letters nearest to a point, in bytes of `s`.
    pub fn nearest(&self, s: &str, x: f64, y: f64) -> usize {
        let p = self
            .p
            .get_glyph_position_at_coordinate((x as f32, y.max(0.0) as f32));
        let mut left = p.position.max(0) as usize;
        let mut at = 0;
        for g in s.graphemes(true) {
            let n = g.encode_utf16().count();
            if left < n {
                break;
            }
            left -= n;
            at += g.len();
        }
        at
    }
}

fn boxes(p: &Paragraph, from: usize, to: usize) -> Vec<TextBox> {
    p.get_rects_for_range(from..to, RectHeightStyle::Max, RectWidthStyle::Tight)
}

/// Byte `i` of `s`, counted the way Skia does.
fn utf16(s: &str, i: usize) -> usize {
    s[..i].encode_utf16().count()
}
