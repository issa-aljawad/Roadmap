//! Saving: one JSON file per roadmap and a settings file, in %APPDATA%\Roadmap
//! (or ROADMAP_DATA_DIR).

use crate::model::Roadmap;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub last_open: Option<String>,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
    /// Where the window was: left, top, width and height in screen pixels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placement: Option<[i32; 4]>,
    /// What it looks like: one of `Theme`'s ids.
    pub theme: String,
    /// The overview in the space's corner.
    pub show_minimap: bool,
    /// The wires between cards.
    pub show_connections: bool,
    /// Steps that can start now are pointed out.
    pub show_next: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            last_open: None,
            width: 1280,
            height: 800,
            maximized: false,
            placement: None,
            theme: "studio".into(),
            show_minimap: true,
            show_connections: true,
            show_next: true,
        }
    }
}

pub struct Store {
    dir: PathBuf,
    pub settings: Settings,
    /// Newest change first.
    pub roadmaps: Vec<Roadmap>,
}

/// Writes through a temporary file, so a crash never leaves half a file.
fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

impl Store {
    pub fn open() -> Store {
        let dir = std::env::var_os("ROADMAP_DATA_DIR").map(PathBuf::from);
        Store::open_in(dir.unwrap_or_else(|| {
            std::env::var_os("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join("Roadmap")
        }))
    }

    pub fn open_in(dir: PathBuf) -> Store {
        let _ = fs::create_dir_all(dir.join("roadmaps"));
        let mut roadmaps: Vec<Roadmap> = vec![];
        if let Ok(entries) = fs::read_dir(dir.join("roadmaps")) {
            for e in entries.flatten() {
                if e.path().extension().is_some_and(|x| x == "json")
                    && let Some(r) = read_json::<Roadmap>(&e.path())
                {
                    roadmaps.push(r);
                }
            }
        }
        roadmaps.sort_by(|a, b| b.updated_at.total_cmp(&a.updated_at));
        let mut settings: Settings = read_json(&dir.join("settings.json")).unwrap_or_default();
        if let Ok(theme) = std::env::var("ROADMAP_THEME") {
            settings.theme = theme;
        }
        Store {
            settings,
            roadmaps,
            dir,
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, id: &str) -> PathBuf {
        let safe: String = id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        self.dir.join("roadmaps").join(format!("{safe}.json"))
    }

    pub fn get(&self, id: &str) -> Option<&Roadmap> {
        self.roadmaps.iter().find(|r| r.id == id)
    }

    /// Keeps `r` and writes it to disk.
    pub fn put(&mut self, r: &Roadmap) -> std::io::Result<()> {
        match self.roadmaps.iter_mut().find(|x| x.id == r.id) {
            Some(x) => *x = r.clone(),
            None => self.roadmaps.insert(0, r.clone()),
        }
        write_atomic(&self.path(&r.id), &serde_json::to_vec_pretty(r)?)
    }

    pub fn delete(&mut self, id: &str) {
        self.roadmaps.retain(|r| r.id != id);
        let _ = fs::remove_file(self.path(id));
    }

    pub fn save_settings(&self) {
        if let Ok(data) = serde_json::to_vec_pretty(&self.settings) {
            let _ = write_atomic(&self.dir.join("settings.json"), &data);
        }
    }
}
