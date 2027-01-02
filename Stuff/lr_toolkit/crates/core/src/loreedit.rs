//! Editing the lore timeline. What is changed waits in drafts/lore.json. Writing puts it into the two files written by hand
//! (lore_overrides.json for entries of the documents, lore_additions.json for all others) and lets the timeline's own builder
//! work out the rest on a copy, so the page, the HTML and the builder can never say different things.
use crate::{Map, Project, World, lore::{self, Entry}, parse, project::save, write::{self, Bytes, WORKSPACE}};
use rayon::prelude::*;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::{Path, PathBuf}};

const BY_HAND: &str = "lore_overrides.json";
const ADDED: &str = "lore_additions.json";
const BUILDER: &str = "build_lore_timeline.py";
const TEMPLATE: &str = "timeline_template.html";
const PAGE: &str = "LR_lore_timeline.html";

pub type Link = [String; 2];

/// Everything about an entry that can be changed.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Form {
    pub source: String,
    /// Real year, BC negative, never 0.
    pub year: i32,
    pub title: String,
    pub summary: String,
    pub regions: Vec<String>,
    /// None: left to the builder, which guesses from the year and shared names.
    pub replaces: Option<Vec<String>>,
    /// Why the entry no longer counts.
    pub aside: String,
    pub draft: bool,
    /// Places in the mod that tell it, named by hand: type and key.
    pub links: Vec<Link>,
    /// Places the builder found that have nothing to do with it.
    pub not: Vec<Link>,
}

impl Form {
    pub fn of(e: &Entry) -> Form {
        Form {
            source: e.source.clone(),
            year: e.real,
            title: e.title.clone(),
            summary: e.summary.clone(),
            regions: e.regions.clone(),
            replaces: e.decided.then(|| e.replaces.clone()),
            aside: e.aside.clone(),
            draft: e.draft,
            links: e.by_hand.clone(),
            not: e.not.clone(),
        }
    }
    fn fields(&self) -> [(&'static str, Value); 9] {
        [
            ("year", json!(self.year)),
            ("title", json!(self.title)),
            ("summary", json!(self.summary)),
            ("region", json!(self.regions)),
            ("replaces", json!(self.replaces)),
            ("aside", json!(self.aside)),
            ("draft", json!(self.draft)),
            ("tags", json!(self.links.iter().map(tag).collect::<Vec<_>>())),
            ("not", json!(self.not.iter().map(tag).collect::<Vec<_>>())),
        ]
    }
    fn tidy(&mut self) {
        let one = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        (self.title, self.summary, self.aside) = (one(&self.title).trim_end_matches('.').into(), one(&self.summary), one(&self.aside));
    }
}

/// A year as people write it: "1019", "44 BC", "-44", "1019 AD", or a year of the mod's own calendar such as "6019".
pub fn year_of(c: &crate::Calendar, s: &str) -> Option<i32> {
    let t = s.trim();
    if let Ok(n) = t.parse::<i32>() {
        return Some(if n > 3000 { c.to_real(n) } else { n }).filter(|n| *n != 0);
    }
    c.read(t).filter(|_| t.chars().next().is_some_and(|x| x.is_ascii_digit() || x.is_ascii_alphabetic())).map(|d| if d.0 > 3000 || t.contains(|x: char| x.is_alphabetic()) { c.to_real(d.0) } else { d.0 })
}

fn tag(l: &Link) -> Value {
    json!({ "type": l[0], "key": l[1] })
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Edit {
    pub id: String,
    /// First words in the document: numbers move when the document is changed, these stay.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub starts: String,
    /// None: a new entry.
    pub was: Option<Form>,
    /// None: the entry goes.
    pub now: Option<Form>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Source {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub file: String,
}

/// The timeline with its files as they stand now.
#[derive(Clone, Debug, Default)]
pub struct Book {
    pub entries: Vec<Entry>,
    pub sources: Vec<Source>,
    /// Sources new entries may be added to.
    pub open: Vec<String>,
    pub regions: Vec<String>,
    /// American spelling to British.
    spelling: Vec<(String, String)>,
    /// Why nothing can be changed, if so.
    pub shut: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Note {
    pub id: String,
    pub stop: bool,
    pub text: String,
}

/// The source that new entries get when none is named.
pub const TEAM: (&str, &str) = ("team", "Lore team, written in the toolkit");

fn dir(p: &Project) -> String {
    p.lore.rsplit_once('/').map_or(String::new(), |x| format!("{}/", x.0))
}
fn file(p: &Project, n: &str) -> PathBuf {
    p.data(&format!("{}{n}", dir(p)))
}
fn text(f: &Path) -> Result<String, String> {
    std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))
}

/// American spelling to British, from the table of the spelling tool.
pub fn spelling(p: &Project) -> Vec<(String, String)> {
    let t = if p.spelling.is_empty() { String::new() } else { std::fs::read_to_string(p.data(&p.spelling)).unwrap_or_default() };
    let t = t.split_once("MAP = {").map_or("", |x| x.1).split('}').next().unwrap_or("");
    Regex::new(r#""(\w+)": "(\w+)""#).unwrap().captures_iter(t).map(|c| (c[1].to_string(), c[2].to_string())).collect()
}

impl Book {
    pub fn load(p: &Project) -> Result<Book, String> {
        let v: Value = serde_json::from_str(&text(&p.data(&p.lore))?).map_err(|e| format!("{}: {e}", p.lore))?;
        let mut b = Book { entries: lore::read(&v), regions: serde_json::from_value(v["regions"].clone()).unwrap_or_default(), sources: serde_json::from_value(v["sources"].clone()).unwrap_or_default(), ..Default::default() };
        if let Some(n) = [BY_HAND, ADDED, BUILDER, TEMPLATE].iter().find(|n| !file(p, n).is_file()) {
            b.shut = Some(format!("{n} is missing beside the timeline."));
            return Ok(b);
        }
        let a: Value = serde_json::from_str(&text(&file(p, ADDED))?).map_err(|e| format!("{ADDED}: {e}"))?;
        b.open = a["sources"].as_array().into_iter().flatten().chain([&a["source"]]).filter_map(|s| s["id"].as_str().map(String::from)).collect();
        if !b.open.iter().any(|x| x == TEAM.0) {
            b.open.insert(0, TEAM.0.into());
        }
        if !b.sources.iter().any(|s| s.id == TEAM.0) {
            b.sources.push(Source { id: TEAM.0.into(), name: TEAM.1.into(), file: String::new() });
        }
        if b.entries.iter().all(|e| e.text.is_empty()) {
            b.shut = Some("The timeline was made before entries could be changed here. Look through the mod again first.".into());
        }
        b.spelling = spelling(p);
        Ok(b)
    }
    pub fn entry(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }
    pub fn source_name<'a>(&'a self, id: &'a str) -> &'a str {
        self.sources.iter().find(|s| s.id == id).map_or(id, |s| &s.name)
    }

    /// The change of an entry, with what it says now as both sides.
    pub fn edit(&self, id: &str) -> Option<Edit> {
        let e = self.entry(id)?;
        Some(Edit { id: id.into(), starts: self.starts(e), was: Some(Form::of(e)), now: Some(Form::of(e)) })
    }
    /// As few first words as tell the entry from every other, six at least.
    fn starts(&self, e: &Entry) -> String {
        if e.text.is_empty() {
            return String::new();
        }
        let mut n = 0;
        for (i, _) in e.text.char_indices().filter(|(_, c)| c.is_whitespace()).chain([(e.text.len(), ' ')]) {
            n += 1;
            if n >= 6 && self.entries.iter().filter(|x| x.text.starts_with(&e.text[..i])).count() < 2 {
                return e.text[..i].into();
            }
        }
        e.text.clone()
    }
    /// A new, empty entry with the next free number of its source.
    pub fn new_entry(&self, edits: &[Edit], source: &str, year: i32) -> Edit {
        let ids: Vec<&str> = self.entries.iter().map(|e| e.id.as_str()).chain(edits.iter().map(|e| e.id.as_str())).collect();
        let pre = self.entries.iter().find(|e| e.source == source).and_then(|e| e.id.rsplit_once('-')).map_or_else(|| source.chars().take_while(|c| c.is_ascii_alphabetic()).take(6).collect(), |x| x.0.to_string());
        let n = ids.iter().filter_map(|i| i.strip_prefix(&pre)?.strip_prefix('-')?.parse::<u32>().ok()).max().unwrap_or(0) + 1;
        Edit { id: format!("{pre}-{n:02}"), starts: String::new(), was: None, now: Some(Form { source: source.into(), year, replaces: Some(vec![]), draft: true, ..Default::default() }) }
    }

    /// Lays waiting changes on the entries as they are now. What others changed in the meantime is kept wherever the change
    /// does not touch it.
    pub fn rebase(&self, edits: &mut Vec<Edit>) -> Vec<Note> {
        let mut said = Vec::new();
        for x in edits.iter_mut() {
            let here = self.entry(&x.id).filter(|e| x.starts.is_empty() || e.text.starts_with(&x.starts)).or_else(|| self.entries.iter().find(|e| !x.starts.is_empty() && e.text.starts_with(&x.starts)));
            let Some(e) = here else {
                if x.now.is_none() {
                    x.was = None; // gone already
                } else if x.was.is_some() {
                    said.push(Note { id: x.id.clone(), stop: true, text: "The entry is no longer in the timeline.".into() });
                }
                continue;
            };
            x.id = e.id.clone();
            let cur = Form::of(e);
            let (Some(now), Some(was)) = (&mut x.now, &mut x.was) else {
                x.was = Some(cur);
                continue;
            };
            macro_rules! lay {
                ($($f:ident $n:literal),*) => {$(
                    if cur.$f != was.$f {
                        if now.$f == was.$f {
                            now.$f = cur.$f.clone();
                        } else if now.$f != cur.$f {
                            said.push(Note { id: x.id.clone(), stop: false, text: format!("Somebody else changed the {} too; yours would take its place.", $n) });
                        }
                    }
                )*};
            }
            lay!(year "year", title "title", summary "text", regions "regions", replaces "list of entries it replaces", aside "reason for setting it aside", draft "draft mark", links "links", not "links that are wrong");
            *was = cur;
        }
        edits.retain(|x| x.was != x.now);
        said
    }

    /// An entry as it will be.
    pub fn now<'a>(&'a self, edits: &'a [Edit], id: &str) -> Option<Form> {
        match edits.iter().find(|x| x.id == id) {
            Some(x) => x.now.clone(),
            None => self.entry(id).map(Form::of),
        }
    }

    pub fn check(&self, edits: &[Edit], places: Option<(&World, &Places)>) -> Vec<Note> {
        let mut v = Vec::new();
        let by: Map<&str, &Edit> = edits.iter().map(|x| (x.id.as_str(), x)).collect();
        let old: Map<&str, &Entry> = self.entries.iter().map(|e| (e.id.as_str(), e)).collect();
        let stands = |id: &str| by.get(id).map_or(old.contains_key(id), |x| x.now.is_some());
        let reps = |id: &str| -> Vec<String> { by.get(id).map_or_else(|| old.get(id).filter(|e| e.decided).map(|e| e.replaces.clone()), |x| x.now.as_ref().and_then(|n| n.replaces.clone())).unwrap_or_default() };
        for x in edits {
            let mut say = |stop, text: String| v.push(Note { id: x.id.clone(), stop, text });
            let Some(n) = &x.now else {
                if old.get(x.id.as_str()).is_some_and(|e| !e.text.is_empty()) {
                    say(true, "An entry of a document cannot be taken out here. Set it aside instead.".into());
                }
                let need: Vec<&str> = self.entries.iter().map(|e| e.id.as_str()).chain(edits.iter().filter(|y| y.was.is_none()).map(|y| y.id.as_str())).filter(|i| *i != x.id && stands(i) && reps(i).contains(&x.id)).collect();
                if !need.is_empty() {
                    say(true, format!("{} still names it among the entries it replaces.", need.join(", ")));
                }
                continue;
            };
            if x.was.is_none() && old.contains_key(x.id.as_str()) {
                say(true, "There is an entry of that number already.".into());
            }
            if n.year == 0 || n.year.abs() > 9000 {
                say(true, "It has no year. There was no year 0.".into());
            }
            if n.title.trim().is_empty() {
                say(true, "It has no title.".into());
            }
            if n.summary.trim().is_empty() {
                say(true, "It has no text.".into());
            }
            let len = n.title.chars().count();
            if len > 90 {
                say(false, format!("The title has {len} letters; about 90 fit on one line."));
            }
            let (chars, ends) = (n.summary.chars().count(), n.summary.matches(['.', '!', '?']).count());
            if chars > 700 {
                say(false, format!("The text has {chars} letters in about {ends} sentences. The timeline wants two or three sentences."));
            }
            // "1018: Julian V found dead" in an entry moved to another year
            if let Some(y) = n.title.split_once(':').and_then(|t| t.0.trim().parse::<i32>().ok()).filter(|y| *y != n.year.abs()) {
                say(false, format!("The title begins with the year {y}, but the entry stands in {}.", n.year.abs()));
            }
            for (a, b) in &self.spelling {
                let t = format!(" {} {} ", n.title, n.summary).to_lowercase();
                if t.split(|c: char| !c.is_alphanumeric()).any(|w| w == a) {
                    say(false, format!("'{a}' is the American spelling; we write '{b}'."));
                }
            }
            for r in n.regions.iter().filter(|r| !self.regions.contains(r)) {
                say(false, format!("No other entry names the region {r}."));
            }
            if n.source.is_empty() || (x.was.is_none() && !self.open.contains(&n.source)) {
                say(true, format!("'{}' is no source that new entries can be added to.", n.source));
            }
            for r in n.replaces.iter().flatten() {
                if *r == x.id {
                    say(true, "It cannot replace itself.".into());
                } else if !stands(r) {
                    say(true, format!("It replaces {r}, which does not exist."));
                } else if reps(r).contains(&x.id) {
                    say(true, format!("It and {r} replace each other."));
                }
            }
            if let Some((_, e)) = old.iter().filter(|(i, e)| **i != x.id && e.real == n.year && !e.title.is_empty() && e.title.eq_ignore_ascii_case(n.title.trim())).min_by_key(|x| x.0) {
                say(false, format!("{} of the same year has the same title.", e.id));
            }
            if let Some((w, p)) = places {
                for [t, k] in &n.links {
                    match p.there(w, t, k) {
                        Some(false) => say(true, format!("The mod has no {} {k}.", t.replace('_', " "))),
                        None => say(false, format!("Whether the mod has the {} {k} was not checked.", t.replace('_', " "))),
                        _ => {}
                    }
                }
            }
        }
        v.sort_by_key(|n| !n.stop);
        v
    }

    /// The two files written by hand, with the changes in them.
    fn files(&self, by_hand: &str, added: &str, edits: &[Edit]) -> Result<(String, String), String> {
        let bad = |n: &str, e: serde_json::Error| format!("{n}: {e}");
        let mut o: serde_json::Map<String, Value> = serde_json::from_str(by_hand).map_err(|e| bad(BY_HAND, e))?;
        let mut a: Value = serde_json::from_str(added).map_err(|e| bad(ADDED, e))?;
        let (o0, a0) = (o.clone(), a.clone());
        let main = a["source"]["id"].as_str().unwrap_or("").to_string();
        for x in edits {
            let e = self.entry(&x.id);
            if let Some(e) = e.filter(|e| !e.text.is_empty()) {
                let (Some(now), Some(was)) = (&x.now, &x.was) else { return Err(format!("{}: an entry of a document cannot be taken out", x.id)) };
                let own = |v: &Value| v["starts"].as_str().is_none_or(|s| e.text.starts_with(s));
                let key = o.get(&e.id).filter(|v| own(v)).map(|_| e.id.clone()).or_else(|| o.iter().find(|(_, v)| v["starts"].as_str().is_some_and(|s| !s.is_empty() && e.text.starts_with(s))).map(|x| x.0.clone())).unwrap_or(e.id.clone());
                let mut row = o.get(&key).filter(|v| own(v)).and_then(|v| v.as_object().cloned()).unwrap_or_else(|| [("starts".to_string(), json!(self.starts(e)))].into_iter().collect());
                let doc = e.original.as_ref().map_or_else(|| Form { replaces: None, ..was.clone() }, |d| Form { year: d.year, title: d.title.clone(), summary: d.summary.clone(), regions: d.regions.clone(), ..Default::default() });
                for (((k, n), (_, w)), (_, d)) in now.fields().into_iter().zip(was.fields()).zip(doc.fields()) {
                    if n == w || k == "draft" {
                        continue;
                    }
                    if n.is_null() || n == json!("") || (["tags", "not"].contains(&k) && n == json!([])) || (["year", "title", "summary", "region"].contains(&k) && n == d) {
                        row.shift_remove(k);
                    } else {
                        row.insert(k.into(), n);
                    }
                }
                if row.keys().any(|k| k != "starts") { drop(o.insert(key, Value::Object(row))) } else { drop(o.shift_remove(&key)) }
                continue;
            }
            let rows = a["entries"].as_array_mut().ok_or(format!("{ADDED} has no entries"))?;
            let at = rows.iter().position(|r| r["id"] == json!(x.id));
            let Some(now) = &x.now else {
                at.map(|i| rows.remove(i));
                continue;
            };
            let i = at.unwrap_or_else(|| {
                rows.push(json!({ "id": x.id }));
                rows.len() - 1
            });
            let r = rows[i].as_object_mut().ok_or(format!("{ADDED}: {} is no entry", x.id))?;
            let was = x.was.as_ref().map(|w| w.fields());
            for (j, (k, n)) in now.fields().into_iter().enumerate() {
                if at.is_some() && was.as_ref().is_some_and(|w| w[j].1 == n) {
                    continue;
                }
                let k = if k == "year" { "real_year" } else { k };
                if ["aside", "tags", "not"].contains(&k) && (n == json!("") || n == json!([])) {
                    r.shift_remove(k);
                } else {
                    r.insert(k.into(), if k == "replaces" && n.is_null() { json!([]) } else { n });
                }
            }
            if at.is_none() && now.source != main {
                r.insert("source".into(), json!(now.source));
                let s = a.as_object_mut().unwrap().entry("sources").or_insert(json!([])).as_array_mut().ok_or(format!("{ADDED}: sources is no list"))?;
                if !s.iter().any(|y| y["id"] == json!(now.source)) {
                    s.push(json!(self.sources.iter().find(|y| y.id == now.source).ok_or(format!("unknown source {}", now.source))?));
                }
            }
        }
        // the files keep their own layout, so that Git shows only what was changed
        let style = |v0: &Value, v: &Value, t: &str| {
            let nl = t.replace("\r\n", "\n");
            let pick = if lines(v0).trim_end() == nl.trim_end() { lines } else { pretty };
            let s = pick(v).trim_end().to_string() + &nl[nl.trim_end().len()..];
            if t.contains("\r\n") { s.replace('\n', "\r\n") } else { s }
        };
        Ok((if o == o0 { by_hand.into() } else { style(&Value::Object(o0), &Value::Object(o), by_hand) }, if a == a0 { added.into() } else { style(&a0, &a, added) }))
    }
}

/// On one line, as Python writes it.
fn flat(v: &Value) -> String {
    match v {
        Value::Object(m) => format!("{{{}}}", m.iter().map(|(k, v)| format!("{}: {}", json!(k), flat(v))).collect::<Vec<_>>().join(", ")),
        Value::Array(a) => format!("[{}]", a.iter().map(flat).collect::<Vec<_>>().join(", ")),
        v => v.to_string(),
    }
}
/// One line for each entry.
fn lines(v: &Value) -> String {
    let v = v.as_object().map(|m| m.iter().map(|(k, v)| format!(" {}: {}", json!(k), flat(v))).collect::<Vec<_>>().join(",\n")).unwrap_or_default();
    format!("{{\n{v}\n}}\n")
}
fn pretty(v: &Value) -> String {
    let mut out = Vec::new();
    let mut s = serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::with_indent(b" "));
    v.serialize(&mut s).unwrap();
    String::from_utf8(out).unwrap()
}

// ---------- drafts

fn drafts(p: &Project) -> PathBuf {
    p.home.join("drafts/lore.json")
}
pub fn load_drafts(p: &Project) -> Result<Vec<Edit>, String> {
    let f = drafts(p);
    if !f.is_file() {
        return Ok(vec![]);
    }
    serde_json::from_str(&text(&f)?).map_err(|e| format!("{}: {e}", f.display()))
}
pub fn save_drafts(p: &Project, v: &[Edit]) -> Result<(), String> {
    let f = drafts(p);
    if v.is_empty() && f.is_file() {
        return std::fs::remove_file(&f).map_err(|e| format!("{}: {e}", f.display()));
    }
    if v.is_empty() { Ok(()) } else { save(&f, &serde_json::to_string_pretty(v).map_err(|e| e.to_string())?) }
}
/// Puts a change in its place on the list; one that changes nothing leaves it.
pub fn keep(v: &mut Vec<Edit>, x: Edit) {
    let same = x.was == x.now;
    match v.iter().position(|y| y.id == x.id) {
        Some(i) if same => drop(v.remove(i)),
        Some(i) => v[i] = x,
        None if same => {}
        None => v.push(x),
    }
}

// ---------- places in the mod

/// Everything in the mod that can tell lore, by kind: key -> file and line.
#[derive(Default, Debug)]
pub struct Places(BTreeMap<&'static str, BTreeMap<String, (String, u32)>>);

/// Kinds of places, as the builder names them.
pub const KINDS: [&str; 16] = ["event", "decision", "bookmark", "title", "character", "trait", "building", "great_project", "faith", "religion", "culture", "game_rule", "artifact", "battlefield", "legend", "loc"];

impl Places {
    pub fn load(w: &World) -> Places {
        let root = &w.project().mod_path;
        let (top, ev) = (Regex::new(r"^([\w.\-]+)\s*=\s*\{").unwrap(), Regex::new(r"^\s*([\w\-]+\.\d+)\s*=\s*\{").unwrap());
        let of = [
            ("event", "events"), ("decision", "common/decisions"), ("bookmark", "common/bookmarks/bookmarks"), ("trait", "common/traits"), ("building", "common/buildings"),
            ("building", "common/districts"), ("great_project", "common/great_projects/types"), ("faith", "common/religion/faith_types"), ("faith", "common/religion/rite_types"),
            ("religion", "common/religion/religion_types"), ("culture", "common/culture/cultures"), ("game_rule", "common/game_rules"), ("legend", "common/legends/legend_seeds"),
        ];
        let all: Vec<(&'static str, String, String, u32)> = of
            .par_iter()
            .flat_map(|(k, sub)| parse::files(root, sub, "txt").into_par_iter().map(move |f| (*k, f)))
            .flat_map_iter(|(k, (rel, p))| {
                let (t, r) = (parse::read(&p), if k == "event" { &ev } else { &top });
                t.lines().enumerate().filter_map(|(i, l)| Some((k, r.captures(l)?[1].to_string(), rel.clone(), i as u32 + 1))).collect::<Vec<_>>()
            })
            .collect();
        let mut m: BTreeMap<&'static str, BTreeMap<String, (String, u32)>> = BTreeMap::new();
        for (k, key, f, l) in all {
            m.entry(k).or_default().entry(key).or_insert((f, l));
        }
        Places(m)
    }
    /// None: this kind is not read here.
    pub fn there(&self, w: &World, kind: &str, key: &str) -> Option<bool> {
        match kind {
            "title" => Some(w.title(key).is_some()),
            "character" => Some(w.person(key).is_some()),
            "loc" => Some(w.loc.contains_key(key)),
            _ => self.0.get(kind).map(|m| m.contains_key(key)),
        }
    }
    fn name(w: &World, kind: &str, key: &str) -> String {
        match kind {
            "title" => w.name(key),
            "character" => w.person(key).map_or(String::new(), |p| format!("{}, {}", w.person_name(key), p.birth.map_or("?".into(), |b| w.project().calendar.label(b.0)))),
            "loc" => w.text(key).unwrap_or_default(),
            _ => [format!("{key}.t"), format!("trait_{key}"), format!("rule_{key}"), key.to_string(), format!("{key}_name"), format!("building_{key}"), format!("building_type_{key}")].iter().find_map(|k| w.text(k)).unwrap_or_default(),
        }
    }
    /// Keys whose key or name holds all the words.
    pub fn find(&self, w: &World, kind: &str, q: &str, most: usize) -> Vec<(String, String)> {
        let q: Vec<String> = q.to_lowercase().split_whitespace().map(String::from).collect();
        if q.is_empty() {
            return vec![];
        }
        let keys: Vec<&String> = match kind {
            "title" => w.title_ix.keys().collect(),
            "character" => w.people.iter().map(|p| &p.key).collect(),
            "loc" => w.loc.keys().collect(),
            _ => self.0.get(kind).map(|m| m.keys().collect()).unwrap_or_default(),
        };
        let mut v: Vec<(String, String)> = keys
            .into_par_iter()
            .filter_map(|k| {
                let n = Self::name(w, kind, k);
                let t = format!("{k} {n}").to_lowercase();
                q.iter().all(|x| t.contains(x)).then(|| (k.clone(), n.chars().take(90).collect()))
            })
            .collect();
        v.sort_by(|a, b| a.0.len().cmp(&b.0.len()).then(a.0.cmp(&b.0)));
        v.truncate(most);
        v
    }
}

// ---------- building and writing

#[derive(Clone, Debug)]
pub struct Built {
    pub files: Vec<Bytes>,
    /// What the builder said that somebody should know.
    pub said: Vec<String>,
    pub count: String,
    edits: Vec<Edit>,
}

/// What writing would do to the two files: their names and the changed lines.
pub fn preview(p: &Project, edits: &[Edit]) -> Result<Vec<(String, Vec<(char, usize, String)>)>, String> {
    let b = Book::load(p)?;
    let mut x = edits.to_vec();
    b.rebase(&mut x);
    let (o, a) = (text(&file(p, BY_HAND))?, text(&file(p, ADDED))?);
    let (o2, a2) = b.files(&o, &a, &x)?;
    Ok([(BY_HAND, o, o2), (ADDED, a, a2)].into_iter().filter(|x| x.1 != x.2).map(|(n, a, b)| (format!("{}{n}", dir(p)), write::diff(&a, &b))).collect())
}

/// Runs the builder on a copy, with the changes in it, and looks whether each has come out as asked. Without changes it only
/// looks through the mod again. Takes about ten seconds.
pub fn build(w: &World, edits: &[Edit]) -> Result<Built, String> {
    let p = w.project();
    let b = Book::load(p)?;
    let mut edits = edits.to_vec();
    let mut said = b.rebase(&mut edits);
    edits.iter_mut().filter_map(|x| x.now.as_mut()).for_each(Form::tidy);
    if !edits.is_empty() {
        if let Some(s) = b.shut {
            return Err(s);
        }
        let places = Places::load(w);
        said.extend(b.check(&edits, Some((w, &places))));
    }
    if let Some(n) = said.iter().find(|n| n.stop) {
        return Err(format!("{}: {}", n.id, n.text));
    }
    let (fo, fa) = (Bytes::new(p, format!("{WORKSPACE}{}{BY_HAND}", dir(p)), vec![])?, Bytes::new(p, format!("{WORKSPACE}{}{ADDED}", dir(p)), vec![])?);
    let of = |b: &Bytes| String::from_utf8(b.before.clone().unwrap_or_default()).map_err(|_| format!("{} is no text", b.path));
    let (o, a) = b.files(&of(&fo)?, &of(&fa)?, &edits)?;

    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let stage = std::env::temp_dir().join(format!("lr_lore_{}_{t}", std::process::id()));
    std::fs::create_dir(&stage).map_err(|e| format!("{}: {e}", stage.display()))?;
    let out = run(p, &stage, &o, &a);
    let _ = std::fs::remove_dir_all(&stage);
    let (log, json_, html) = out?;
    let v: Value = serde_json::from_slice(&json_).map_err(|e| e.to_string())?;
    let new: Map<String, Entry> = lore::read(&v).into_iter().map(|e| (e.id.clone(), e)).collect();
    for x in &edits {
        let got = new.get(&x.id).map(Form::of);
        if got != x.now {
            return Err(format!("{}: the builder made something else of it. Nothing was written.\nwanted {:?}\ngot {got:?}", x.id, x.now));
        }
    }
    let mut files = vec![Bytes { after: o.into_bytes(), ..fo }, Bytes { after: a.into_bytes(), ..fa }];
    files.retain(|f| f.before.as_ref() != Some(&f.after));
    let main = Bytes::new(p, format!("{WORKSPACE}{}", p.lore), json_)?;
    // the time of the run alone is no change
    let less = |b: &[u8]| serde_json::from_slice::<Value>(b).ok().map(|mut v| (v["generated"] = Value::Null, v).1);
    if !files.is_empty() || main.before.as_deref().and_then(less) != less(&main.after) {
        files.push(main);
        files.push(Bytes::new(p, format!("{WORKSPACE}{}{PAGE}", dir(p)), html)?);
    }
    let mut lines: Vec<String> = log.lines().map(str::trim).filter(|l| l.starts_with("override not placed") || l.starts_with("replaces unknown")).map(String::from).collect();
    lines.extend(said.into_iter().map(|n| format!("{}: {}", n.id, n.text)));
    let s = &v["stats"];
    Ok(Built { files, said: lines, count: format!("{} entries, {} of them told in the mod", s["entries"], s["told"]), edits })
}

fn run(p: &Project, stage: &Path, by_hand: &str, added: &str) -> Result<(String, Vec<u8>, Vec<u8>), String> {
    let at = |n: &str| stage.join(n);
    let e = |x: std::io::Error| x.to_string();
    std::fs::write(at(BY_HAND), by_hand).and_then(|_| std::fs::write(at(ADDED), added)).and_then(|_| std::fs::copy(file(p, TEMPLATE), at(TEMPLATE))).map_err(e)?;
    let o = parse::quiet("python")
        .arg(file(p, BUILDER))
        .arg("--mod")
        .arg(&p.mod_path)
        .arg("--here")
        .arg(stage)
        .envs([("PYTHONUTF8", "1"), ("PYTHONDONTWRITEBYTECODE", "1")])
        .output()
        .map_err(|x| format!("python: {x}"))?;
    if !o.status.success() {
        let t = String::from_utf8_lossy(&o.stderr);
        return Err(format!("The builder of the timeline failed: {}", t.trim().lines().last().unwrap_or("it said nothing")));
    }
    let j = Path::new(&p.lore).file_name().unwrap_or_default();
    Ok((String::from_utf8_lossy(&o.stdout).into_owned(), std::fs::read(stage.join(j)).map_err(e)?, std::fs::read(at(PAGE)).map_err(e)?))
}

/// Writes what was built and takes its changes off the list.
pub fn apply(p: &Project, b: &Built) -> Result<write::Record, String> {
    let n = b.edits.len();
    let what = if n == 0 { "The lore timeline, looked through again".into() } else { format!("Lore: {}", b.edits.iter().map(|x| x.id.as_str()).take(12).collect::<Vec<_>>().join(", ") + if n > 12 { " ..." } else { "" }) };
    let r = write::put(p, b.files.clone(), &what)?;
    let mut left = load_drafts(p)?;
    left.iter_mut().filter_map(|x| x.now.as_mut()).for_each(Form::tidy);
    Book::load(p)?.rebase(&mut left);
    save_drafts(p, &left)?;
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book() -> Book {
        let doc = |id: &str, real, text: &str| Entry { id: id.into(), real, year: real + 5000, text: text.into(), title: "T".into(), summary: "S.".into(), source: "kat".into(), ..Default::default() };
        let add = Entry { id: "egy-01".into(), real: -30, title: "A".into(), summary: "B.".into(), source: "egypt".into(), decided: true, replaces: vec!["kat-0001".into()], ..Default::default() };
        Book { entries: vec![doc("kat-0001", 5, "One two three four five six seven"), doc("kat-0002", 6, "One two three four five six eight"), add], open: vec!["team".into(), "egypt".into()], sources: vec![Source { id: "team".into(), name: "Team".into(), file: String::new() }], regions: vec!["Italia".into()], spelling: vec![("honor".into(), "honour".into())], shut: None }
    }
    const O: &str = "{\n \"_readme\": \"x\",\n \"kat-0002\": {\"starts\": \"One two three four five six eight\", \"tags\": [{\"type\": \"title\", \"key\": \"k_x\"}]}\n}\n";
    const A: &str = "{\n \"source\": {\n  \"id\": \"egypt\"\n },\n \"entries\": [\n  {\n   \"id\": \"egy-01\",\n   \"real_year\": -30\n  }\n ]\n}";

    #[test]
    fn years() {
        let c = crate::Calendar { name: "LR".into(), offset: 5000, others: vec![] };
        let y = |s| year_of(&c, s);
        assert_eq!([y("1019"), y(" 44 BC"), y("-44"), y("1019 AD"), y("6019"), y("6019.3.1"), y("4957.3.15"), y("3 CE")], [Some(1019), Some(-44), Some(-44), Some(1019), Some(1019), Some(1019), Some(-44), Some(3)]);
        assert_eq!([y(""), y("0"), y("x"), y("44 B")], [None; 4]);
    }
    #[test]
    fn puts_and_takes_back() {
        let b = book();
        let mut x = b.edit("kat-0001").unwrap();
        assert_eq!(x.starts, "One two three four five six seven");
        let n = x.now.as_mut().unwrap();
        (n.title, n.year) = ("New".into(), 7);
        let (o, a) = b.files(O, A, &[x.clone()]).unwrap();
        assert_eq!(a, A);
        assert_eq!(o, O.replace("]}\n}", "]},\n \"kat-0001\": {\"starts\": \"One two three four five six seven\", \"year\": 7, \"title\": \"New\"}\n}"));
        // and back to the words of the document
        let mut c = b.clone();
        let e = &mut c.entries[0];
        e.original = Some(lore::Original { year: 5, title: "T".into(), summary: "S.".into(), regions: vec![] });
        (e.title, e.real) = ("New".into(), 7);
        let mut x = c.edit("kat-0001").unwrap();
        let n = x.now.as_mut().unwrap();
        (n.title, n.year) = ("T".into(), 5);
        assert_eq!(c.files(&o, A, &[x]).unwrap().0, O);
        // what else stands in a row stays
        let mut x = b.edit("kat-0002").unwrap();
        x.now.as_mut().unwrap().aside = "Changed.".into();
        assert!(b.files(O, A, &[x]).unwrap().0.contains("\"key\": \"k_x\"}], \"aside\": \"Changed.\"}"));
    }
    #[test]
    fn new_and_gone() {
        let b = book();
        let mut x = b.new_entry(&[], "team", 12);
        assert_eq!(x.id, "team-01");
        assert_eq!(b.new_entry(&[x.clone()], "team", 12).id, "team-02");
        assert_eq!(b.new_entry(&[], "egypt", 12).id, "egy-02");
        assert!(b.check(&[x.clone()], None).iter().filter(|n| n.stop).count() == 2);
        let n = x.now.as_mut().unwrap();
        (n.title, n.summary) = ("N".into(), "For honor.".into());
        assert!(b.check(&[x.clone()], None).iter().all(|n| !n.stop && n.text.contains("honour")));
        let (o, a) = b.files(O, A, &[x]).unwrap();
        assert_eq!(o, O);
        let v: Value = serde_json::from_str(&a).unwrap();
        assert_eq!((v["entries"][1]["source"].as_str(), v["sources"][0]["id"].as_str(), &v["entries"][1]["replaces"]), (Some("team"), Some("team"), &json!([])));
        let gone = Edit { now: None, ..b.edit("egy-01").unwrap() };
        assert!(!b.files(O, A, &[gone]).unwrap().1.contains("egy-01"));
        let no = Edit { now: None, ..b.edit("kat-0001").unwrap() };
        assert!(b.check(&[no], None).iter().any(|n| n.stop));
    }
    #[test]
    fn circles_and_others() {
        let b = book();
        let mut x = b.edit("kat-0001").unwrap();
        x.now.as_mut().unwrap().replaces = Some(vec!["egy-01".into()]);
        assert!(b.check(&[x.clone()], None).iter().any(|n| n.stop && n.text.contains("each other")));
        // somebody changes the summary, and the same field, in the meantime
        let mut c = b.clone();
        c.entries[0].summary = "Theirs.".into();
        let mut v = vec![x.clone()];
        assert!(c.rebase(&mut v).is_empty());
        assert_eq!(v[0].now.as_ref().unwrap().summary, "Theirs.");
        x.now.as_mut().unwrap().summary = "Mine.".into();
        let mut v = vec![x];
        assert_eq!(c.rebase(&mut v).len(), 1);
        assert_eq!(v[0].now.as_ref().unwrap().summary, "Mine.");
        // paragraphs moved in the document
        c.entries[0].id = "kat-0009".into();
        c.rebase(&mut v);
        assert_eq!(v[0].id, "kat-0009");
    }
}
