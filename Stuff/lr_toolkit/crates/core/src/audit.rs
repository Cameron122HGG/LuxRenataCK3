//! The standing checks of the mod in one run. Each stands for a fault that reached the game once and that neither the game nor
//! tiger names plainly. What was there before and is left on purpose stands in projects/<project>_audit_known.json.
use crate::{Issue, Map, Set, World, checks, history::State, land, map, parse::*, port, project, sets, world::is_title};
use rayon::prelude::*;
use serde::Serialize;
use std::{collections::BTreeMap, path::{Path, PathBuf}, time::Instant};

/// Key, what it looks for, what happens otherwise.
pub const CHECKS: &[(&str, &str, &str)] = &[
    ("history", "Titles, title history and characters (lrt check)", "dead holders, lost lieges, counties destroyed at the start"),
    ("sets", "Title sets and their land (lrt sets)", "restored kingdoms in pieces"),
    ("bookmarks", "Every bookmark ruler exists, lives and holds the title shown", "the start screen shows somebody else"),
    ("early_triggers", "Scripted triggers in files that load before them", "the game crashes on the way to the menu"),
    ("doctrines", "A doctrine or tenet twice in one faith or rite, or a doctrine with capitals", "crash at the start of history; the doctrine is not found"),
    ("regions", "Regions name sub-regions and counties that exist, and no titles", "the region is empty or too small"),
    ("map", "Provinces, their places on the map and the steps of roads", "the game can crash on a cut road"),
    ("roads", "Every road ends at a market and every step has a line", "the game drops the road without a word, or crashes at the start"),
    ("governments", "Every government stands in GOVERNMENT_TYPES in the defines", "the game makes none of its modifiers"),
    ("cultures", "Every culture has a government tradition and starting innovations", "its rulers fall into Anarchy, or start without innovations"),
    ("arms", "Arms defined twice, or borrowed from a file that loads later", "the wrong or random arms"),
    ("districts", "A building stands in one district only", "the district loaded last takes it from the others"),
    ("else_if", "A chain with trigger_else_if ends in trigger_else", "the game rejects the trigger"),
    ("text_files", "Text files have a byte order mark and the right first line", "the game reads none of the file"),
    ("text_keys", "No two text keys have the same hash", "one shows the text of the other"),
    ("decision_names", "No title links in the names of decisions", "the link takes the click from the button"),
    ("leftovers", "Merge marks, CK2 colour codes and attributions in comments", "broken files, stray signs in texts"),
    ("sealed", "Every file of the base game is decided on, and our copies are there", "a new file of a patch never loads"),
];

#[derive(Serialize, Clone, Debug)]
pub struct Row {
    pub check: &'static str,
    pub about: &'static str,
    pub otherwise: &'static str,
    pub seconds: f64,
    /// Errors and warnings that are not on the list of known ones.
    pub new: Vec<Issue>,
    pub known: usize,
    /// On the list, but found no longer.
    pub gone: usize,
    pub info: usize,
    /// Why it could not be run.
    pub skipped: Option<String>,
}

type Known = BTreeMap<String, Vec<String>>;

/// What marks a finding from one run to the next. No line numbers: those move.
pub fn id(i: &Issue) -> String {
    [i.kind, &i.key, &i.text, &i.date].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" | ")
}
pub fn known_file(p: &crate::Project) -> PathBuf {
    p.home.join("projects").join(format!("{}_audit_known.json", p.stem))
}
fn known(p: &crate::Project) -> Result<Known, String> {
    let f = known_file(p);
    match std::fs::read(&f) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", f.display())),
        Err(_) => Ok(Known::default()),
    }
}

struct File {
    rel: String,
    text: String,
}
impl File {
    fn name(&self) -> &str {
        self.rel.rsplit('/').next().unwrap_or("")
    }
}
fn load(root: &Path, sub: &str, ext: &str) -> Vec<File> {
    files(root, sub, ext).into_par_iter().map(|(rel, p)| File { rel, text: read(&p) }).collect()
}

/// Everything more than one check reads.
struct Stuff<'a> {
    w: &'a World,
    common: Vec<File>,
    events: Vec<File>,
    texts: Vec<File>,
    game_common: Vec<File>,
}

fn issue(level: &'static str, kind: &'static str, key: &str, text: impl Into<String>, place: String) -> Issue {
    Issue { level, kind, key: key.into(), text: text.into(), place, date: String::new() }
}

/// Runs the checks (all of them, or those named).
pub fn run(w: &World, only: &[String]) -> Result<Vec<Row>, String> {
    if let Some(x) = only.iter().find(|x| !CHECKS.iter().any(|c| c.0 == x.as_str())) {
        return Err(format!("no check '{x}'. There are: {}", CHECKS.iter().map(|c| c.0).collect::<Vec<_>>().join(", ")));
    }
    let p = w.project();
    let known = known(p)?;
    let ((common, events), (texts, game_common)) = rayon::join(
        || rayon::join(|| load(&p.mod_path, "common", "txt"), || load(&p.mod_path, "events", "txt")),
        || rayon::join(|| load(&p.mod_path, "localization", "yml"), || load(&p.game_path, "common", "txt")),
    );
    let s = Stuff { w, common, events, texts, game_common };
    Ok(CHECKS
        .par_iter()
        .filter(|c| only.is_empty() || only.iter().any(|x| x == c.0))
        .map(|&(check, about, otherwise)| {
            let t = Instant::now();
            let (found, skipped) = match one(check, &s) {
                Ok(v) => (v, None),
                Err(e) => (vec![], Some(e)),
            };
            let old: Set<&str> = known.get(check).into_iter().flatten().map(|x| x.as_str()).collect();
            let (info, hard): (Vec<_>, Vec<_>) = found.into_iter().partition(|i| i.level == "info");
            let ids: Set<String> = hard.iter().map(id).collect();
            let gone = if skipped.is_some() { 0 } else { old.iter().filter(|o| !ids.contains(**o)).count() };
            let total = hard.len();
            let mut new: Vec<_> = hard.into_iter().filter(|i| !old.contains(id(i).as_str())).collect();
            new.sort_by(|a, b| (a.level, a.kind, &a.key, &a.text).cmp(&(b.level, b.kind, &b.key, &b.text)));
            Row { check, about, otherwise, seconds: t.elapsed().as_secs_f64(), known: total - new.len(), new, gone, info: info.len(), skipped }
        })
        .collect())
}

/// Puts what was found on the list of known ones, and takes off what is gone. Checks that did not run keep theirs.
pub fn accept(w: &World, rows: &[Row], only: &[String]) -> Result<(), String> {
    let p = w.project();
    let mut k = known(p)?;
    let again = run(w, &rows.iter().filter(|r| r.skipped.is_none()).map(|r| r.check.to_string()).filter(|c| only.is_empty() || only.contains(c)).collect::<Vec<_>>())?;
    for r in &again {
        let old = k.remove(r.check).unwrap_or_default();
        let found = found_ids(w, r.check)?;
        let mut v: Vec<String> = old.into_iter().filter(|o| found.contains(o)).chain(r.new.iter().map(id)).collect();
        v.sort();
        v.dedup();
        if !v.is_empty() {
            k.insert(r.check.into(), v);
        }
    }
    project::save(&known_file(p), &(serde_json::to_string_pretty(&k).map_err(|e| e.to_string())? + "\n"))
}
