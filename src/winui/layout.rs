//! Laying a paragraph out with DirectWrite.

use crate::text::{How, Mark, Rich};
use crate::theme::Theme;
use std::cell::RefCell;
use std::collections::HashMap;
use windows_text::{
    FontCollection, FontStyle, FontWeight, TextFormat, TextLayout, Trimming, WordWrapping,
    WritingMode,
};

/// The themes' fonts come in two weights: this one, for titles, and the plain one.
const BOLD: FontWeight = FontWeight(700);

/// The theme's font at `size`.
fn format(size: f64, strong: bool) -> TextFormat {
    thread_local! {
        static FONTS: RefCell<HashMap<Theme, Option<FontCollection>>> = RefCell::default();
    }
    let t = Theme::now();
    let fonts = FONTS.with(|f| {
        f.borrow_mut()
            .entry(t)
            .or_insert_with(|| FontCollection::from_data(t.font_files()).ok())
            .clone()
    });
    let f = match &fonts {
        Some(fonts) => TextFormat::new(t.font(), size as f32).with_collection(fonts),
        None => TextFormat::new("Segoe UI", size as f32),
    };
    if strong { f.with_weight(BOLD) } else { f }
}

fn code_font() -> &'static str {
    thread_local! {
        static FONT: &'static str = {
            let fonts = FontCollection::system();
            let has = |f: &str| fonts.find(f, FontWeight(400), FontStyle::Normal).is_some();
            if has("Cascadia Mono") { "Cascadia Mono" } else { "Consolas" }
        };
    }
    FONT.with(|f| *f)
}

/// A paragraph laid out, ready to draw.
pub struct Layout(pub TextLayout);

impl Layout {
    pub fn new(r: &Rich, how: &How) -> Layout {
        let mut f = format(how.size, how.strong);
        if how.rtl {
            f = f.with_writing_mode(WritingMode::HorizontalRightToLeft);
        }
        if how.cut {
            f = f
                .with_word_wrapping(WordWrapping::NoWrap)
                .with_trimming(Trimming::Character);
        }
        let mut l = TextLayout::new(&r.text, &f, how.w.max(1.0) as f32, 1e5);
        for &(from, to, mark) in &r.marks {
            match mark {
                Mark::Bold => l.set_font_weight(from..to, BOLD),
                Mark::Italic => l.set_font_style(from..to, FontStyle::Italic),
                Mark::Code => {
                    l.set_font_collection(from..to, &FontCollection::system());
                    l.set_font_family(from..to, code_font());
                    l.set_font_size(from..to, how.code as f32);
                }
                Mark::Strike => l.set_strikethrough(from..to, true),
                Mark::Link => l.set_underline(from..to, true),
            }
        }
        Layout(l)
    }

    /// Where each line starts in the text (bytes), and how far down it ends.
    pub fn lines(&self) -> Vec<(usize, f64)> {
        let all = self.0.line_metrics().into_iter();
        all.map(|m| (m.text_range.start, m.bounds.bottom as f64))
            .collect()
    }

    /// Its width and height.
    pub fn size(&self) -> (f64, f64) {
        let m = self.0.metrics();
        (m.width as f64, m.height as f64)
    }
}
