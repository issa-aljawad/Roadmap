//! Trying the window out: the steps of `ROADMAP_SCRIPT` that are about the mouse, the keys
//! and what it looks like (the others are in `script`). With `ROADMAP_UNSEEN=<width>x
//! <height>[@<scale>]` they're done without opening a window at all.

use super::gfx::{Gfx, draw_to_pixels};
use super::ui::{Key, Ui};
use crate::app::{App, Button, Mods};
use crate::gfx::Pt;
use crate::script;
use crate::store::Store;
use std::time::Duration;

/// Does all the steps, one after another.
pub fn run(size: &str) -> Result<(), String> {
    let read = || {
        let (size, k) = size.split_once('@').unwrap_or((size, "1"));
        let (w, h) = size.split_once('x')?;
        Some(((w.parse().ok()?, h.parse().ok()?), k.parse().ok()?))
    };
    let (size, k) = read().ok_or("ROADMAP_UNSEEN should be like 1280x800 or 1280x800@2")?;
    let mut ui = Ui::new(App::open(Store::open()));
    draw(&mut ui, size, k)?;
    for s in script::steps() {
        let go_on = step(&mut ui, &s, size, k);
        // Until nothing moves any more.
        draw(&mut ui, size, k)?;
        while ui.app.moving() {
            std::thread::sleep(Duration::from_millis(15));
            draw(&mut ui, size, k)?;
        }
        if !go_on {
            break;
        }
    }
    ui.finish();
    Ok(())
}

/// Does one step; false when it's the last.
pub fn step(ui: &mut Ui, step: &str, size: (u32, u32), k: f64) -> bool {
    let none = Mods::default();
    let (what, rest) = step.split_once(':').unwrap_or((step, ""));
    match (what, place(rest)) {
        ("close", _) => return false,
        ("shot", _) => match shot(ui, rest, size, k) {
            Ok(()) => println!("{rest}"),
            Err(e) => println!("{rest}: {e}"),
        },
        ("over", Some(at)) => ui.moved(at),
        ("click" | "menu", Some(at)) => {
            let b = if what == "menu" {
                Button::Right
            } else {
                Button::Left
            };
            ui.moved(at);
            ui.pressed(at, b, none);
            ui.released(at, b);
        }
        // Presses at the last place, and lets go here.
        ("pull", Some(at)) => {
            if let Some(from) = ui.pointer() {
                ui.pressed(from, Button::Left, none);
                ui.moved(at);
                ui.released(at, Button::Left);
            }
        }
        ("wheel", _) => ui.wheel(rest.parse().unwrap_or(0), false, none),
        ("type", _) => ui.composed(rest),
        // Like "ctrl+shift+90": Windows' code for the key.
        ("press", _) => {
            let code = rest.rsplit('+').next().and_then(|c| c.parse().ok());
            ui.key(&Key {
                code: code.unwrap_or(0),
                mods: Mods {
                    ctrl: rest.contains("ctrl"),
                    shift: rest.contains("shift"),
                },
                alt: rest.contains("alt"),
                text: None,
            });
        }
        // How long drawing the window takes, in pixels for the screen.
        ("speed", _) => {
            let mut px = vec![0; size.0 as usize * size.1 as usize];
            let t = std::time::Instant::now();
            for _ in 0..30 {
                super::window::paint(ui, &mut px, size, k);
            }
            println!(
                "{:.1} ms a frame",
                t.elapsed().as_secs_f64() * 1000.0 / 30.0
            );
        }
        ("wait", _) => std::thread::sleep(Duration::from_millis(rest.parse().unwrap_or(0))),
        _ => script::step(&mut ui.app, step),
    }
    ui.settle();
    ui.dirty = true;
    true
}

fn place(s: &str) -> Option<Pt> {
    let (x, y) = s.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

fn draw(ui: &mut Ui, (w, h): (u32, u32), k: f64) -> Result<Vec<u8>, String> {
    draw_to_pixels(w, h, |g: &Gfx| {
        g.c.scale((k as f32, k as f32));
        ui.paint(g.c, w as f64 / k, h as f64 / k);
    })
}

/// Keeps a picture of the window.
fn shot(ui: &mut Ui, to: &str, (w, h): (u32, u32), k: f64) -> Result<(), String> {
    let mut px = draw(ui, (w, h), k)?;
    for p in px.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        p[3] = 255;
    }
    let i = image::RgbaImage::from_raw(w, h, px).ok_or("no picture")?;
    i.save(to).map_err(|e| e.to_string())
}
