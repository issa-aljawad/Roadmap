//! Exporting a roadmap: an Obsidian canvas (cards, wires and groups where they are, in
//! the open JSON Canvas format, jsoncanvas.org), Markdown (the cards in order, plus a Mermaid flowchart of how
//! they connect, which Obsidian, GitHub and many editors draw), and a PNG of the space.

use crate::gfx::{Gfx, Pictures};
use crate::model::{self, CardKind, Item, Roadmap};
use crate::progress;
use crate::space::{self, Camera, Sel};
use crate::space_draw::{self, SpaceScene};
use crate::theme::Palette;
use serde_json::json;
use std::fmt::Write;
use std::path::Path;
use windows_canvas::GpuDevice;

/// Text for inside a Mermaid node label.
fn mermaid_text(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if matches!(c, '"' | '\n' | '\r' | '[' | ']' | '{' | '}' | '|') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let t = t.trim().to_string();
    if t.is_empty() { "Untitled".into() } else { t }
}

/// The cards top to bottom, then left to right, as they sit in the space.
fn reading_order(r: &Roadmap) -> Vec<&Item> {
    let mut v: Vec<&Item> = r.items.iter().collect();
    v.sort_by(|a, b| {
        let (pa, pb) = (a.pos.unwrap_or([0.0, 0.0]), b.pos.unwrap_or([0.0, 0.0]));
        pa[1].total_cmp(&pb[1]).then(pa[0].total_cmp(&pb[0]))
    });
    v
}

pub fn markdown(r: &Roadmap) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# {}\n", r.name);
    for it in reading_order(r) {
        let title = if it.title.trim().is_empty() {
            "Untitled"
        } else {
            it.title.trim()
        };
        match it.kind {
            CardKind::Title => {
                let _ = writeln!(out, "## {title}\n");
            }
            CardKind::Description => {
                let _ = writeln!(out, "### {title}\n");
                if !it.notes.trim().is_empty() {
                    let _ = writeln!(out, "{}\n", it.notes.trim());
                }
            }
            CardKind::Image => {
                let path = it
                    .image
                    .as_deref()
                    .and_then(crate::images::path)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                let _ = writeln!(out, "![{}](<{path}>)\n", it.title.trim());
            }
        }
        let after: Vec<&str> = it
            .after
            .iter()
            .filter_map(|a| r.item(a))
            .map(|a| a.title.as_str())
            .collect();
        if !after.is_empty() {
            let _ = writeln!(out, "_After: {}_\n", after.join(", "));
        }
    }
    if !r.items.is_empty() {
        let _ = writeln!(out, "## Map\n\n```mermaid\nflowchart TD");
        let node = |out: &mut String, it: &Item| {
            let label = mermaid_text(&it.title);
            let _ = match it.kind {
                CardKind::Title => writeln!(out, "    c{}[\"{label}\"]", it.id),
                CardKind::Description => writeln!(out, "    c{}(\"{label}\")", it.id),
                CardKind::Image => writeln!(out, "    c{}[/\"{label}\"/]", it.id),
            };
        };
        let order = reading_order(r);
        for g in &r.groups {
            let _ = writeln!(out, "    subgraph g{}[\"{}\"]", g.id, mermaid_text(&g.name));
            for it in order.iter().filter(|i| i.group.as_ref() == Some(&g.id)) {
                node(&mut out, it);
            }
            let _ = writeln!(out, "    end");
        }
        for it in order.iter().filter(|i| i.group.is_none()) {
            node(&mut out, it);
        }
        for (a, b) in r.links() {
            let _ = writeln!(out, "    c{a} --> c{b}");
        }
        let _ = writeln!(out, "```");
    }
    out
}

/// Obsidian's text is larger than the cards', so everything is spread out by this much.
const CANVAS_SCALE: f64 = 1.25;

fn side_name(s: space::Side) -> &'static str {
    match s {
        space::Side::Top => "top",
        space::Side::Right => "right",
        space::Side::Bottom => "bottom",
        space::Side::Left => "left",
    }
}

/// A card's text as an Obsidian note: its title as a heading, then its text.
fn canvas_text(it: &Item, done: bool) -> String {
    let title = it.title.trim();
    let title = if title.is_empty() { "Untitled" } else { title };
    let tick = if done { "✅ " } else { "" };
    match it.kind {
        CardKind::Title => format!("# {tick}{title}"),
        _ if it.notes.trim().is_empty() => format!("### {tick}{title}"),
        _ => format!("### {tick}{title}\n\n{}", it.notes.trim()),
    }
}

/// The roadmap as JSON Canvas. `picture` gives the path to write for a picture's file
/// name, or None when it's missing.
fn canvas_json(r: &Roadmap, picture: impl Fn(&str) -> Option<String>) -> serde_json::Value {
    let n = |v: f64| (v * CANVAS_SCALE).round() as i64;
    let color = |v: &mut serde_json::Value, c: Option<&String>| {
        let hex = c.and_then(|c| model::COLORS.iter().find(|x| x.0 == c));
        if let Some((_, _, hex)) = hex {
            v["color"] = json!(format!("#{hex:06x}"));
        }
    };
    // Canvases can't fold groups, so folded ones are written open.
    let mut open = r.clone();
    for g in &mut open.groups {
        g.folded = false;
    }
    let r = &open;
    let plan = progress::plan(r);
    let mut nodes = vec![];
    for g in &r.groups {
        let Some(f) = space::group_rect(r, &g.id) else {
            continue;
        };
        let mut v = json!({
            "id": format!("g{}", g.id), "type": "group", "label": g.name,
            "x": n(f.x), "y": n(f.y), "width": n(f.w), "height": n(f.h),
        });
        color(&mut v, g.color.as_ref());
        nodes.push(v);
    }
    for (it, p) in r.items.iter().zip(&plan.cards) {
        let Some(f) = space::rect(it) else { continue };
        let mut v = json!({
            "id": it.id, "x": n(f.x), "y": n(f.y), "width": n(f.w), "height": n(f.h),
        });
        let file = (it.kind == CardKind::Image)
            .then(|| it.image.as_deref().and_then(&picture))
            .flatten();
        match file {
            Some(file) => {
                v["type"] = json!("file");
                v["file"] = json!(file);
            }
            None => {
                v["type"] = json!("text");
                v["text"] = json!(canvas_text(it, p.step && p.done));
            }
        }
        color(&mut v, it.color.as_ref());
        nodes.push(v);
    }
    let mut edges = vec![];
    for (a, b) in r.links() {
        let (Some(x), Some(y)) = (r.item(&a), r.item(&b)) else {
            continue;
        };
        let Some((_, from, to)) = space::link_wire(r, x, y, &Camera::default()) else {
            continue;
        };
        edges.push(json!({
            "id": format!("{a}-{b}"),
            "fromNode": a, "fromSide": side_name(from),
            "toNode": b, "toSide": side_name(to),
        }));
    }
    json!({ "nodes": nodes, "edges": edges })
}

/// Writes the roadmap as an Obsidian canvas at `path`, with copies of its pictures in a
/// folder beside it. Obsidian finds pictures by their place in the vault, so gives
/// false when there are some and `path` isn't in a vault.
pub fn canvas(r: &Roadmap, path: &Path) -> Result<bool, String> {
    let dir = path.parent().ok_or("No folder to save in")?;
    let vault = dir.ancestors().find(|d| d.join(".obsidian").is_dir());
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let pictures = dir.join(format!("{stem} pictures"));
    let mut copied = std::collections::HashMap::new();
    for name in r.items.iter().filter_map(|i| i.image.as_deref()) {
        let Some(from) = crate::images::path(name).filter(|p| p.is_file()) else {
            continue;
        };
        std::fs::create_dir_all(&pictures).map_err(|e| e.to_string())?;
        let to = pictures.join(name);
        std::fs::copy(&from, &to).map_err(|e| e.to_string())?;
        let shown = to.strip_prefix(vault.unwrap_or(dir)).unwrap_or(&to);
        copied.insert(name.to_string(), shown.to_string_lossy().replace('\\', "/"));
    }
    let json = canvas_json(r, |name| copied.get(name).cloned());
    let data = serde_json::to_vec_pretty(&json).map_err(|e| e.to_string())?;
    std::fs::write(path, data).map_err(|e| e.to_string())?;
    Ok(vault.is_some() || copied.is_empty())
}

/// The whole space as a PNG, at twice the size for sharp text.
pub fn png(r: &Roadmap, pal: Palette, path: &std::path::Path) -> Result<(), String> {
    let b = space::bounds(r).ok_or("There are no cards to export")?;
    let margin = 60.0;
    let (width, height) = ((b.w + 2.0 * margin).ceil(), (b.h + 2.0 * margin).ceil());
    let cam = Camera {
        zoom: 1.0,
        x: b.x - margin,
        y: b.y - margin,
    };
    // Twice the size, unless that's more than a picture this big should be (or than the
    // graphics card can draw at once).
    let fits = |k: f64| width.max(height) * k <= 16_000.0 && width * height * k * k <= 1.6e8;
    let scale = if fits(2.0) { 2.0 } else { 1.0 };
    if !fits(scale) {
        return Err("The roadmap is too big for one picture".into());
    }
    let (w, h) = ((width * scale) as u32, (height * scale) as u32);
    // The camera does the scaling, so text and lines are drawn sharp at that size.
    let cam = Camera { zoom: scale, ..cam };
    let plan = progress::plan(r);
    let scene = SpaceScene {
        doc: r,
        plan: &plan,
        show_next: false,
        cam: &cam,
        sel: &Sel::None,
        picked: &[],
        hover: &space::Hit::None,
        wiring: None,
        marquee: None,
        cut: &[],
        resizing: None,
        connections: true,
        editing: None,
        floats: &[],
        pal,
        width: w as f64,
        height: h as f64,
        still: true,
        minimap: false,
        map_held: false,
    };
    let say = |e: windows_core::Error| e.message().to_string();
    let device = GpuDevice::new_or_warp().map_err(say)?;
    let target = device.create_render_target(w, h).map_err(say)?;
    let pictures = Pictures::default();
    target
        .draw(|s| {
            space_draw::paint(&Gfx::new(s, &device, &pictures)?, &scene);
            Ok(())
        })
        .map_err(say)?;
    let mut px = target.read_pixels().map_err(say)?;
    // Blue and red the other way round, for the PNG.
    for p in px.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        p[3] = 255;
    }
    image::RgbaImage::from_raw(w, h, px)
        .ok_or("Couldn’t draw the picture")?
        .save_with_format(path, image::ImageFormat::Png)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvases_follow_the_json_canvas_format() {
        let mut r = Roadmap::default();
        for (id, kind, y) in [
            ("a", CardKind::Title, 0.0),
            ("b", CardKind::Description, 200.0),
            ("p", CardKind::Image, 400.0),
            ("q", CardKind::Image, 800.0),
        ] {
            r.add_item(Item {
                id: id.into(),
                title: id.to_uppercase(),
                kind,
                pos: Some([0.0, y]),
                image: (kind == CardKind::Image).then(|| format!("{id}.png")),
                ..Default::default()
            });
        }
        let b = r.item_mut("b").unwrap();
        b.notes = "Some **words**".into();
        b.color = Some("green".into());
        b.status = model::Status::Done;
        r.link("a", "b").unwrap();
        let g = r.add_group("Phase 1", &["b".into(), "p".into()]);
        r.group_mut(&g).unwrap().folded = true;
        let v = canvas_json(&r, |f| (f == "p.png").then(|| format!("x/{f}")));
        let nodes = v["nodes"].as_array().unwrap();
        let node = |id: &str| nodes.iter().find(|n| n["id"] == id).unwrap();
        assert_eq!(nodes.len(), 5);
        for n in nodes {
            for key in ["x", "y", "width", "height"] {
                assert!(n[key].is_i64(), "{key} of {n}");
            }
        }
        assert_eq!(nodes[0]["type"], "group"); // groups first, so they're behind
        assert_eq!(nodes[0]["label"], "Phase 1");
        assert_eq!(node("a")["text"], "# A");
        assert_eq!(node("b")["text"], "### ✅ B\n\nSome **words**");
        assert_eq!(node("b")["color"], "#3a944a");
        assert_eq!(
            (&node("p")["type"], &node("p")["file"]),
            (&json!("file"), &json!("x/p.png"))
        );
        assert_eq!(node("q")["type"], "text"); // its picture is missing
        let e = &v["edges"][0];
        assert_eq!(
            (&e["fromNode"], &e["fromSide"]),
            (&json!("a"), &json!("bottom"))
        );
        assert_eq!((&e["toNode"], &e["toSide"]), (&json!("b"), &json!("top")));
        assert!(markdown(&r).contains("[\"Phase 1\"]\n"));
    }

    #[test]
    fn markdown_has_the_cards_and_a_flowchart() {
        let mut r = Roadmap {
            name: "Launch".into(),
            ..Default::default()
        };
        r.add_item(Item {
            id: "a".into(),
            title: "Plan".into(),
            kind: CardKind::Title,
            pos: Some([0.0, 0.0]),
            ..Default::default()
        });
        r.add_item(Item {
            id: "b".into(),
            title: "Design \"v1\"".into(),
            notes: "Sketch the screens".into(),
            pos: Some([0.0, 200.0]),
            ..Default::default()
        });
        r.link("a", "b").unwrap();
        let md = markdown(&r);
        assert!(md.starts_with("# Launch"));
        assert!(md.find("## Plan").unwrap() < md.find("### Design").unwrap());
        assert!(md.contains("Sketch the screens"));
        assert!(md.contains("_After: Plan_"));
        assert!(md.contains("flowchart TD"));
        assert!(md.contains("ca --> cb"));
        assert!(md.contains("cb(\"Design  v1\")"));
    }
}
