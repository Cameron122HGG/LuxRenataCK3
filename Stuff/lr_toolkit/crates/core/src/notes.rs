//! Notes: one JSON file each, so two PCs or two people can add notes without a merge conflict.
use crate::project::{safe_name, save};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Note {
    #[serde(skip)]
    pub file: String,
    pub title: String,
    #[serde(default)]
    pub body: String,
    /// Title keys, character keys, dates or lore ids this note is about.
    #[serde(default)]
    pub about: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub done: bool,
    /// Seconds since 1970.
    #[serde(default)]
    pub made: u64,
}

fn dir(home: &Path) -> PathBuf {
    home.join("notes")
}

pub fn load(home: &Path) -> (Vec<Note>, Vec<String>) {
    let (mut v, mut bad) = (Vec::new(), Vec::new());
    for (rel, p) in crate::parse::files(&dir(home), "", "json") {
        match std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice::<Note>(&b).map_err(|e| e.to_string())) {
            Ok(mut n) => {
                n.file = rel;
                v.push(n)
            }
            Err(e) => bad.push(format!("{rel}: {e}")),
        }
    }
    v.sort_by_key(|n| (n.done, std::cmp::Reverse(n.made)));
    (v, bad)
}

pub fn store(home: &Path, n: &mut Note) -> Result<(), String> {
    if n.file.is_empty() {
        n.made = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let base: String = safe_name(&n.title).chars().take(50).collect();
        n.file = (0..).map(|i| if i == 0 { format!("{base}.json") } else { format!("{base}_{i}.json") }).find(|f| !dir(home).join(f).exists()).unwrap();
    }
    save(&dir(home).join(&n.file), &serde_json::to_string_pretty(n).map_err(|e| e.to_string())?)
}
