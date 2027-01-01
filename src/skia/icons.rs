//! The pictures on buttons, as lines in a 24 by 24 square. They're from Lucide
//! (https://lucide.dev; see `data/lucide-LICENSE.txt`), and called by the codes that the
//! same pictures have in Windows' icon font, as that's how the app names them.

use crate::gfx::{Gfx, Pt, Rgb};
use skia_safe::Path;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Draws icon `name` centred on `at`, `size` across.
pub fn draw(g: &Gfx, name: &str, at: Pt, size: f64, c: Rgb, a: f64) {
    thread_local! {
        static READ: RefCell<HashMap<String, Rc<Vec<Path>>>> = RefCell::default();
    }
    let paths = READ.with(|r| {
        let mut r = r.borrow_mut();
        if let Some(p) = r.get(name) {
            return p.clone();
        }
        let found = ALL.iter().find(|i| i.0 == name).map_or(&[][..], |i| i.1);
        let p = Rc::new(found.iter().filter_map(Path::from_svg).collect::<Vec<_>>());
        r.insert(name.to_string(), p.clone());
        p
    });
    // Lucide's fill their square a little less than Windows' do.
    g.strokes(&paths, at, size * 1.12, c, a, (size * 0.085).max(1.0));
}

const ALL: [(&str, &[&str]); 28] = [
    // palette
    (
        "\u{E790}",
        &[
            "M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8z",
            "M13 6.5a0.5 0.5 0 1 0 1 0a0.5 0.5 0 1 0 -1 0z",
            "M17 10.5a0.5 0.5 0 1 0 1 0a0.5 0.5 0 1 0 -1 0z",
            "M6 12.5a0.5 0.5 0 1 0 1 0a0.5 0.5 0 1 0 -1 0z",
            "M8 7.5a0.5 0.5 0 1 0 1 0a0.5 0.5 0 1 0 -1 0z",
        ],
    ),
    // ellipsis
    (
        "\u{E712}",
        &[
            "M11 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0z",
            "M18 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0z",
            "M4 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0z",
        ],
    ),
    // chevron-down
    ("\u{E70D}", &["m6 9 6 6 6-6"]),
    // chevron-right
    ("\u{E76C}", &["m9 18 6-6-6-6"]),
    // plus
    ("\u{E710}", &["M5 12h14", "M12 5v14"]),
    // minus
    ("\u{E738}", &["M5 12h14"]),
    // check
    ("\u{E73E}", &["M20 6 9 17l-5-5"]),
    // group
    (
        "\u{F168}",
        &[
            "M3 7V5c0-1.1.9-2 2-2h2",
            "M17 3h2c1.1 0 2 .9 2 2v2",
            "M21 17v2c0 1.1-.9 2-2 2h-2",
            "M7 21H5c-1.1 0-2-.9-2-2v-2",
            "M8 7h5a1 1 0 0 1 1 1v3a1 1 0 0 1 -1 1h-5a1 1 0 0 1 -1 -1v-3a1 1 0 0 1 1 -1z",
            "M11 12h5a1 1 0 0 1 1 1v3a1 1 0 0 1 -1 1h-5a1 1 0 0 1 -1 -1v-3a1 1 0 0 1 1 -1z",
        ],
    ),
    // lock
    (
        "\u{E72E}",
        &[
            "M5 11h14a2 2 0 0 1 2 2v7a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-7a2 2 0 0 1 2 -2z",
            "M7 11V7a5 5 0 0 1 10 0v4",
        ],
    ),
    // copy
    (
        "\u{E8C8}",
        &[
            "M10 8h10a2 2 0 0 1 2 2v10a2 2 0 0 1 -2 2h-10a2 2 0 0 1 -2 -2v-10a2 2 0 0 1 2 -2z",
            "M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2",
        ],
    ),
    // trash-2
    (
        "\u{E74D}",
        &[
            "M10 11v6",
            "M14 11v6",
            "M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6",
            "M3 6h18",
            "M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2",
        ],
    ),
    // mouse-pointer-2
    (
        "\u{E8B0}",
        &[
            "M13.97 15.76a3 3 0 0 1 1.8-1.8l5.71-2.08a1 1 0 0 0-.1-1.8l-17-7a1 1 0 0 0-1.3 1.3l7 17a1 1 0 0 0 1.86-.04z",
        ],
    ),
    // hand
    (
        "\u{E7C2}",
        &[
            "M18 11V6a2 2 0 0 0-2-2 2 2 0 0 0-2 2",
            "M14 10V4a2 2 0 0 0-2-2 2 2 0 0 0-2 2v2",
            "M10 10.5V6a2 2 0 0 0-2-2 2 2 0 0 0-2 2v8",
            "M18 8a2 2 0 1 1 4 0v6a8 8 0 0 1-8 8h-2c-2.8 0-4.5-.86-5.99-2.34l-3.6-3.6a2 2 0 0 1 2.83-2.82L7 15",
        ],
    ),
    // scissors
    (
        "\u{E8C6}",
        &[
            "M3 6a3 3 0 1 0 6 0a3 3 0 1 0 -6 0z",
            "M8.12 8.12 12 12",
            "M20 4 8.12 15.88",
            "M3 18a3 3 0 1 0 6 0a3 3 0 1 0 -6 0z",
            "M14.8 14.8 20 20",
        ],
    ),
    // undo-2
    (
        "\u{E7A7}",
        &[
            "M9 14 4 9l5-5",
            "M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5 5.5 5.5 0 0 1-5.5 5.5H11",
        ],
    ),
    // redo-2
    (
        "\u{E7A6}",
        &[
            "m15 14 5-5-5-5",
            "M20 9H9.5A5.5 5.5 0 0 0 4 14.5 5.5 5.5 0 0 0 9.5 20H13",
        ],
    ),
    // image
    (
        "\u{E8B9}",
        &[
            "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2z",
            "M7 9a2 2 0 1 0 4 0a2 2 0 1 0 -4 0z",
            "m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21",
        ],
    ),
    // type
    (
        "\u{E8D2}",
        &[
            "M12 4v16",
            "M4 7V5a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v2",
            "M9 20h6",
        ],
    ),
    // file-text
    (
        "\u{E8A4}",
        &[
            "M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z",
            "M14 2v5a1 1 0 0 0 1 1h5",
            "M10 9H8",
            "M16 13H8",
            "M16 17H8",
        ],
    ),
    // link
    (
        "\u{E71B}",
        &[
            "m11 6 1.5-1.5a5 5 0 0 1 8.415 3.51A5 5 0 0 1 19.5 11.5L18 13",
            "m13 18-1.5 1.5a5 5 0 0 1-8.415-3.51A5 5 0 0 1 4.5 12.5L6 11",
            "m9 15 6-6",
        ],
    ),
    // search
    (
        "\u{E721}",
        &["m21 21-4.34-4.34", "M3 11a8 8 0 1 0 16 0a8 8 0 1 0 -16 0z"],
    ),
    // clipboard-paste
    (
        "\u{E77F}",
        &[
            "M12 14h8",
            "M16 4h2a2 2 0 0 1 2 2v2.37",
            "m17 17 3-3-3-3",
            "M8 4H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-.37",
            "M9 2h6a1 1 0 0 1 1 1v2a1 1 0 0 1 -1 1h-6a1 1 0 0 1 -1 -1v-2a1 1 0 0 1 1 -1z",
        ],
    ),
    // box-select
    (
        "\u{E8B3}",
        &[
            "M5 3a2 2 0 0 0-2 2",
            "M19 3a2 2 0 0 1 2 2",
            "M21 19a2 2 0 0 1-2 2",
            "M5 21a2 2 0 0 1-2-2",
            "M9 3h1",
            "M9 21h1",
            "M14 3h1",
            "M14 21h1",
            "M3 9v1",
            "M21 9v1",
            "M3 14v1",
            "M21 14v1",
        ],
    ),
    // layout-grid
    (
        "\u{F0E2}",
        &[
            "M4 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1 -1 1h-5a1 1 0 0 1 -1 -1v-5a1 1 0 0 1 1 -1z",
            "M15 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1 -1 1h-5a1 1 0 0 1 -1 -1v-5a1 1 0 0 1 1 -1z",
            "M15 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1 -1 1h-5a1 1 0 0 1 -1 -1v-5a1 1 0 0 1 1 -1z",
            "M4 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1 -1 1h-5a1 1 0 0 1 -1 -1v-5a1 1 0 0 1 1 -1z",
        ],
    ),
    // maximize
    (
        "\u{E9A6}",
        &[
            "M8 3H5a2 2 0 0 0-2 2v3",
            "M21 8V5a2 2 0 0 0-2-2h-3",
            "M3 16v3a2 2 0 0 0 2 2h3",
            "M16 21h3a2 2 0 0 0 2-2v-3",
        ],
    ),
    // square
    (
        "\u{E922}",
        &["M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2z"],
    ),
    // copy
    (
        "\u{E923}",
        &[
            "M10 8h10a2 2 0 0 1 2 2v10a2 2 0 0 1 -2 2h-10a2 2 0 0 1 -2 -2v-10a2 2 0 0 1 2 -2z",
            "M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2",
        ],
    ),
    // x
    ("\u{E8BB}", &["M18 6 6 18", "m6 6 12 12"]),
];
