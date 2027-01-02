//! Writing into the mod. Changes wait in a list; `plan` applies them to the text in memory and reads the whole mod again with
//! the result, so every check runs before a file is touched; `apply` backs up, writes and keeps a record; `undo` puts it back.
//! Only the words that change are replaced: comments, order and line endings of a file stay as they are.
use crate::{
    Date, Map, Project, Set, World, checks,
    drafts::{self, BOM},
    parse::{self, Node, Overlay},
    project::save,
    world::{is_title, tier},
};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    /// One field of a title's history on a date: holder, liege, de_jure_liege or government. No value takes the field out.
    Title {
        title: String,
        date: String,
        field: String,
        value: Option<String>,
        #[serde(default)]
        note: String,
    },
    /// One field of an existing character. birth and death take a date. No value takes the field out.
    Person {
        person: String,
        field: String,
        value: Option<String>,
        #[serde(default)]
        note: String,
    },
    NewPerson { draft: drafts::Person },
    NewBookmark { draft: drafts::Bookmark },
}

pub const TITLE_FIELDS: [&str; 4] = ["holder", "liege", "de_jure_liege", "government"];
pub const PERSON_FIELDS: [&str; 11] = ["name", "birth", "death", "father", "mother", "dynasty", "dynasty_house", "culture", "rite", "female", "disallow_random_traits"];

impl Change {
    pub fn say(&self, w: &World) -> String {
        let v = |x: &Option<String>| x.clone().unwrap_or_else(|| "(taken out)".into());
        match self {
            Change::Title { title, date, field, value, .. } => format!("{} ({title}), {date}: {} = {}", w.name(title), field.replace('_', " "), v(value)),
            Change::Person { person, field, value, .. } => format!("{} ({person}): {field} = {}", w.person_name(person), v(value)),
            Change::NewPerson { draft } => format!("New character {}", draft.key()),
            Change::NewBookmark { draft } => format!("New bookmark {}", draft.key),
        }
    }
    /// Two changes to the same spot: the later one counts.
    fn spot(&self) -> String {
        match self {
            Change::Title { title, date, field, .. } => format!("t {title} {date} {field}"),
            Change::Person { person, field, .. } => format!("p {person} {field}"),
            Change::NewPerson { draft } => format!("n {}", draft.key()),
            Change::NewBookmark { draft } => format!("b {}", draft.key),
        }
    }
}

// ---------- the list

fn list_file(p: &Project) -> PathBuf {
    p.home.join("drafts/changes.json")
}

pub fn load_list(p: &Project) -> Result<Vec<Change>, String> {
    let f = list_file(p);
    if !f.exists() {
        return Ok(vec![]);
    }
    serde_json::from_slice(&std::fs::read(&f).map_err(|e| format!("{}: {e}", f.display()))?).map_err(|e| format!("{}: {e}", f.display()))
}

pub fn save_list(p: &Project, v: &[Change]) -> Result<(), String> {
    save(&list_file(p), &serde_json::to_string_pretty(v).map_err(|e| e.to_string())?)
}

/// Adds to the list; a change to the same spot takes the place of the earlier one.
pub fn add(list: &mut Vec<Change>, c: Change) {
    let s = c.spot();
    list.retain(|x| x.spot() != s);
    list.push(c);
}

// ---------- editing text

fn eol(t: &str) -> &'static str {
    if t.contains("\r\n") { "\r\n" } else { "\n" }
}

/// Start of the line `i` stands on, and the end of it without its line break.
fn line_of(t: &str, i: usize) -> (usize, usize) {
    let a = t[..i].rfind('\n').map_or(0, |x| x + 1);
    let a = if a == 0 && t.starts_with(BOM) { 3.min(i) } else { a };
    let z = t[i..].find('\n').map_or(t.len(), |x| i + x);
    (a, if t[a..z].ends_with('\r') { z - 1 } else { z })
}

fn indent(t: &str, i: usize) -> &str {
    let (a, _) = line_of(t, i);
    let n = t[a..i].bytes().take_while(|c| matches!(c, b' ' | b'\t')).count();
    &t[a..a + n]
}

/// Puts a comment at the end of the line, after one that is there already. Never inside a line: it would swallow a brace.
fn comment(t: &mut String, i: usize, c: &str) {
    if c.is_empty() {
        return;
    }
    let (a, z) = line_of(t, i);
    let has = parse::code_end(&t[a..z]) < z - a;
    let end = a + t[a..z].trim_end().len();
    t.replace_range(end..z, &if has { format!(" | {c}") } else { format!(" # {c}") });
}

/// Takes `at` out. If nothing but blanks is left of its line, the line goes too.
fn cut(t: &mut String, at: (usize, usize)) {
    let (a, _) = line_of(t, at.0);
    let (_, z) = line_of(t, at.1);
    if t[a..at.0].trim().is_empty() && t[at.1..z].trim().is_empty() {
        let after = t[z..].find('\n').map_or(t.len(), |x| z + x + 1);
        t.replace_range(a..after, "");
    } else {
        // on a shared line, take the blank before it as well
        let n = t[..at.0].len() - t[..at.0].trim_end_matches([' ', '\t']).len();
        t.replace_range(at.0 - n.min(1)..at.1, "");
    }
}

/// Writes `line` as a new line before the line of `i`.
fn line_before(t: &mut String, i: usize, line: &str) {
    let e = eol(t);
    let (a, _) = line_of(t, i);
    t.insert_str(a, &format!("{line}{e}"));
}

/// Writes `inner` before the closing brace at the end of `block`, one step deeper than the block.
fn line_at_end(t: &mut String, block: (usize, usize), inner: &str) {
    let e = eol(t);
    let close = block.1 - 1;
    let (a, _) = line_of(t, close);
    if t[a..close].trim().is_empty() {
        t.insert_str(a, &format!("{inner}{e}"));
    } else {
        // the brace shares its line with something: give it a line of its own
        let ind = indent(t, block.0).to_string();
        let keep = t[..close].trim_end_matches([' ', '\t']).len();
        t.replace_range(keep..close, &format!("{e}{inner}{e}{ind}"));
    }
}

fn stamp(note: &str, was: Option<&str>) -> String {
    let d = chrono::Local::now().format("%Y-%m-%d");
    match (note.trim(), was) {
        ("", None) => String::new(),
        ("", Some(w)) => format!("LR {d}: was {w}"),
        (n, None) => format!("LR {d}: {n}"),
        (n, Some(w)) => format!("LR {d}: {n} (was {w})"),
    }
}

fn is_field(n: &Node, field: &str) -> bool {
    n.key == Some(field) || (field == "holder" && n.key == Some("holder_ignore_head_of_faith_requirement"))
}

/// One field of one title on one date. `t` must hold the title's history block.
fn edit_title(t: &mut String, title: &str, date: Date, field: &str, value: Option<&str>, note: &str) -> Result<(), String> {
    enum Do {
        Replace((usize, usize), String),
        CutField((usize, usize), Option<(usize, usize)>),
        Into((usize, usize)),
        Before(usize),
        End((usize, usize)),
    }
    let act = {
        let (nodes, errs) = parse::parse(t);
        if let Some(e) = errs.first() {
            return Err(format!("line {}: {}. Put that right by hand first.", e.0, e.1));
        }
        let blocks: Vec<&Node> = nodes.iter().filter(|n| n.key == Some(title) && n.block().is_some()).collect();
        let day = |n: &Node| n.key.and_then(Date::key).filter(|_| n.block().is_some());
        let same: Vec<&Node> = blocks.iter().flat_map(|b| b.block().unwrap()).filter(|n| day(n) == Some(date)).collect();
        // of several entries on one day the last that names the field counts, as in the game
        let hit = same.iter().rev().find_map(|e| e.block().unwrap().iter().rev().find(|f| is_field(f, field) && f.str().is_some()).map(|f| (*e, f)));
        match (hit, value) {
            (Some((_, f)), Some(v)) if f.str() == Some(v) => return Ok(()),
            (Some((_, f)), Some(_)) => Do::Replace(f.val_at, f.str().unwrap().to_string()),
            (Some((e, f)), None) => {
                let rest = e.block().unwrap().len() > 1 || t[e.val_at.0..e.val_at.1].lines().any(|l| parse::code_end(l) < l.len());
                Do::CutField(f.at, (!rest).then_some(e.at))
            }
            (None, None) => return Err(format!("{title} has no {field} on {date}")),
            (None, Some(_)) => match same.last() {
                Some(e) => Do::Into(e.val_at),
                None => {
                    // the block whose history comes closest before this day, and there the first later entry
                    let b = blocks.iter().max_by_key(|b| b.block().unwrap().iter().filter_map(day).filter(|d| *d < date).max()).ok_or_else(|| format!("no history of {title} in this file"))?;
                    let es: Vec<(Date, &Node)> = b.block().unwrap().iter().filter_map(|n| Some((day(n)?, n))).collect();
                    let ordered = es.windows(2).all(|x| x[0].0 <= x[1].0);
                    match es.iter().find(|e| e.0 > date).filter(|e| ordered && t[line_of(t, e.1.at.0).0..e.1.at.0].trim().is_empty()) {
                        Some(e) => Do::Before(e.1.at.0),
                        None => Do::End(b.val_at),
                    }
                }
            },
        }
    };
    let v = value.unwrap_or("");
    let entry = |ind: &str, e: &str| {
        let c = stamp(note, None);
        format!("{ind}{date} = {{{e}{ind}\t{field} = {v}{}{e}{ind}}}", if c.is_empty() { c } else { format!(" # {c}") })
    };
    match act {
        Do::Replace(at, was) => {
            t.replace_range(at.0..at.1, v);
            comment(t, at.0, &stamp(note, Some(&was)));
        }
        Do::CutField(f, whole) => match whole {
            // an entry on a line of its own stays readable as a comment: what stood there, and when it went
            Some(e) if !t[e.0..e.1].contains('\n') && t[line_of(t, e.0).0..e.0].trim().is_empty() => {
                let n = if note.trim().is_empty() { String::new() } else { format!("{}; ", note.trim()) };
                t.insert_str(e.0, &format!("# LR {}: {n}taken out: ", chrono::Local::now().format("%Y-%m-%d")));
            }
            _ => cut(t, whole.unwrap_or(f)),
        },
        Do::Into(b) => {
            let multi = t[b.0..b.1].contains('\n');
            if multi {
                let ind = format!("{}\t", indent(t, b.0));
                let c = stamp(note, None);
                line_at_end(t, b, &format!("{ind}{field} = {v}{}", if c.is_empty() { c } else { format!(" # {c}") }));
            } else {
                t.insert_str(b.0 + 1, &format!(" {field} = {v}"));
                comment(t, b.0, &stamp(note, None));
            }
        }
        Do::Before(i) => {
            // comments standing right above the later entry belong to it, so the new one goes above them
            let mut at = line_of(t, i).0;
            while at > 0 {
                let (a, z) = line_of(t, at - 1);
                if a < at && t[a..z].trim_start().starts_with('#') { at = a } else { break }
            }
            let (ind, e) = (indent(t, i).to_string(), eol(t));
            line_before(t, at, &entry(&ind, e));
        }
        Do::End(b) => {
            let (ind, e) = (format!("{}\t", indent(t, b.0)), eol(t));
            line_at_end(t, b, &entry(&ind, e));
        }
    }
    Ok(())
}

fn edit_person(t: &mut String, key: &str, field: &str, value: Option<&str>, note: &str) -> Result<(), String> {
    let (nodes, errs) = parse::parse(t);
    if let Some(e) = errs.first() {
        return Err(format!("line {}: {}. Put that right by hand first.", e.0, e.1));
    }
    let p = nodes.iter().rev().find(|n| n.key == Some(key) && n.block().is_some()).ok_or_else(|| format!("no character {key} in this file"))?;
    let b = p.block().unwrap();
    if field == "birth" || field == "death" {
        let e = b.iter().find(|n| n.key.is_some_and(|k| Date::key(k).is_some()) && n.block().is_some_and(|x| x.iter().any(|f| f.key == Some(field))));
        let (at, was, end) = (e.map(|e| e.at), e.and_then(|e| e.key).unwrap_or("").to_string(), p.val_at);
        let alone = e.is_some_and(|e| e.block().unwrap().len() == 1);
        // birth = 5900.1.1 inside another date's block is rare, and moving the block would move the rest with it
        let odd = e.is_some_and(|e| !alone || e.block().unwrap()[0].str().is_some_and(|v| Date::key(v).is_some()));
        drop(nodes);
        if odd {
            return Err(format!("the {field} of {key} shares its date with something else; change it by hand"));
        }
        match (at, value) {
            (Some(_), Some(v)) if was == v => {}
            (Some(at), Some(v)) => {
                t.replace_range(at.0..at.0 + was.len(), v);
                comment(t, at.0, &stamp(note, Some(&was)));
            }
            (Some(at), None) if field == "death" => cut(t, at),
            (None, Some(v)) => {
                let (ind, e) = (format!("{}\t", indent(t, end.0)), eol(t));
                line_at_end(t, end, &format!("{ind}{v} = {{{e}{ind}\t{field} = yes{e}{ind}}}"));
            }
            _ => return Err(format!("the {field} of {key} cannot be taken out")),
        }
        return Ok(());
    }
    let quoted = field == "name";
    let names: &[&str] = if field == "rite" { &["rite", "religion", "faith"] } else { std::slice::from_ref(&field) };
    // of several lines the last counts, as when the mod is read
    let f = b.iter().rev().find(|n| n.key.is_some_and(|k| names.contains(&k)) && n.str().is_some());
    let first = b.first().map(|n| n.at.0);
    let (at, was) = (f.map(|f| (f.at, f.val_at)), f.and_then(|f| f.str()).unwrap_or("").to_string());
    let end = p.val_at;
    drop(nodes);
    let put = value.map(|v| if quoted { format!("\"{v}\"") } else { v.to_string() });
    match (at, put) {
        (Some(_), Some(_)) if value == Some(was.as_str()) => {}
        (Some((_, val)), Some(v)) => {
            t.replace_range(val.0..val.1, &v);
            comment(t, val.0, &stamp(note, Some(&was)));
        }
        (Some((all, _)), None) => cut(t, all),
        (None, Some(v)) => {
            let c = stamp(note, None);
            let c = if c.is_empty() { c } else { format!(" # {c}") };
            match first.filter(|i| t[line_of(t, *i).0..*i].trim().is_empty()) {
                Some(i) => {
                    let ind = indent(t, i).to_string();
                    line_before(t, i, &format!("{ind}{field} = {v}{c}"));
                }
                None => {
                    let ind = format!("{}\t", indent(t, end.0));
                    line_at_end(t, end, &format!("{ind}{field} = {v}{c}"));
                }
            }
        }
        (None, None) => return Err(format!("{key} has no {field}")),
    }
    Ok(())
}

/// Adds a block at the end of a file, or begins the file.
fn append(t: &mut String, block: &str) {
    if t.is_empty() {
        t.push_str(BOM);
    }
    let e = eol(t);
    let n = t.trim_end().len();
    t.truncate(n.max(if t.starts_with(BOM) { 3 } else { 0 }));
    if t.len() > 3 {
        t.push_str(e);
        t.push_str(e);
    }
    t.push_str(&block.trim_end().replace("\r\n", "\n").replace('\n', e));
    t.push_str(e);
}

// ---------- the plan

#[derive(Serialize, Clone, Debug)]
pub struct FileEdit {
    pub path: String,
    pub new: bool,
    /// The file as it was when the plan was made; None for a new one.
    #[serde(skip)]
    pub before: Option<String>,
    #[serde(skip)]
    pub after: String,
    /// Changed lines with a little around them: ' ', '-' or '+', line number, text.
    pub diff: Vec<(char, usize, String)>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Plan {
    pub changes: Vec<Change>,
    pub files: Vec<FileEdit>,
    /// Nothing is written while one of these stands.
    pub stops: Vec<String>,
    pub warnings: Vec<String>,
    /// Faults the checks find afterwards and not before, and the other way round.
    pub new_faults: Vec<checks::Issue>,
    pub gone_faults: Vec<checks::Issue>,
    pub after: Vec<String>,
    pub branch: String,
}

impl Plan {
    pub fn ready(&self) -> bool {
        self.stops.is_empty() && !self.files.is_empty()
    }
}

pub fn branch(p: &Project) -> String {
    let o = parse::quiet("git").arg("-C").arg(&p.mod_path).args(["branch", "--show-current"]).output();
    o.ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

/// Which file a new character goes into: the father's, else the one where most of the dynasty stands, else most of the culture.
fn person_file(w: &World, d: &drafts::Person) -> String {
    if let Some(f) = w.person(&d.father) {
        return w.files[f.file as usize].clone();
    }
    let most = |ok: &dyn Fn(&crate::world::Person) -> bool| {
        let mut n: Map<u32, usize> = Map::default();
        for p in w.people.iter().filter(|p| ok(p)) {
            if !w.project().is_filler(&w.files[p.file as usize]) {
                *n.entry(p.file).or_default() += 1;
            }
        }
        n.into_iter().max_by_key(|x| (x.1, std::cmp::Reverse(x.0))).map(|x| w.files[x.0 as usize].clone())
    };
    most(&|p| (!d.dynasty.is_empty() && p.dynasty == d.dynasty) || (!d.house.is_empty() && p.house == d.house))
        .or_else(|| most(&|p| p.culture == d.culture))
        .unwrap_or_else(|| "history/characters/LR_toolkit_characters.txt".into())
}

/// Where a title without history gets its block: where most titles defined beside it have theirs.
fn title_file(w: &World, title: &str) -> String {
    let mut n: Map<u32, usize> = Map::default();
    if let Some(t) = w.title(title) {
        for (i, x) in w.titles.iter().enumerate().filter(|x| x.1.file == t.file && tier(&x.1.key) == tier(title)) {
            if let Some(e) = w.hist[i].first().filter(|_| !x.key.is_empty()) {
                *n.entry(e.file).or_default() += 1;
            }
        }
    }
    n.into_iter().max_by_key(|x| (x.1, std::cmp::Reverse(x.0))).map_or_else(|| "history/titles/LR_toolkit_titles.txt".into(), |x| w.files[x.0 as usize].clone())
}

/// A word as script takes it: nothing that could end the line, open a block or start a comment.
fn plain(v: &str) -> bool {
    !v.is_empty() && v.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '\''))
}

fn validate(w: &World, c: &Change, new_people: &Set<String>) -> Result<(), String> {
    let who = |k: &str| w.person(k).is_some() || new_people.contains(k);
    match c {
        Change::Title { title, date, field, value, .. } => {
            let i = *w.title_ix.get(title).ok_or_else(|| format!("No title {title}."))?;
            Date::key(date).filter(|d| d.to_string() == *date).ok_or_else(|| format!("{title}: '{date}' is not a date written as year.month.day."))?;
            if !TITLE_FIELDS.contains(&field.as_str()) {
                return Err(format!("{title}: the toolkit does not write '{field}'."));
            }
            let Some(v) = value.as_deref() else { return Ok(()) };
            if !plain(v) {
                return Err(format!("{title}: '{v}' cannot stand in script."));
            }
            match field.as_str() {
                "holder" if v == "0" => {
                    if title.starts_with("c_") && !w.titles[i as usize].children.is_empty() {
                        return Err(format!("{title} is a county with land: holder = 0 destroys it. Give it to somebody."));
                    }
                }
                "holder" if !who(v) => return Err(format!("{title}: no character {v}.")),
                "liege" | "de_jure_liege" if v != "0" => {
                    if !is_title(v) || w.title(v).is_none() {
                        return Err(format!("{title}: no title {v}."));
                    }
                    if tier(v) <= tier(title) {
                        return Err(format!("{title}: {v} is not of a higher rank."));
                    }
                }
                _ => {}
            }
            Ok(())
        }
        Change::Person { person, field, value, .. } => {
            if !who(person) {
                return Err(format!("No character {person}."));
            }
            if !PERSON_FIELDS.contains(&field.as_str()) {
                return Err(format!("{person}: the toolkit does not write '{field}'."));
            }
            let Some(v) = value.as_deref() else { return Ok(()) };
            match field.as_str() {
                "birth" | "death" if Date::key(v).is_none_or(|d| d.to_string() != v) => Err(format!("{person}: '{v}' is not a date written as year.month.day.")),
                "father" | "mother" if !who(v) => Err(format!("{person}: no character {v}.")),
                "name" if v.trim().is_empty() || v.contains(['"', '\n', '#']) => Err(format!("{person}: this name cannot stand in script.")),
                "name" => Ok(()),
                _ if !plain(v) => Err(format!("{person}: '{v}' cannot stand in script.")),
                _ => Ok(()),
            }
        }
        Change::NewPerson { draft } => {
            // everything that goes into the script unquoted has to be a plain word
            let words = [&draft.dynasty, &draft.house, &draft.culture, &draft.faith, &draft.father, &draft.mother, &draft.spouse, &draft.birth, &draft.death, &draft.married];
            if let Some(x) = words.into_iter().chain(&draft.traits).find(|x| !x.is_empty() && !plain(x)) {
                return Err(format!("{}: '{x}' cannot stand in script.", draft.key()));
            }
            if draft.name.contains(['"', '\n', '#']) {
                return Err(format!("{}: this name cannot stand in script.", draft.key()));
            }
            // a father or spouse who is new as well is known only here
            let known = |s: &str| new_people.iter().any(|k| s.contains(k.as_str()) && s.contains("does not exist"));
            draft.check(w).into_iter().find(|x| x.0 && !known(&x.1)).map_or(Ok(()), |x| Err(format!("{}: {}", draft.key(), x.1)))
        }
        Change::NewBookmark { draft } => {
            let words = draft.rulers.iter().flat_map(|r| [&r.title, &r.person, &r.government]).chain([&draft.group, &draft.date]);
            if let Some(x) = words.into_iter().find(|x| !x.is_empty() && !plain(x)) {
                return Err(format!("{}: '{x}' cannot stand in script.", draft.key));
            }
            draft.check(w).into_iter().find(|x| x.0).map_or(Ok(()), |x| Err(format!("{}: {}", draft.key, x.1)))
        }
    }
}

struct Texts<'a> {
    root: &'a Path,
    /// path -> (before, after)
    m: std::collections::BTreeMap<String, (Option<String>, String)>,
}

impl Texts<'_> {
    fn get(&mut self, rel: &str) -> Result<&mut String, String> {
        if !self.m.contains_key(rel) {
            let f = self.root.join(rel);
            let old = match std::fs::read(&f) {
                Ok(b) => Some(String::from_utf8(b).map_err(|_| format!("{rel} is not UTF-8; change it by hand"))?),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(format!("{rel}: {e}")),
            };
            self.m.insert(rel.into(), (old.clone(), old.unwrap_or_default()));
        }
        Ok(&mut self.m.get_mut(rel).unwrap().1)
    }
}

/// Works everything out. `w` has to be the mod as it stands now.
pub fn plan(w: &World, list: &[Change]) -> Plan {
    let p = w.project();
    let mut out = Plan { changes: list.to_vec(), branch: branch(p), ..Default::default() };
    let new_people: Set<String> = list.iter().filter_map(|c| if let Change::NewPerson { draft } = c { Some(draft.key()) } else { None }).collect();
    let mut t = Texts { root: &p.mod_path, m: Default::default() };
    let mut new_in: Map<String, String> = Map::default();
    // new characters first, so that a change to one of them finds it
    let mut order: Vec<&Change> = list.iter().collect();
    order.sort_by_key(|c| !matches!(c, Change::NewPerson { .. }));
    for c in &order {
        if let Err(e) = validate(w, c, &new_people) {
            out.stops.push(e);
            continue;
        }
        let r = match c {
            Change::Title { title, date, field, value, note } => {
                let d = Date::key(date).unwrap();
                title_edit(w, &mut t, title, d, field, value.as_deref(), note, &mut out.warnings)
            }
            Change::Person { person, field, value, note } => {
                let f = w.person(person).map(|x| w.files[x.file as usize].clone()).or_else(|| new_in.get(person).cloned()).unwrap_or_default();
                t.get(&f).and_then(|t| edit_person(t, person, field, value.as_deref(), note))
            }
            Change::NewPerson { draft } => {
                let f = person_file(w, draft);
                new_in.insert(draft.key(), f.clone());
                let mut r = t.get(&f).map(|t| append(t, &draft.script()));
                for h in draft.holds.iter().filter(|h| !h.trim().is_empty()) {
                    let mut it = h.split_whitespace();
                    let (ti, d) = (it.next().unwrap_or(""), it.next().and_then(Date::key).unwrap_or_default());
                    r = r.and_then(|_| title_edit(w, &mut t, ti, d, "holder", Some(&draft.key()), "", &mut out.warnings));
                }
                r
            }
            Change::NewBookmark { draft } => {
                let a = format!("common/bookmarks/bookmarks/{}.txt", draft.key);
                let b = format!("localization/english/bookmark/{}_l_english.yml", draft.key);
                if [&a, &b].iter().any(|f| p.mod_path.join(f).exists()) {
                    Err(format!("{}: its files are there already", draft.key))
                } else {
                    out.warnings.push(format!("{}: once it is written, draw its map and make its portraits on the page 'Bookmark maps' (lrt maps, lrt portraits). The pictures for its tab and button are not made here.", draft.key));
                    let crlf = |s: String| s.replace('\n', "\r\n");
                    t.get(&a).map(|t| *t = BOM.to_string() + &crlf(draft.script(w))).and_then(|_| t.get(&b).map(|t| *t = BOM.to_string() + &crlf(draft.loc(w))))
                }
            }
        };
        if let Err(e) = r {
            out.stops.push(format!("{}: {e}", c.say(w)));
        }
    }
    t.m.retain(|_, x| x.0.as_ref() != Some(&x.1));
    for (k, (old, new)) in &t.m {
        if k.starts_with("common/") || k.starts_with("history/") {
            let (a, b) = (parse::parse(old.as_deref().unwrap_or("")), parse::parse(new));
            if !b.1.is_empty() || b.0.len() < a.0.len() {
                out.stops.push(format!("{k}: the result would not be sound script. Nothing is written; please report this."));
            }
        }
        if old.as_ref().is_some_and(|o| o.lines().take(6).any(|l| l.starts_with(['#', '\u{feff}']) && l.contains("GENERATED"))) {
            out.warnings.push(format!("{k} is written by a tool. Running that tool again loses the change."));
        }
    }
    let gov: Set<&str> = w.hist.iter().flatten().filter_map(|e| e.government.as_deref()).collect();
    for c in list {
        if let Change::Title { title, field, value: Some(v), .. } = c {
            if field == "government" && !gov.contains(v.as_str()) {
                out.warnings.push(format!("{title}: no title in history has the government {v}. Check the spelling."));
            }
        }
    }
    if out.stops.is_empty() && !t.m.is_empty() {
        let over: Overlay = t.m.iter().map(|(k, v)| (k.clone(), v.1.clone())).collect();
        let n = World::load_with(p.clone(), &over);
        out.stops.extend(list.iter().filter(|c| !holds(&n, c)).map(|c| format!("{}: read back, the change does not show. Nothing is written; please report this.", c.say(w))));
        // places move with the lines, so they are left out of the comparison
        let key = |i: &checks::Issue| (i.kind, i.key.clone(), i.text.clone(), i.date.clone());
        let (a, b) = (checks::run(w), checks::run(&n));
        let (ka, kb): (Set<_>, Set<_>) = (a.iter().map(key).collect(), b.iter().map(key).collect());
        out.new_faults = b.into_iter().filter(|i| !ka.contains(&key(i))).collect();
        out.gone_faults = a.into_iter().filter(|i| !kb.contains(&key(i))).collect();
    }
    let kinds: Set<&str> = list.iter().map(|c| match c {
        Change::Title { field, .. } => field.as_str(),
        Change::Person { .. } | Change::NewPerson { .. } => "character",
        Change::NewBookmark { .. } => "bookmark",
    }).collect();
    out.after = p.after_write.iter().filter(|x| kinds.contains(x.0.as_str())).map(|x| x.1.clone()).collect();
    out.warnings.sort();
    out.warnings.dedup();
    out.files = t.m.into_iter().map(|(path, (before, after))| FileEdit { diff: diff(before.as_deref().unwrap_or(""), &after), new: before.is_none(), path, before, after }).collect();
    out
}

#[allow(clippy::too_many_arguments)]
fn title_edit(w: &World, t: &mut Texts, title: &str, d: Date, field: &str, value: Option<&str>, note: &str, warn: &mut Vec<String>) -> Result<(), String> {
    let i = w.title_ix[title] as usize;
    let pick = |e: &crate::world::Entry| match field {
        "holder" => e.holder.clone(),
        "liege" => e.liege.clone(),
        "de_jure_liege" => e.de_jure.clone(),
        _ => e.government.clone(),
    };
    if let Some(e) = w.hist[i].iter().find(|e| e.date > d && pick(e).is_some()) {
        warn.push(format!("{title}: on {} history sets the {} again, to {}.", e.date, field.replace('_', " "), pick(e).unwrap()));
    }
    // a title may have blocks in several files: the one with this very entry, else the one that comes closest before the day
    let hist = &w.hist[i];
    let same = hist.iter().rev().filter(|e| e.date == d);
    let file = same.clone().find(|e| pick(e).is_some()).or(same.clone().next()).or(hist.iter().rev().find(|e| e.date < d)).or(hist.first()).map(|e| e.file);
    let file = file.or_else(|| w.hist_blocks.get(title).map(|b| b[0].0)).map(|f| w.files[f as usize].clone());
    match file {
        Some(f) => t.get(&f).and_then(|t| edit_title(t, title, d, field, value, note)),
        None => {
            let f = title_file(w, title);
            let t = t.get(&f)?;
            if !parse::parse(t).0.iter().any(|n| n.key == Some(title)) {
                append(t, &format!("{title} = {{\n}}"));
            }
            edit_title(t, title, d, field, value, note)
        }
    }
}

/// Whether the mod, read again, says what the change asked for.
fn holds(n: &World, c: &Change) -> bool {
    match c {
        Change::Title { title, date, field, value, .. } => {
            let d = Date::key(date).unwrap_or_default();
            let last = n.title_ix.get(title).into_iter().flat_map(|i| &n.hist[*i as usize]).filter(|e| e.date == d).filter_map(|e| match field.as_str() {
                "holder" => e.holder.clone(),
                "liege" => e.liege.clone(),
                "de_jure_liege" => e.de_jure.clone(),
                _ => e.government.clone(),
            }).next_back();
            // taking one of two doubled lines out leaves the other, which is no failure
            value.is_none() || last == *value
        }
        Change::Person { person, field, value, .. } => n.person(person).is_some_and(|p| match (field.as_str(), value) {
            ("name", Some(v)) => p.name == *v,
            ("birth", Some(v)) => p.birth == Date::key(v),
            ("death", v) => p.death == v.as_deref().and_then(Date::key),
            ("father", v) => p.father == v.as_deref().unwrap_or(""),
            ("mother", v) => p.mother == v.as_deref().unwrap_or(""),
            ("dynasty", v) => p.dynasty == v.as_deref().unwrap_or(""),
            ("dynasty_house", v) => p.house == v.as_deref().unwrap_or(""),
            ("culture", Some(v)) => p.culture == *v,
            ("rite", Some(v)) => p.faith == *v,
            _ => true,
        }),
        Change::NewPerson { draft } => n.person(&draft.key()).is_some(),
        Change::NewBookmark { draft } => n.bookmarks.iter().any(|b| b.key == draft.key),
    }
}

/// What changed, line by line, with three lines round each place. Taken out lines carry their old number.
pub fn diff(a: &str, b: &str) -> Vec<(char, usize, String)> {
    let (x, y): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    let mut out = Vec::new();
    for g in similar::group_diff_ops(similar::capture_diff_slices(similar::Algorithm::Myers, &x, &y), 3) {
        for o in g {
            let (i, j) = (o.old_range(), o.new_range());
            if o.tag() == similar::DiffTag::Equal {
                out.extend(j.map(|k| (' ', k + 1, y[k].to_string())));
            } else {
                out.extend(i.map(|k| ('-', k + 1, x[k].to_string())));
                out.extend(j.map(|k| ('+', k + 1, y[k].to_string())));
            }
        }
    }
    out
}

// ---------- writing and undoing

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Written {
    pub path: String,
    /// None: the file is new.
    pub before: Option<String>,
    pub after: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Record {
    #[serde(skip)]
    pub folder: PathBuf,
    pub made: String,
    pub mod_path: PathBuf,
    pub branch: String,
    pub undone: bool,
    pub files: Vec<Written>,
    pub changes: Vec<Change>,
    /// In words, for writes that did not come from the list of changes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub what: String,
}

const RECORD: &str = "toolkit_write.json";

fn sha(b: &[u8]) -> String {
    format!("{:x}", Sha1::digest(b))
}

fn now(p: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(p) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}

/// The game reads its files while it runs; changing them under it can crash it. A test on a copy outside the game's mod folder
/// may go on beside it (LR_TEST_COPY).
fn game_runs(p: &Project) -> bool {
    let copy = std::env::var_os("LR_TEST_COPY").is_some() && !p.mod_path.to_string_lossy().replace('\\', "/").to_lowercase().contains("crusader kings iii/mod");
    cfg!(windows) && !copy && parse::quiet("tasklist").args(["/FI", "IMAGENAME eq ck3.exe", "/NH"]).output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains("ck3.exe"))
}

fn keep_record(r: &Record) -> Result<(), String> {
    save(&r.folder.join(RECORD), &serde_json::to_string_pretty(r).map_err(|e| e.to_string())?)
}

/// Start of the path of a file that lies in the workspace instead of the mod.
pub const WORKSPACE: &str = "@workspace/";

fn place(p: &Project, f: &str) -> PathBuf {
    f.strip_prefix(WORKSPACE).map_or_else(|| p.mod_path.join(f), |x| p.workspace.join(x))
}
/// Where a backup folder keeps it.
fn kept(f: &str) -> String {
    f.strip_prefix(WORKSPACE).map_or_else(|| format!("mod/{f}"), |x| format!("workspace/{x}"))
}

/// A file as it is and as it should become, text or picture.
#[derive(Clone, Debug)]
pub struct Bytes {
    pub path: String,
    pub before: Option<Vec<u8>>,
    pub after: Vec<u8>,
}
impl Bytes {
    /// Takes the file as it stands now for what it was before.
    pub fn new(p: &Project, path: String, after: Vec<u8>) -> Result<Bytes, String> {
        Ok(Bytes { before: now(&place(p, &path))?, path, after })
    }
}

pub fn apply(p: &Project, plan: &Plan) -> Result<Record, String> {
    if !plan.ready() {
        return Err(plan.stops.first().cloned().unwrap_or("There is nothing to write.".into()));
    }
    if branch(p) != plan.branch {
        return Err("The mod is on another branch than in the preview. Look at the preview again.".into());
    }
    let files = plan.files.iter().map(|f| Bytes { path: f.path.clone(), before: f.before.as_ref().map(|b| b.as_bytes().to_vec()), after: f.after.as_bytes().to_vec() }).collect();
    store(p, files, plan.changes.clone(), "")
}

/// Writes files that were worked out elsewhere (maps, portraits), with the same backup, record and undo.
pub fn put(p: &Project, files: Vec<Bytes>, what: &str) -> Result<Record, String> {
    if files.is_empty() {
        return Err("The mod has all of this already; there is nothing to write.".into());
    }
    store(p, files, Vec::new(), what)
}

fn store(p: &Project, files: Vec<Bytes>, changes: Vec<Change>, what: &str) -> Result<Record, String> {
    if files.iter().any(|f| !f.path.starts_with(WORKSPACE)) && game_runs(p) {
        return Err("Crusader Kings III is running. Close it first.".into());
    }
    for f in &files {
        if now(&place(p, &f.path))? != f.before {
            return Err(format!("{} has changed since the preview. Look at the preview again.", f.path));
        }
    }
    let t = chrono::Local::now();
    let root = p.data(&p.backups);
    let base = format!("_backup_toolkit_{}", t.format("%m%d_%H%M%S"));
    let folder = (0..).map(|i| root.join(if i == 0 { base.clone() } else { format!("{base}_{i}") })).find(|f| !f.exists()).unwrap();
    let e = |x: std::io::Error| format!("{}: {x}", folder.display());
    for f in &files {
        if let Some(b) = &f.before {
            let to = folder.join(kept(&f.path));
            std::fs::create_dir_all(to.parent().unwrap()).map_err(e)?;
            std::fs::write(&to, b).map_err(e)?;
            if std::fs::read(&to).map_err(e)? != *b {
                return Err(format!("The backup of {} could not be read back. Nothing was written.", f.path));
            }
        }
    }
    let r = Record {
        folder: folder.clone(),
        made: t.format("%Y-%m-%d %H:%M:%S").to_string(),
        mod_path: p.mod_path.clone(),
        branch: branch(p),
        undone: false,
        files: files.iter().map(|f| Written { path: f.path.clone(), before: f.before.as_ref().map(|b| sha(b)), after: sha(&f.after) }).collect(),
        changes,
        what: what.into(),
    };
    let new: Vec<&str> = files.iter().filter(|f| f.before.is_none()).map(|f| f.path.as_str()).collect();
    if !new.is_empty() {
        save(&folder.join("NEW_FILES.txt"), &(new.join("\n") + "\n"))?;
    }
    // the record stands before the first file is touched, so even a power cut leaves something to undo from
    keep_record(&r)?;
    for (i, f) in files.iter().enumerate() {
        if let Err(x) = put_back(&place(p, &f.path), Some(&f.after)) {
            let back: Vec<String> = files[..i].iter().filter_map(|g| put_back(&place(p, &g.path), g.before.as_deref()).err()).collect();
            if back.is_empty() {
                let _ = keep_record(&Record { undone: true, ..r });
                return Err(format!("{x}. What had been written was put back."));
            }
            return Err(format!("{x}. Some files could not be put back: {}. The originals are in {}", back.join("; "), folder.display()));
        }
    }
    Ok(r)
}

fn put_back(p: &Path, b: Option<&[u8]>) -> Result<(), String> {
    match b {
        Some(b) => {
            let t = p.with_extension("tmp_write");
            p.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&t, b)).and_then(|_| std::fs::rename(&t, p))
        }
        None => std::fs::remove_file(p),
    }
    .map_err(|e| format!("{}: {e}", p.display()))
}

/// Every write of the toolkit into this mod, newest first.
pub fn records(p: &Project) -> Vec<Record> {
    let mut v: Vec<Record> = std::fs::read_dir(p.data(&p.backups))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|d| d.file_name().to_string_lossy().starts_with("_backup_toolkit_"))
        .filter_map(|d| {
            let mut r: Record = serde_json::from_slice(&std::fs::read(d.path().join(RECORD)).ok()?).ok()?;
            r.folder = d.path();
            Some(r)
        })
        .filter(|r| r.mod_path == p.mod_path)
        .collect();
    v.sort_by(|a, b| b.made.cmp(&a.made).then(b.folder.cmp(&a.folder)));
    v
}

/// Puts the files back as they were. Refuses if any of them has been changed since, by hand or by a later write.
pub fn undo(p: &Project, r: &Record) -> Result<(), String> {
    if r.undone {
        return Err("This write has been undone already.".into());
    }
    if r.files.iter().any(|f| !f.path.starts_with(WORKSPACE)) && game_runs(p) {
        return Err("Crusader Kings III is running. Close it first.".into());
    }
    let mut old = Vec::new();
    for f in &r.files {
        let cur = now(&place(p, &f.path))?.map(|b| sha(&b));
        // a write that was cut short leaves some files untouched: those are back already
        if cur == f.before {
            continue;
        }
        if cur.as_ref() != Some(&f.after) {
            return Err(format!("{} has been changed since. Undo later writes first, or take the original from {}", f.path, r.folder.display()));
        }
        let b = match &f.before {
            None => None,
            Some(h) => {
                let b = std::fs::read(r.folder.join(kept(&f.path))).map_err(|e| format!("The backup of {} is missing: {e}", f.path))?;
                if sha(&b) != *h {
                    return Err(format!("The backup of {} is not what was saved. Nothing was changed.", f.path));
                }
                Some(b)
            }
        };
        old.push((place(p, &f.path), b));
    }
    for (f, b) in old {
        put_back(&f, b.as_deref())?;
    }
    keep_record(&Record { undone: true, ..r.clone() })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(s: &str) -> Date {
        Date::key(s).unwrap()
    }
    const T: &str = "\u{feff}# head\r\nk_a = { # A\r\n\t6000.1.1 = { holder = x liege = e_z } # one line\r\n\t# about 6050\r\n\t6050.1.1 = {\r\n\t\tholder = y # was z\r\n\t}\r\n}\r\nk_b = { }\r\nk_c = { 6000.1.1 = { holder = x } }";
    fn go(title: &str, date: &str, f: &str, v: Option<&str>) -> String {
        let mut t = T.to_string();
        edit_title(&mut t, title, d(date), f, v, "why").unwrap();
        assert!(parse::parse(&t).1.is_empty(), "{t}");
        assert!(!t.replace("\r\n", "").contains('\n'), "line endings: {t:?}");
        t
    }
    fn today() -> String {
        chrono::Local::now().format("%Y-%m-%d").to_string()
    }
    #[test]
    fn title_edits() {
        let n = today();
        assert_eq!(go("k_a", "6000.1.1", "liege", Some("h_q")), T.replace("liege = e_z } # one line", &format!("liege = h_q }} # one line | LR {n}: why (was e_z)")));
        assert_eq!(go("k_a", "6050.1.1", "holder", Some("w")), T.replace("holder = y # was z", &format!("holder = w # was z | LR {n}: why (was y)")));
        assert_eq!(go("k_a", "6050.1.1", "liege", Some("0")), T.replace("# was z\r\n", &format!("# was z\r\n\t\tliege = 0 # LR {n}: why\r\n")));
        assert_eq!(go("k_a", "6000.1.1", "government", Some("g")), T.replace("{ holder = x liege = e_z } # one line", &format!("{{ government = g holder = x liege = e_z }} # one line | LR {n}: why")));
        // a new day goes before the comment that belongs to the later entry
        assert_eq!(go("k_a", "6020.1.1", "holder", Some("w")), T.replace("\t# about", &format!("\t6020.1.1 = {{\r\n\t\tholder = w # LR {n}: why\r\n\t}}\r\n\t# about")));
        assert_eq!(go("k_a", "6060.1.1", "holder", Some("w")), T.replace("\t}\r\n}", &format!("\t}}\r\n\t6060.1.1 = {{\r\n\t\tholder = w # LR {n}: why\r\n\t}}\r\n}}")));
        assert_eq!(go("k_b", "6060.1.1", "holder", Some("w")), T.replace("k_b = { }", &format!("k_b = {{\r\n\t6060.1.1 = {{\r\n\t\tholder = w # LR {n}: why\r\n\t}}\r\n}}")));
        assert_eq!(go("k_c", "6060.1.1", "holder", Some("w")), T.replace("x } }", &format!("x }}\r\n\t6060.1.1 = {{\r\n\t\tholder = w # LR {n}: why\r\n\t}}\r\n}}")));
        assert_eq!(go("k_a", "6000.1.1", "liege", None), T.replace(" liege = e_z", ""));
        // the comment in the entry is somebody's, so the emptied entry stays
        assert_eq!(go("k_a", "6050.1.1", "holder", None), T.replace("holder = y # was z", "# was z").replace("\t\t# was z", "\t # was z"));
        assert_eq!(go("k_a", "6000.1.1", "holder", Some("x")), T);
        let mut t = "k_a = {\n\t1.1.1 = { holder = x } # y\n}".to_string();
        edit_title(&mut t, "k_a", d("1.1.1"), "holder", None, "").unwrap();
        assert_eq!(t, format!("k_a = {{\n\t# LR {n}: taken out: 1.1.1 = {{ holder = x }} # y\n}}"));
    }
    #[test]
    fn person_edits() {
        let p = "a_1 = {\n\tname = \"A\"\n\tfather = f\n\n\t5900.1.1 = { birth = yes }\n\t5950.1.1 = {\n\t\tdeath = yes\n\t}\n}\n";
        let go = |f: &str, v: Option<&str>| {
            let mut t = p.to_string();
            edit_person(&mut t, "a_1", f, v, "").map(|_| t)
        };
        let n = today();
        assert_eq!(go("birth", Some("5901.2.3")).unwrap(), p.replace("5900.1.1 = { birth = yes }", &format!("5901.2.3 = {{ birth = yes }} # LR {n}: was 5900.1.1")));
        assert_eq!(go("father", None).unwrap(), p.replace("\tfather = f\n", ""));
        assert_eq!(go("mother", Some("m")).unwrap(), p.replace("\tname", "\tmother = m\n\tname"));
        assert_eq!(go("name", Some("Bé")).unwrap(), p.replace("\"A\"", &format!("\"Bé\" # LR {n}: was A")));
        assert_eq!(go("death", None).unwrap(), p.replace("\t5950.1.1 = {\n\t\tdeath = yes\n\t}\n", ""));
        assert!(go("birth", None).is_err());
    }
    #[test]
    fn words() {
        assert!(plain("LR_a-b.1") && !plain("a b") && !plain("a}") && !plain("a#") && !plain("") && !plain("a\"") && !plain("a\n"));
        let mut t = String::new();
        append(&mut t, "a = {\n}\n");
        append(&mut t, "b = {\n}\n");
        assert_eq!(t, "\u{feff}a = {\n}\n\nb = {\n}\n");
        let x = diff("1\n2\n3\n4\n5\n6\n7\n8\n9", "1\n2\n3\n4\nX\nY\n6\n7\n8\n9");
        assert_eq!(x.iter().filter(|l| l.0 != ' ').map(|l| l.2.as_str()).collect::<Vec<_>>(), ["5", "X", "Y"]);
        assert_eq!(x.len(), 9);
    }
}
