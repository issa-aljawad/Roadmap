//! Text on cards: how it wraps and how tall it is (measured, so Arabic, emoji and wide
//! letters get the room they need), the bit of Markdown descriptions can use, and drawing
//! it. Laying a paragraph out is up to DirectWrite on Windows, and to Skia elsewhere.
//!
//! Text is always laid out at its size at 100% and scaled when drawn, so a card's lines
//! break in the same places at every zoom. Each paragraph is laid out by itself, in its
//! own direction.

use crate::gfx::{Gfx, Pt, Rgb};
use crate::theme::Theme;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

#[cfg(not(winui))]
use crate::skia::layout::Layout;
#[cfg(winui)]
use crate::winui::layout::Layout;

/// How a paragraph is laid out.
#[derive(Clone, Copy, Debug)]
pub struct How {
    pub size: f64,
    /// In the theme's heavier font, for titles.
    pub strong: bool,
    /// How big `code` in it is.
    pub code: f64,
    pub w: f64,
    /// On one line that ends in "…" when it's wider than `w`, rather than wrapped.
    pub cut: bool,
    /// Written from right to left.
    pub rtl: bool,
}

/// What a piece of text is on its card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Style {
    /// A title card's heading.
    Title,
    /// A description card's title.
    Head,
    /// The text under it, where Markdown works.
    Body,
}

impl Style {
    pub fn size(self) -> f64 {
        Theme::now().sizes()[self as usize]
    }

    /// Its size in text written in this direction.
    pub fn size_for(self, rtl: bool) -> f64 {
        Theme::now().size_for(self.size(), rtl)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Bold,
    Italic,
    Code,
    Strike,
    Link,
}

/// Text with its Markdown taken out, and what each stretch of it (in bytes) was.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rich {
    pub text: String,
    pub marks: Vec<(usize, usize, Mark)>,
}

impl Rich {
    pub fn plain(s: &str) -> Rich {
        Rich {
            text: s.to_string(),
            marks: vec![],
        }
    }

    fn slice(&self, from: usize, to: usize) -> Rich {
        Rich {
            text: self.text[from..to].to_string(),
            marks: self
                .marks
                .iter()
                .filter(|(a, b, _)| *a < to && *b > from)
                .map(|(a, b, m)| (a.max(&from) - from, b.min(&to) - from, *m))
                .collect(),
        }
    }
}

/// Reads the Markdown a description can use: **bold**, *italic*, `code`, ~~struck~~,
/// [links](…), [[Obsidian notes]], "- " lists, "- [ ]" tick boxes and "# " headings.
pub fn markdown(s: &str) -> Rich {
    let mut out = Rich::default();
    for (n, line) in s.split('\n').enumerate() {
        if n > 0 {
            out.text.push('\n');
        }
        let body = line.trim_start();
        out.text.push_str(&line[..line.len() - body.len()]);
        let hashes = body.bytes().take_while(|b| *b == b'#').count();
        if (1..=6).contains(&hashes) && body[hashes..].starts_with(' ') {
            let from = out.text.len();
            inline(body[hashes..].trim_start(), &mut out);
            out.marks.push((from, out.text.len(), Mark::Bold));
            continue;
        }
        let item = ["- ", "* ", "+ "].iter().find_map(|b| body.strip_prefix(b));
        let Some(item) = item else {
            inline(body, &mut out);
            continue;
        };
        if let Some(rest) = item.strip_prefix("[ ] ") {
            out.text.push_str("☐ ");
            inline(rest, &mut out);
        } else if let Some(rest) = item.strip_prefix("[x] ").or(item.strip_prefix("[X] ")) {
            out.text.push_str("☑ ");
            inline(rest, &mut out);
        } else {
            out.text.push_str("• ");
            inline(item, &mut out);
        }
    }
    out
}

/// Marks within one line.
fn inline(s: &str, out: &mut Rich) {
    let mut i = 0;
    while i < s.len() {
        let rest = &s[i..];
        // A backslash keeps the next mark as it is.
        if let Some(c) = rest.strip_prefix('\\').and_then(|r| r.chars().next())
            && "\\*_`~[]#-".contains(c)
        {
            out.text.push(c);
            i += 1 + c.len_utf8();
            continue;
        }
        if let Some(inner) = rest.strip_prefix('`')
            && let Some(end) = inner.find('`').filter(|e| *e > 0)
        {
            let from = out.text.len();
            out.text.push_str(&inner[..end]);
            out.marks.push((from, out.text.len(), Mark::Code));
            i += end + 2;
            continue;
        }
        if let Some(inner) = rest.strip_prefix("[[")
            && let Some(end) = inner.find("]]").filter(|e| *e > 0)
        {
            let name = inner[..end].rsplit('|').next().unwrap_or("");
            let from = out.text.len();
            out.text.push_str(name);
            out.marks.push((from, out.text.len(), Mark::Link));
            i += end + 4;
            continue;
        }
        if let Some(inner) = rest.strip_prefix('[')
            && let Some(mid) = inner.find("](").filter(|m| *m > 0)
            && !inner[..mid].contains('[')
            && let Some(end) = inner[mid..].find(')')
        {
            let from = out.text.len();
            inline(&inner[..mid], out);
            out.marks.push((from, out.text.len(), Mark::Link));
            i += 1 + mid + end + 1;
            continue;
        }
        let word_before = s[..i]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric);
        let found = [
            ("**", Mark::Bold),
            ("__", Mark::Bold),
            ("~~", Mark::Strike),
            ("*", Mark::Italic),
            ("_", Mark::Italic),
        ]
        .into_iter()
        .find_map(|(m, mark)| {
            let inner = rest.strip_prefix(m)?;
            // "snake_case" and "2 * 3 * 4" aren't marks.
            if inner.starts_with(char::is_whitespace) || (m.starts_with('_') && word_before) {
                return None;
            }
            let end = inner.match_indices(m).map(|(e, _)| e).find(|&e| {
                e > 0
                    && !inner[..e].ends_with(char::is_whitespace)
                    && !(m.starts_with('_')
                        && inner[e + m.len()..]
                            .chars()
                            .next()
                            .is_some_and(char::is_alphanumeric))
            })?;
            Some((m, mark, end))
        });
        if let Some((m, mark, end)) = found {
            let from = out.text.len();
            inline(&rest[m.len()..m.len() + end], out);
            out.marks.push((from, out.text.len(), mark));
            i += end + 2 * m.len();
            continue;
        }
        let c = rest.chars().next().unwrap_or(' ');
        out.text.push(c);
        i += c.len_utf8();
    }
}

fn rich(style: Style, s: &str) -> Rich {
    if style == Style::Body {
        markdown(s)
    } else {
        Rich::plain(s)
    }
}

/// Is this written right to left? Its first letter says.
pub fn rtl(s: &str) -> bool {
    s.chars()
        .find(|c| c.is_alphabetic())
        .is_some_and(|c| matches!(c as u32, 0x590..=0x8ff | 0xfb1d..=0xfdff | 0xfe70..=0xfeff | 0x10800..=0x10fff | 0x1e800..=0x1efff))
}

/// One paragraph of `r` (with no line breaks in it), wrapped to `w`; or when `cut`, on one
/// line that ends in "…".
fn lay(style: Style, r: &Rich, w: f64, cut: bool, rtl: bool) -> Layout {
    Layout::new(
        r,
        &How {
            size: style.size_for(rtl),
            strong: style != Style::Body,
            // As big beside the theme's letters as it should be.
            code: style.size() / Theme::now().scale() * 0.94,
            w,
            cut,
            rtl,
        },
    )
}

struct Paragraph {
    layout: Layout,
    top: f64,
    /// Where it starts in the text shown (bytes).
    start: usize,
    len: usize,
    first_line: usize,
    lines: usize,
}

/// A text's lines, once wrapped.
#[derive(Default)]
pub struct Lines {
    /// The bottom of each line, from the top of the text.
    bottoms: Vec<f64>,
    /// Where each line starts in the text shown (bytes).
    starts: Vec<usize>,
    paragraphs: Vec<Paragraph>,
    rich: Rich,
}

impl Lines {
    pub fn count(&self) -> usize {
        self.bottoms.len()
    }
    /// How tall the first `n` lines are.
    pub fn height(&self, n: usize) -> f64 {
        match n.min(self.bottoms.len()) {
            0 => 0.0,
            n => self.bottoms[n - 1],
        }
    }
    /// How many lines fit in `h`.
    pub fn fitting(&self, h: f64) -> usize {
        self.bottoms.iter().take_while(|b| **b <= h + 0.5).count()
    }
}

fn key(of: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    h.finish()
}

/// Keeps what `make` gives under `key`, as text is measured many times a frame.
fn remember<T: Clone>(cache: &RefCell<HashMap<u64, T>>, key: u64, make: impl FnOnce() -> T) -> T {
    if let Some(v) = cache.borrow().get(&key) {
        return v.clone();
    }
    let v = make();
    let mut c = cache.borrow_mut();
    if c.len() > 4000 {
        c.clear();
    }
    c.insert(key, v.clone());
    v
}

thread_local! {
    static LINES: RefCell<HashMap<u64, Rc<Lines>>> = RefCell::new(HashMap::new());
    static LABELS: RefCell<HashMap<u64, Rc<Label>>> = RefCell::new(HashMap::new());
}

/// `s` wrapped to `w` at 100%.
pub fn lines(style: Style, s: &str, w: f64) -> Rc<Lines> {
    LINES.with(|c| {
        remember(c, key((Theme::now(), style, w.to_bits(), s)), || {
            let mut out = Lines {
                rich: rich(style, s),
                ..Default::default()
            };
            let (mut top, mut start) = (0.0, 0);
            for p in out.rich.text.clone().split('\n') {
                let len = p.len();
                let layout = lay(style, &out.rich.slice(start, start + len), w, false, rtl(p));
                let first_line = out.bottoms.len();
                for (from, bottom) in layout.lines() {
                    out.starts.push(start + from);
                    out.bottoms.push(top + bottom);
                }
                out.paragraphs.push(Paragraph {
                    layout,
                    top,
                    start,
                    len,
                    first_line,
                    lines: out.bottoms.len() - first_line,
                });
                top = out.bottoms.last().copied().unwrap_or(top);
                start += len + 1;
            }
            Rc::new(out)
        })
    })
}

/// Draws the first `n` lines of `s` wrapped to `w` (at 100%), its top left at `x`, `y` on
/// screen, `zoom` times as large; "…" ends the last line when there's more.
#[allow(clippy::too_many_arguments)]
pub fn paint(
    g: &Gfx,
    style: Style,
    s: &str,
    (x, y): Pt,
    w: f64,
    zoom: f64,
    n: usize,
    (c, a): (Rgb, f64),
) {
    let all = lines(style, s, w);
    let n = n.min(all.count());
    let show = |l: &Layout, top: f64| g.text(l, (x, y + top * zoom), zoom, c, a);
    for p in all.paragraphs.iter().filter(|p| p.first_line < n) {
        let cut = p.first_line + p.lines > n || (p.first_line + p.lines == n && n < all.count());
        if !cut {
            show(&p.layout, p.top);
            continue;
        }
        // The whole lines, then the last one cut short.
        let (from, end) = (all.starts[n - 1], p.start + p.len);
        let dir = rtl(&all.rich.text[p.start..end]);
        if from > p.start {
            let whole = all.rich.slice(p.start, from);
            show(&lay(style, &whole, w, false, dir), p.top);
        }
        let mut last = all.rich.slice(from, end);
        if p.first_line + p.lines == n {
            last.text.push('…');
        }
        show(&lay(style, &last, w, true, dir), all.height(n - 1));
    }
}

/// A short piece of text on one line (a button's, a pill's), and its size.
pub struct Label {
    layout: Layout,
    pub w: f64,
    pub h: f64,
}

impl Label {
    pub fn paint(&self, g: &Gfx, at: Pt, c: Rgb, a: f64) {
        g.text(&self.layout, at, 1.0, c, a);
    }
}

/// `s` on one line at `size` (bigger in a theme with small letters); "…" ends it when it's wider than `max`.
pub fn label(s: &str, size: f64, strong: bool, max: Option<f64>) -> Rc<Label> {
    let size = Theme::now().size_for(size * Theme::now().scale(), rtl(s));
    let key = key((
        Theme::now(),
        s,
        size.to_bits(),
        strong,
        max.map(f64::to_bits),
    ));
    LABELS.with(|c| {
        remember(c, key, || {
            let layout = Layout::new(
                &Rich::plain(s),
                &How {
                    size,
                    strong,
                    code: size,
                    w: max.unwrap_or(1e5),
                    cut: true,
                    rtl: false,
                },
            );
            let (w, h) = layout.size();
            Rc::new(Label { layout, w, h })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_is_taken_out_and_marked() {
        let r = markdown("Use **Inter** and `cargo run`\n- one\n- [x] two\n# Three");
        assert_eq!(r.text, "Use Inter and cargo run\n• one\n☑ two\nThree");
        let of = |m: Mark| {
            r.marks
                .iter()
                .filter(|x| x.2 == m)
                .map(|x| &r.text[x.0..x.1])
                .collect::<Vec<_>>()
        };
        assert_eq!(of(Mark::Bold), ["Inter", "Three"]);
        assert_eq!(of(Mark::Code), ["cargo run"]);
        let r = markdown("[site](https://a.b) and [[Note|the note]] **a *b* c**");
        assert_eq!(r.text, "site and the note a b c");
        assert_eq!(r.marks.iter().filter(|m| m.2 == Mark::Link).count(), 2);
    }

    #[test]
    fn what_only_looks_like_markdown_stays() {
        for s in [
            "snake_case_name",
            "2 * 3 * 4",
            "a ** b",
            "**open",
            "[not a link]",
            "-5 degrees",
            "``",
            "تصميم *",
            "#hashtag",
        ] {
            assert_eq!(markdown(s).text, s);
            assert!(markdown(s).marks.is_empty(), "{s}");
        }
        assert_eq!(markdown(r"\*kept\*").text, "*kept*");
    }

    #[test]
    fn wide_letters_take_more_lines_than_narrow_ones() {
        let (wide, narrow) = ("WWWW ".repeat(20), "iiii ".repeat(20));
        let (a, b) = (
            lines(Style::Body, &wide, 264.0).count(),
            lines(Style::Body, &narrow, 264.0).count(),
        );
        assert!(a > b, "{a} {b}");
        assert_eq!(
            lines(Style::Body, "One short line of text.", 264.0).count(),
            1
        );
    }

    #[test]
    fn lines_know_where_they_start_and_end() {
        let s = "First paragraph, long enough to wrap onto a second line.\n\nتصميم الصفحة";
        let l = lines(Style::Body, s, 200.0);
        assert!(l.count() >= 4, "{}", l.count());
        assert!(l.bottoms.windows(2).all(|b| b[1] > b[0]));
        assert!(l.starts.is_sorted());
        assert_eq!(&s[l.starts[l.count() - 1]..], "تصميم الصفحة");
        assert_eq!(l.fitting(l.height(2)), 2);
        assert_eq!(lines(Style::Body, "", 200.0).count(), 1);
    }

    #[test]
    fn arabic_is_right_to_left() {
        assert!(rtl("تصميم الصفحة"));
        assert!(!rtl("Design"));
        assert!(!rtl("123"));
    }
}
