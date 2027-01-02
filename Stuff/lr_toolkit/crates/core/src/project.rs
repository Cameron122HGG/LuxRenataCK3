//! A project file says where the mod is and what it assumes: calendar, starts, tier names, data files.
use crate::{Calendar, Date, Map};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Start {
    pub name: String,
    pub date: String,
    #[serde(default)]
    pub live: bool,
}

fn backups() -> String {
    "mod_backups".into()
}

impl Start {
    pub fn date(&self) -> Date {
        Date::parse(&self.date).unwrap_or_default()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Renames {
    #[serde(default)]
    pub titles_script: Vec<String>,
    #[serde(default)]
    pub titles_data: Vec<String>,
    #[serde(default)]
    pub faiths_rites: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Project {
    pub name: String,
    pub mod_path: PathBuf,
    pub game_path: PathBuf,
    #[serde(default)]
    pub vanilla_snapshot: PathBuf,
    #[serde(default)]
    pub logs_path: PathBuf,
    #[serde(default)]
    pub workspace: PathBuf,
    pub calendar: Calendar,
    #[serde(default)]
    pub starts: Vec<Start>,
    #[serde(default)]
    pub tier_names: Map<String, String>,
    #[serde(default)]
    pub layout_prefix: String,
    #[serde(default)]
    pub registry: String,
    #[serde(default)]
    pub lore: String,
    /// Python file with a table MAP of American and British spellings.
    #[serde(default)]
    pub spelling: String,
    /// Lore texts of the game: their kinds, and the tools that write them.
    #[serde(default)]
    pub lore_texts: crate::loretext::Look,
    #[serde(default)]
    pub tiger_folder: String,
    #[serde(default)]
    pub manifest: String,
    /// Where backups of written files go, under the workspace.
    #[serde(default = "backups")]
    pub backups: String,
    /// What to do outside the toolkit after a write, by what was changed.
    #[serde(default)]
    pub after_write: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub filler_paths: Vec<String>,
    #[serde(default)]
    pub retired_title_marks: Vec<String>,
    #[serde(default)]
    pub renames: Renames,
    #[serde(default)]
    pub bookmark_maps: crate::cards::Look,
    #[serde(default)]
    pub bookmark_pictures: crate::tabs::Look,
    #[serde(default)]
    pub portraits: crate::faces::Look,
    #[serde(default)]
    pub set_wizard: crate::setdraft::Look,
    /// Text file for the names of baronies painted here.
    #[serde(default = "new_baronies")]
    pub new_baronies: String,
    /// Name of the project file.
    #[serde(skip)]
    pub stem: String,
    /// The toolkit's own folder (drafts, notes, tools).
    #[serde(skip)]
    pub home: PathBuf,
}

fn new_baronies() -> String {
    "localization/english/titles/LR_painted_baronies_l_english.yml".into()
}

impl Project {
    pub fn load(file: &Path) -> Result<Project, String> {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let mut p: Project = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
        p.home = file.parent().and_then(|x| x.parent()).unwrap_or(Path::new(".")).to_path_buf();
        p.stem = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        if p.workspace.is_relative() {
            p.workspace = p.home.join(&p.workspace);
        }
        if let Ok(m) = std::env::var("LR_MOD") {
            p.mod_path = m.into();
        }
        if !p.mod_path.join("common").is_dir() {
            return Err(format!("No mod at {} (mod_path in {})", p.mod_path.display(), file.display()));
        }
        Ok(p)
    }
    /// The toolkit folder: LR_TOOLKIT, else the first folder above the program or the current folder that holds projects/.
    pub fn find_home() -> Option<PathBuf> {
        if let Ok(h) = std::env::var("LR_TOOLKIT") {
            return Some(h.into());
        }
        let ok = |p: &Path| p.join("projects").is_dir() && p.join("drafts").is_dir();
        let bases = [std::env::current_exe().ok(), std::env::current_dir().ok()];
        for b in bases.into_iter().flatten() {
            for a in b.ancestors() {
                if ok(a) {
                    return Some(a.into());
                }
                if ok(&a.join("lr_toolkit")) {
                    return Some(a.join("lr_toolkit"));
                }
            }
        }
        None
    }
    pub fn open(name: Option<&str>) -> Result<Project, String> {
        let home = Self::find_home().ok_or("No toolkit folder found (the one with projects/ and drafts/). Set LR_TOOLKIT.")?;
        Project::load(&home.join("projects").join(format!("{}.json", name.unwrap_or("lux_renata"))))
    }
    pub fn data(&self, rel: &str) -> PathBuf {
        self.workspace.join(rel)
    }
    pub fn main_start(&self) -> Date {
        self.starts.iter().find(|s| s.live).or(self.starts.first()).map_or(Date(1066, 1, 1), |s| s.date())
    }
    pub fn is_retired(&self, title: &str) -> bool {
        self.retired_title_marks.iter().any(|m| title.contains(m.as_str()))
    }
    pub fn is_filler(&self, file: &str) -> bool {
        self.filler_paths.iter().any(|m| file.contains(m.as_str()))
    }
}

/// Writes through a temporary file, so a crash never leaves half a file.
pub fn save(path: &Path, text: &str) -> Result<(), String> {
    let e = |x: std::io::Error| format!("{}: {x}", path.display());
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(e)?;
    }
    let tmp = path.with_extension("tmp_write");
    std::fs::write(&tmp, text).map_err(e)?;
    std::fs::rename(&tmp, path).map_err(e)
}

/// A file name that cannot leave its folder.
pub fn safe_name(s: &str) -> String {
    let t: String = s.trim().chars().map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    let t = t.trim_matches('_').to_string();
    if t.is_empty() { "untitled".into() } else { t }
}
