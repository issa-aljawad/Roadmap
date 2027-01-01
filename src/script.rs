//! Trying things out without the mouse: the steps of `ROADMAP_SCRIPT`, which the window
//! does one after another, half a second apart.

use crate::app::{App, Ask, BarMore, Button, Cmd, Mods, Panel, Tool};
use crate::model::CardKind;
use crate::theme::Theme;

/// The steps asked for, separated by ";".
pub fn steps() -> Vec<String> {
    let all = std::env::var("ROADMAP_SCRIPT").unwrap_or_default();
    all.split(';')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Does one step, and prints what came of it.
pub fn step(a: &mut App, step: &str) {
    let (what, rest) = step.split_once(':').unwrap_or((step, ""));
    let v: Vec<f64> = rest
        .split(',')
        .filter_map(|x| x.trim().parse().ok())
        .collect();
    let none = Mods::default();
    match (what, &v[..]) {
        ("drag", [x, y, dx, dy]) => {
            a.press((*x, *y), Button::Left, none);
            a.motion((x + dx / 2.0, y + dy / 2.0));
            a.motion((x + dx, y + dy));
            a.release((x + dx, y + dy));
        }
        // Leaves the button down, to look at a drag halfway.
        ("hold", [x, y, dx, dy]) => {
            a.press((*x, *y), Button::Left, none);
            a.motion((x + dx, y + dy));
        }
        ("point", [x, y]) => a.motion((*x, *y)),
        ("right", [x, y]) => {
            a.press((*x, *y), Button::Right, none);
            a.release((*x, *y));
        }
        ("select", ns) => {
            let ids = ns.iter().filter_map(|n| a.doc.items.get(*n as usize));
            let ids = ids.map(|i| i.id.clone()).collect();
            a.set_picked(ids);
        }
        ("key", [k]) => {
            a.key(*k as u32, none);
        }
        ("row", [k]) => a.spot_run(*k as usize),
        ("more", _) => {
            a.more = if rest == "align" {
                BarMore::Align
            } else {
                BarMore::Colors
            };
            a.refresh = true;
        }
        ("open", [k]) => {
            let id = a.store.roadmaps.get(*k as usize).map(|r| r.id.clone());
            if let Some(id) = id {
                a.open_roadmap(&id);
            }
        }
        ("do", _) => {
            let cmd = match rest {
                "edit" => Cmd::Edit,
                "rename" => Cmd::Rename,
                "group" => Cmd::Group,
                "undo" => Cmd::Undo,
                "tidy" => Cmd::Tidy,
                "fit" => Cmd::ZoomFit,
                "new" => Cmd::NewRoadmap,
                "delete" => Cmd::Delete,
                "delete-roadmap" => Cmd::DeleteRoadmap(a.doc.id.clone()),
                "shortcuts" => Cmd::Shortcuts,
                "about" => Cmd::About,
                "maps" => Cmd::Show(Panel::Maps),
                "themes" => Cmd::Show(Panel::Themes),
                "cut-tool" => Cmd::SetTool(Tool::Cut),
                _ => return println!("no such command: {rest}"),
            };
            a.run(cmd);
        }
        ("body", _) if a.editor.as_ref().is_some_and(|e| e.kind != CardKind::Title) => {
            a.asks.push(Ask::FocusBody)
        }
        ("theme", _) => a.run(Cmd::SetTheme(Theme::of(rest))),
        ("close", _) => {}
        _ => println!("no such step: {step}"),
    }
    {
        let d = &a.doc;
        println!(
            "{step} -> {} cards, {} wires, {} groups, picked {:?}, zoom {:.2}",
            d.items.len(),
            d.links().len(),
            d.groups.len(),
            a.picked(),
            a.cam.zoom
        );
    }
}
