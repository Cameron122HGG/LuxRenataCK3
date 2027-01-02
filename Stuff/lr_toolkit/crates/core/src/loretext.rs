//! Lore texts the game shows: finding them, changing them, and keeping the tools that made them in step. Changes wait in
//! drafts/texts.json. Writing changes the line in the mod and the same wording in the tool file it came from, so that the next
//! run of that tool does not bring the old words back.
use crate::{Map, Project, Set, World, history::State, loreedit::Note, parse, project::save, world, write::{self, Bytes, WORKSPACE}};
use rayon::prelude::*;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::{Path, PathBuf}, sync::LazyLock};

const HELPER: &str = include_str!("../assets/lore_texts.py");

/// The project's list of kinds, and where the tools stand.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Look {
    #[serde(default)]
    pub kinds: Vec<Kind>,
    /// Folders of the workspace with the tools that write texts.
    #[serde(default)]
    pub sources: Vec<String>,
    /// Paths in them that hold texts without being their source (reports, old copies).
    #[serde(default)]
    pub skip: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Kind {
    pub name: String,
    /// Where the game shows it.
    #[serde(default)]
    pub seen: String,
    /// Patterns for keys and for files; an empty one fits all.
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub file: String,
    /// A tool that has to know which keys exist (title_line, long or culture): texts of this kind can be added and taken out.
    #[serde(default)]
    pub wired: String,
    /// That tool.
    #[serde(default)]
    pub tool: String,
    /// File for new texts; for culture, the tool's own file.
    #[serde(default)]
    pub home: String,
    /// Only shown when asked for.
    #[serde(default)]
    pub rest: bool,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Text {
    pub key: String,
    pub kind: usize,
    pub file: String,
    pub line: u32,
    /// As it stands in the file, without the quotation marks round it.
    pub raw: String,
    /// What it is about.
    pub label: String,
    /// The same key in another file, which the game does not use.
    pub also: Vec<String>,
    /// Two files define it and neither is the replace folder: nobody can say which the game takes.
    pub unclear: bool,
}

#[derive(Default, Debug)]
pub struct Texts {
    pub kinds: Vec<Kind>,
    pub all: Vec<Text>,
    ix: Map<String, usize>,
    /// Letters the mod's English texts use, with how often: one nobody uses may be missing from the game's font.
    letters: Map<char, usize>,
    longest: Vec<usize>,
    spelling: Vec<(String, String)>,
    /// Patterns of the kinds that can be added to, made once.
    adds: std::sync::OnceLock<Vec<(usize, Regex)>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Edit {
    pub key: String,
    /// Empty: a new text.
    pub was: String,
    /// Empty: the text goes.
    pub now: String,
}

static LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^(\s*([\w.\-']+):\d*\s*")(.*)("\s*(?:#.*)?)$"#).unwrap());

/// Real line breaks for the eye, and back to how the file writes them.
pub fn to_eye(raw: &str) -> String {
    raw.replace("\\n", "\n")
}
pub fn to_file(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\n', "\\n").replace('\t', " ")
}

/// Roughly what the player reads: names and links filled in where that is possible outside the game.
pub fn shown(w: &World, raw: &str) -> String {
    static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]]*)\]").unwrap());
    static NAMED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Get\w+ByKey\(\s*'([\w-]+)'\s*\)").unwrap());
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:Concept|Glossary)\(\s*'[^']*'\s*,\s*'([^']*)'|^Glossary\(\s*'([^']*)'").unwrap());
    static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([\w]+)\|[A-Za-z]+$").unwrap());
    static OTHER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\$([\w.\-']+)(?:\|[^$]*)?\$").unwrap());
    static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#(?:!|[A-Za-z_][\w;:]*\s?)|@[\w]+!").unwrap());
    let mut s = raw.to_string();
    for _ in 0..3 {
        s = OTHER.replace_all(&s, |c: &regex::Captures| w.loc.get(&c[1]).cloned().unwrap_or_else(|| "...".into())).into_owned();
    }
    s = CODE
        .replace_all(&s, |c: &regex::Captures| {
            let t = c[1].trim();
            if t.starts_with("Glossary") {
                return Regex::new(r"'([^']*)'").unwrap().captures(t).map_or("...".into(), |x| x[1].to_string());
            }
            if let Some(x) = WORD.captures(t) {
                return x.get(1).or(x.get(2)).map_or("...", |m| m.as_str()).to_string();
            }
            if let Some(x) = LINK.captures(t) {
                return w.text(&format!("game_concept_{}", &x[1])).unwrap_or_else(|| x[1].replace('_', " "));
            }
            NAMED.captures(t).map_or("...".into(), |x| w.name(&x[1]))
        })
        .into_owned();
    to_eye(&MARK.replace_all(&s, ""))
}

impl Texts {
    pub fn load(w: &World) -> Result<Texts, String> {
        let p = w.project();
        let look = &p.lore_texts;
        if look.kinds.is_empty() {
            return Err("The project names no lore texts (lore_texts.kinds).".into());
        }
        let re = |s: &str| Regex::new(s).map_err(|e| format!("lore_texts: {e}"));
        let pats: Vec<(Regex, Regex)> = look.kinds.iter().map(|k| Ok((re(&k.key)?, re(&k.file)?))).collect::<Result<_, String>>()?;
        let fs = parse::files(&p.mod_path, "localization", "yml");
        let rows: Vec<(Vec<Text>, Map<char, usize>, Vec<(String, bool)>)> = fs
            .into_par_iter()
            .filter(|(r, _)| r.ends_with("_l_english.yml"))
            .map(|(rel, f)| {
                let (mut v, mut l, mut keys) = (Vec::new(), Map::default(), Vec::new());
                let over = rel.split('/').any(|x| x == "replace");
                // which kinds this file can hold at all
                let may: Vec<usize> = (0..pats.len()).filter(|i| pats[*i].1.is_match(&rel)).collect();
                for (i, line) in parse::read(&f).lines().enumerate() {
                    let Some(c) = LINE.captures(line) else { continue };
                    c[3].chars().filter(|c| !c.is_ascii()).for_each(|c| *l.entry(c).or_default() += 1);
                    if over {
                        keys.push((c[2].to_string(), true));
                    }
                    if c[3].trim().is_empty() {
                        continue;
                    }
                    // a text that only points at another one is changed there; titles may get one of their own instead
                    if let Some(k) = may.iter().find(|k| pats[**k].0.is_match(&c[2])).filter(|k| !look.kinds[**k].wired.is_empty() || points(&c[3]).is_none()) {
                        v.push(Text { key: c[2].into(), kind: *k, file: rel.clone(), line: i as u32 + 1, raw: c[3].into(), ..Default::default() });
                    }
                }
                (v, l, keys)
            })
            .collect();
        let mut t = Texts { kinds: look.kinds.clone(), spelling: crate::loreedit::spelling(p), ..Default::default() };
        let over: Set<String> = rows.iter().flat_map(|r| r.2.iter().map(|k| k.0.clone())).collect();
        for (v, l, _) in rows {
            l.into_iter().for_each(|(c, n)| *t.letters.entry(c).or_default() += n);
            for x in v {
                let top = x.file.split('/').any(|y| y == "replace");
                match t.ix.get(&x.key).copied() {
                    None => {
                        t.ix.insert(x.key.clone(), t.all.len());
                        t.all.push(x);
                    }
                    Some(i) if top && !t.all[i].file.split('/').any(|y| y == "replace") => {
                        let old = std::mem::replace(&mut t.all[i], x);
                        t.all[i].also = old.also;
                        t.all[i].also.push(old.file);
                    }
                    Some(i) => {
                        t.all[i].unclear |= top == over.contains(&x.key);
                        t.all[i].also.push(x.file);
                    }
                }
            }
        }
        let labels: Vec<String> = t.all.par_iter().map(|x| label(w, &x.key)).collect();
        t.longest = vec![0; t.kinds.len()];
        for (x, l) in t.all.iter_mut().zip(labels) {
            x.label = l.trim().into();
            if x.label == x.key && x.raw.chars().count() < 60 && !x.raw.contains(['[', '$']) {
                x.label = x.raw.clone(); // a plain name
            }
            t.longest[x.kind] = t.longest[x.kind].max(x.raw.chars().count());
        }
        t.all.sort_by_key(|x| x.kind);
        t.ix = t.all.iter().enumerate().map(|(i, x)| (x.key.clone(), i)).collect();
        Ok(t)
    }
    pub fn get(&self, key: &str) -> Option<&Text> {
        self.ix.get(key).map(|i| &self.all[*i])
    }
    /// The kind a key belongs to or would belong to, if texts of it can be added.
    pub fn wired(&self, key: &str) -> Option<usize> {
        let of = || self.kinds.iter().enumerate().filter(|(_, k)| !k.wired.is_empty()).filter_map(|(i, k)| Some((i, Regex::new(&k.key).ok()?))).collect();
        self.adds.get_or_init(of).iter().find(|(_, r)| r.is_match(key)).map(|x| x.0)
    }
    pub fn kind_of(&self, key: &str) -> Option<usize> {
        self.get(key).map(|t| t.kind).or_else(|| self.wired(key))
    }
    /// Name of what a text is, or would be, about.
    pub fn subject(&self, w: &World, key: &str) -> String {
        self.get(key).map_or_else(|| label(w, key), |t| t.label.clone())
    }
    /// A change from what somebody typed, or an addition.
    pub fn edit(&self, key: &str, typed: &str) -> Edit {
        // the game joins some texts to others: line breaks and spaces at their ends belong to them
        let own = self.wired(key);
        let mut now = to_file(&if own.is_some() { typed.trim().lines().map(str::trim_end).collect::<Vec<_>>().join("\n") } else { typed.to_string() });
        if own.is_some_and(|k| self.kinds[k].wired == "culture") && key.ends_with("_long") {
            // its tool knows paragraphs only
            now = now.split("\\n").map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\\n\\n");
        }
        Edit { key: key.into(), was: self.get(key).map_or(String::new(), |t| t.raw.clone()), now }
    }
    /// What the game would say with the waiting changes.
    pub fn now<'a>(&'a self, edits: &'a [Edit], key: &str) -> &'a str {
        edits.iter().find(|x| x.key == key).map(|x| x.now.as_str()).or_else(|| self.get(key).map(|t| t.raw.as_str())).unwrap_or("")
    }

    pub fn rebase(&self, edits: &mut Vec<Edit>) -> Vec<Note> {
        let mut said = Vec::new();
        for x in edits.iter_mut() {
            let cur = self.get(&x.key).map_or("", |t| t.raw.as_str());
            if cur != x.was {
                if cur != x.now {
                    said.push(Note { id: x.key.clone(), stop: false, text: "Somebody else changed this text since; yours would take its place.".into() });
                }
                x.was = cur.into();
            }
        }
        edits.retain(|x| x.was != x.now);
        said
    }

    pub fn check(&self, w: &World, edits: &[Edit]) -> Vec<Note> {
        static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[[^\]]*\]|\$[^$]*\$|@\w+!").unwrap());
        static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#[A-Za-z_][\w;:]*[ ]").unwrap());
        let mut v = Vec::new();
        for x in edits {
            let mut say = |stop, text: String| v.push(Note { id: x.key.clone(), stop, text });
            let (k, t) = (self.kind_of(&x.key), self.get(&x.key));
            let wired = k.map(|k| self.kinds[k].wired.as_str()).unwrap_or("");
            if t.is_none() || x.now.is_empty() {
                if wired.is_empty() {
                    say(true, if x.now.is_empty() { "This text cannot be taken out: the game would show its key instead.".into() } else { "There is no such text, and the game would not know where to show it.".into() });
                    continue;
                }
                if x.now.is_empty() {
                    let long = x.key.strip_suffix("_short").map(|s| format!("{s}_long"));
                    if wired == "culture" && long.is_some_and(|l| !self.now(edits, &l).is_empty()) {
                        say(true, "The long text needs the short line. Take the long one out first.".into());
                    }
                    continue;
                }
                match about(&x.key, wired) {
                    Some(a) if wired == "title_line" && w.title(&a).is_none() => say(true, format!("There is no title {a}.")),
                    None => say(true, "The key does not say what the text is about.".into()),
                    _ => {}
                }
                if wired == "culture" && x.key.strip_suffix("_long").is_some_and(|s| self.now(edits, &format!("{s}_short")).is_empty()) {
                    say(true, "A long text needs the short line as well.".into());
                }
            }
            if let Some(k) = points(&x.was) {
                say(false, format!("Until now it only repeated the text {k}; that one stays as it is."));
            }
            if let Some(t) = t.filter(|t| t.unclear) {
                say(true, format!("The key stands in {} and in {}; only one of them counts. Take one out first.", t.file, t.also.join(", ")));
            }
            let n = &x.now;
            if n.trim().is_empty() {
                say(true, "It is empty.".into());
                continue;
            }
            if n.replace("\\\"", "").contains('"') {
                say(wired == "culture", "The sign \" is the end of a text for some tools. ' is safer.".into());
            }
            if n.matches('[').count() != n.matches(']').count() {
                say(true, "A bracket [ or ] stands alone.".into());
            }
            if !n.matches('$').count().is_multiple_of(2) {
                say(true, "A $ stands alone.".into());
            }
            if n.contains("\\n") && (wired == "title_line" || wired == "culture" && x.key.ends_with("_short")) {
                say(true, "This is a single line; it cannot have a line break.".into());
            }
            if wired == "culture" && n.contains(['[', '$', '#']) {
                say(true, "The tool for culture lore takes plain words only, without [ $ or #.".into());
            }
            if TAG.find_iter(n).count() != n.matches("#!").count() && TAG.find_iter(&x.was).count() == x.was.matches("#!").count() {
                say(false, "Not every # mark is closed with #!.".into());
            }
            let codes = |s: &str| CODE.find_iter(s).map(|m| m.as_str().to_string()).collect::<Set<_>>();
            let (a, b) = (codes(&x.was), codes(n));
            let (mut gone, mut new): (Vec<_>, Vec<_>) = (a.difference(&b).cloned().collect(), b.difference(&a).cloned().collect());
            gone.sort();
            new.sort();
            for g in gone.into_iter().filter(|_| points(&x.was).is_none()) {
                say(false, format!("{g} is no longer in it."));
            }
            for g in new {
                let k = g.trim_matches('$').split('|').next().unwrap_or("").to_string();
                if g.starts_with('$') && !w.loc.contains_key(&k) {
                    say(false, format!("{g}: the mod has no such key; the base game may."));
                } else if g.starts_with('[') {
                    say(false, format!("{g} is new: whether it works shows only in the game or with ck3-tiger."));
                }
            }
            // a translated quotation with its author keeps its own spelling
            if !quote(n) {
                let plain = CODE.replace_all(n, " ").replace("\\n", " ").to_lowercase();
                let words: Set<&str> = plain.split(|c: char| !c.is_alphanumeric()).collect();
                for (a, b) in self.spelling.iter().filter(|s| words.contains(s.0.as_str())) {
                    say(false, format!("'{a}' is the American spelling; we write '{b}'."));
                }
            }
            let odd: String = n.chars().filter(|c| !c.is_ascii() && self.letters.get(c).is_none_or(|n| *n < 2) && !x.was.contains(*c)).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
            if !odd.is_empty() {
                say(false, format!("No other text of the mod uses {odd}; the game's font may lack it."));
            }
            let len = n.chars().count();
            if let Some(k) = k.filter(|k| len > self.longest[*k].max(60) && len > x.was.chars().count()) {
                say(false, format!("It has {len} letters; the longest of its kind has {}. Look in the game whether it fits.", self.longest[k]));
            }
            if wired == "title_line" && n.contains(" -") && !quote(n) {
                say(false, "' -' stands before the author of a quotation. Write a sentence of our own without it.".into());
            }
            if let Some(t) = t.filter(|t| !t.also.is_empty() && !t.unclear) {
                say(false, format!("{} is the one the game uses; the text in {} stays as it is.", t.file, t.also.join(", ")));
            }
        }
        v.sort_by_key(|n| !n.stop);
        v
    }

    /// Titles, faiths and cultures that matter at a date and have no text of a kind yet: key of the missing text, name, why.
    pub fn missing(&self, w: &World, s: &State, kind: usize) -> Vec<(String, String, String)> {
        let has = |k: &str| self.ix.contains_key(k);
        let mut v: Vec<(usize, String, String, String)> = Vec::new();
        match self.kinds[kind].wired.as_str() {
            c @ ("title_line" | "long") => {
                let suffix = if c == "long" { "_lore_long" } else { "_lore" };
                let from = if c == "long" { 5 } else { 4 };
                let realms = s.realms(w);
                for (i, t) in w.titles.iter().enumerate().filter(|(_, t)| world::tier(&t.key) >= from) {
                    if let Some(h) = s.holder[i].filter(|_| !has(&format!("{}{suffix}", t.key)) && !w.project().is_retired(&t.key)) {
                        let n = realms[h as usize].len();
                        v.push((n, format!("{}{suffix}", t.key), w.name(&t.key), format!("held by {}, {n} counties", w.person_name(&s.who[h as usize]))));
                    }
                }
            }
            "culture" => {
                static OF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?ms)^(\w+)\s*=\s*\{.*?^\s*heritage\s*=\s*(\w+)").unwrap());
                let of: Map<String, String> = parse::files(&w.project().mod_path, "common/culture/cultures", "txt").iter().flat_map(|f| { let t = parse::read(&f.1); OF.captures_iter(&t).map(|c| (c[1].to_string(), c[2].to_string())).collect::<Vec<_>>() }).collect();
                let mut m: Map<String, usize> = Map::default();
                w.counties().into_iter().for_each(|c| *m.entry(w.county_people(c, s.date).0).or_default() += 1);
                v.extend(m.into_iter().filter(|(k, _)| !k.is_empty() && !has(&format!("LR_lore_{k}_short"))).map(|(k, n)| (n, format!("LR_lore_{k}_short"), w.name(&k), format!("{n} counties{}", of.get(&k).filter(|h| has(&format!("LR_lore_{h}_short"))).map_or(String::new(), |h| format!("; shows the text of {}", w.text(&format!("{h}_name")).unwrap_or_else(|| w.name(h)))))))); 
            }
            _ => {}
        }
        v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        v.into_iter().map(|x| (x.1, x.2, x.3)).collect()
    }
}

/// The key a text only points at: "$other_key$".
pub fn points(raw: &str) -> Option<&str> {
    raw.trim().strip_prefix('$')?.strip_suffix('$').filter(|k| !k.contains('$'))
}

/// A quotation with its author: "... -Herodotus", as tools/title_lore reads it.
fn quote(s: &str) -> bool {
    static BY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" -[^\W\d_]").unwrap());
    BY.is_match(s)
}

/// Title, faith or culture a key of an addable kind is about.
pub fn about(key: &str, wired: &str) -> Option<String> {
    match wired {
        "title_line" => key.strip_suffix("_lore"),
        "long" => key.strip_suffix("_lore_long"),
        "culture" => key.strip_prefix("LR_lore_").and_then(|k| k.strip_suffix("_short").or(k.strip_suffix("_long"))),
        _ => None,
    }
    .map(String::from)
}

/// A name for what the text is about, from its key.
fn label(w: &World, key: &str) -> String {
    if let Some(k) = about(key, "culture") {
        return w.text(&k).or_else(|| w.text(&format!("{k}_name"))).unwrap_or_else(|| k.strip_prefix("heritage_").map_or(k.clone(), |h| format!("{} heritage", world::cap(h))));
    }
    let mut k = key;
    for s in ["_lore_long", "_lore", "_obscured_desc", "_desc_long", "_desc", ".desc", "_description", "_intro", "_story", "_TEXT", "_short", "_long", "_flavor"] {
        if let Some(x) = k.strip_suffix(s) {
            k = x;
            break;
        }
    }
    if w.person(k).is_some() {
        return w.person_name(k);
    }
    let all = [k.to_string(), format!("{k}_name"), format!("{k}.t"), format!("{k}.title"), format!("trait_{k}"), format!("{k}_TITLE"), format!("{k}_rite"), format!("{k}_faith"), k.trim_end_matches("_rite").into(), k.trim_end_matches("_faith").into()];
    all.iter().filter(|x| *x != key).find_map(|x| w.text(x)).filter(|t| !t.trim().is_empty() && t.chars().count() < 90).unwrap_or_else(|| key.to_string())
}

// ---------- drafts

fn drafts(p: &Project) -> PathBuf {
    p.home.join("drafts/texts.json")
}
pub fn load_drafts(p: &Project) -> Result<Vec<Edit>, String> {
    match std::fs::read(drafts(p)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        r => r.map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string())).map_err(|e| format!("drafts/texts.json: {e}")),
    }
}
pub fn save_drafts(p: &Project, v: &[Edit]) -> Result<(), String> {
    let f = drafts(p);
    if v.is_empty() {
        return if f.is_file() { std::fs::remove_file(&f).map_err(|e| format!("{}: {e}", f.display())) } else { Ok(()) };
    }
    save(&f, &serde_json::to_string_pretty(v).map_err(|e| e.to_string())?)
}
pub fn keep(v: &mut Vec<Edit>, x: Edit) {
    let i = v.iter().position(|y| y.key == x.key);
    match (i, x.was == x.now) {
        (Some(i), true) => drop(v.remove(i)),
        (Some(i), false) => v[i] = x,
        (None, false) => v.push(x),
        _ => {}
    }
}

// ---------- building and writing

#[derive(Clone, Debug)]
pub struct Built {
    pub files: Vec<Bytes>,
    pub notes: Vec<Note>,
    edits: Vec<Edit>,
}

/// Exchanges, adds or takes out one line of a localization file.
fn set_line(t: &mut String, key: &str, was: &str, now: &str) -> Result<(), String> {
    let nl = if t.contains("\r\n") { "\r\n" } else { "\n" };
    let mut at = 0;
    let mut hit = Vec::new();
    for l in t.split_inclusive('\n') {
        let bare = l.trim_end_matches(['\r', '\n']);
        if let Some(c) = LINE.captures(bare.trim_start_matches('\u{feff}')).filter(|c| &c[2] == key) {
            let skip = bare.len() - bare.trim_start_matches('\u{feff}').len();
            let m = c.get(3).unwrap();
            hit.push((at, at + l.len(), at + skip + m.start(), at + skip + m.end()));
        }
        at += l.len();
    }
    match (&hit[..], was.is_empty(), now.is_empty()) {
        ([], true, false) => {
            // before the lines another tool lays anew at the end
            if !t.ends_with('\n') {
                t.push_str(nl);
            }
            let i = t.find(" # set kingdoms BEGIN").unwrap_or(t.len());
            t.insert_str(i, &format!(" {key}: \"{now}\"{nl}"));
            Ok(())
        }
        ([h], false, _) if t[h.2..h.3] == *was => {
            if now.is_empty() { t.replace_range(h.0..h.1, "") } else { t.replace_range(h.2..h.3, now) }
            Ok(())
        }
        ([_, _, ..], ..) => Err(format!("{key} stands twice in the same file")),
        _ => Err(format!("{key} is not what it was a moment ago")),
    }
}

/// A block of culture_lore.txt: the short line, then one paragraph a line.
fn set_culture(t: &str, key: &str, now: &str) -> Result<String, String> {
    let (k, short) = key.strip_prefix("LR_lore_").and_then(|k| k.strip_suffix("_short").map(|k| (k, true)).or(k.strip_suffix("_long").map(|k| (k, false)))).ok_or("no culture")?;
    let crlf = t.contains("\r\n");
    let t = t.replace("\r\n", "\n");
    let head = format!("[{k}]\n");
    let now: Vec<&str> = now.split("\\n").map(str::trim).filter(|s| !s.is_empty()).collect();
    let out = match t.find(&format!("\n{head}")).map(|i| i + 1).or_else(|| t.starts_with(&head).then_some(0)) {
        None if now.is_empty() => t,
        None => format!("{}\n\n{head}{}\n", t.trim_end(), now.join("\n")),
        Some(a) => {
            let b = a + head.len();
            let z = t[b..].find("\n[").map_or(t.len(), |i| b + i + 1);
            let old: Vec<&str> = t[b..z].trim().split('\n').map(str::trim).filter(|s| !s.is_empty()).collect();
            let rest = if z == t.len() { "\n" } else { "\n\n" };
            let new: Vec<&str> = if short { now.iter().copied().chain(old.iter().skip(1).copied()).collect() } else { old.iter().take(1).copied().chain(now).collect() };
            if new.is_empty() { format!("{}{}", &t[..a], &t[z..]) } else { format!("{}{}{rest}{}", &t[..b], new.join("\n"), &t[z..]) }
        }
    };
    Ok(if crlf { out.replace('\n', "\r\n") } else { out })
}

fn forms(t: &str) -> Vec<String> {
    let (n, a) = (t.replace("\\n", "\n"), t.replace("\\n", "\\\\n"));
    let j = |s: &str| json!(s).to_string().trim_matches('"').to_string();
    let esc = |s: String| s.chars().map(|c| if c.is_ascii() { c.to_string() } else { c.encode_utf16(&mut [0; 2]).iter().map(|u| format!("\\u{u:04x}")).collect() }).collect::<String>();
    let mut v = vec![t.to_string(), t.replace('\'', "\\'"), a.replace('\'', "\\'"), t.replace('"', "\\\""), a.replace('"', "\\\""), j(t), j(&n), esc(j(t)), esc(j(&n)), n.replace("\n\n", "\n"), a];
    v.sort();
    v.dedup();
    v
}

/// Works out every file that changes. Takes a few seconds.
pub fn build(w: &World, texts: &Texts, edits: &[Edit]) -> Result<Built, String> {
    let p = w.project();
    let mut edits: Vec<Edit> = edits.to_vec();
    let mut notes = texts.rebase(&mut edits);
    notes.extend(texts.check(w, &edits));
    if let Some(n) = notes.iter().find(|n| n.stop) {
        return Err(format!("{}: {}", n.id, n.text));
    }
    if edits.is_empty() {
        return Err("Nothing waits.".into());
    }
    let mut files: BTreeMap<String, Bytes> = BTreeMap::new();
    let text = |f: &Bytes| String::from_utf8(f.after.clone()).map_err(|_| format!("{} is no text", f.path));
    let open = |path: &str| -> Result<Bytes, String> {
        let b = Bytes::new(p, path.into(), vec![])?;
        Ok(Bytes { after: b.before.clone().unwrap_or_default(), ..b })
    };
    let kind = |x: &Edit| &texts.kinds[texts.kind_of(&x.key).unwrap()];
    for x in edits.iter().filter(|x| kind(x).wired != "culture") {
        let f = texts.get(&x.key).map_or(kind(x).home.clone(), |t| t.file.clone());
        let b = match files.entry(f.clone()) { std::collections::btree_map::Entry::Occupied(e) => e.into_mut(), std::collections::btree_map::Entry::Vacant(e) => e.insert(open(&f)?) };
        let mut t = text(b)?;
        set_line(&mut t, &x.key, &x.was, &x.now).map_err(|e| format!("{f}: {e}"))?;
        b.after = t.into_bytes();
    }

    let stage = Stage::new()?;
    let put = |n: &str, b: &[u8]| std::fs::write(stage.0.join(n), b).map_err(|e| format!("{n}: {e}"));
    // texts of a tool that has to know which ones there are
    let mut wired = Vec::new();
    for (i, k) in texts.kinds.iter().enumerate().filter(|(_, k)| !k.wired.is_empty() && edits.iter().any(|x| kind(x).name == k.name)) {
        let tool = p.data(&k.tool).to_string_lossy().into_owned();
        if k.wired == "culture" {
            let path = format!("{WORKSPACE}{}", k.home);
            let mut b = open(&path)?;
            let mut t = text(&b)?;
            // the first line of a block is the short text: taking out goes from below, adding from above
            let mut mine: Vec<&Edit> = edits.iter().filter(|x| kind(x).name == k.name).collect();
            mine.sort_by_key(|x| (!x.now.is_empty(), x.now.is_empty() == x.key.ends_with("_short")));
            for x in mine {
                t = set_culture(&t, &x.key, &x.now)?;
            }
            b.after = t.into_bytes();
            let here = format!("here_{i}");
            std::fs::create_dir(stage.0.join(&here)).map_err(|e| e.to_string())?;
            put(&format!("{here}/{}", k.home.rsplit('/').next().unwrap()), &b.after)?;
            files.insert(path, b);
            wired.push(json!({ "kind": "culture", "tool": tool, "here": here }));
        } else {
            let n = format!("text_{i}.yml");
            put(&n, &files.get(&k.home).map_or_else(|| open(&k.home).map(|b| b.after), |b| Ok(b.after.clone()))?)?;
            wired.push(json!({ "kind": k.wired, "tool": tool, "text": n }));
        }
    }

    // the same words in the tools
    let (found, writers) = sources(p, texts, &edits, &mut notes)?;
    let mut echo = Vec::new();
    for (i, (path, xs)) in found.iter().enumerate() {
        let n = format!("echo_{i}");
        let rel = format!("{WORKSPACE}{path}");
        let b = files.get(&rel).map_or_else(|| open(&rel), |b| Ok(b.clone()))?;
        put(&n, &b.after)?;
        files.insert(rel.clone(), b);
        let ext = Path::new(path).extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
        echo.push(json!({ "path": rel, "file": n, "kind": ext, "texts": xs.iter().map(|i| [&edits[*i].was, &edits[*i].now]).collect::<Vec<_>>() }));
    }

    put("job.json", json!({ "mod": p.mod_path, "echo": echo, "wired": wired }).to_string().as_bytes())?;
    put("helper.py", HELPER.as_bytes())?;
    let o = parse::quiet("python").arg(stage.0.join("helper.py")).arg(&stage.0).envs([("PYTHONUTF8", "1"), ("PYTHONDONTWRITEBYTECODE", "1")]).output().map_err(|x| format!("python: {x}"))?;
    if !o.status.success() {
        return Err(format!("The tools of the lore texts failed: {}", String::from_utf8_lossy(&o.stderr).trim().lines().last().unwrap_or("they said nothing")));
    }
    let read = |n: &str| std::fs::read(stage.0.join(n)).map_err(|e| format!("{n}: {e}"));
    let out: Value = serde_json::from_slice(&read("out.json")?).map_err(|e| e.to_string())?;
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    for l in out["said"].as_array().into_iter().flatten().map(s) {
        // what the tool skips because of these changes stops the writing; old leftovers do not
        let mine = edits.iter().find(|x| about(&x.key, &kind(x).wired).is_some_and(|a| l.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-')).any(|y| y == a || y == x.key)));
        if l.starts_with("STOP") || mine.is_some() {
            return Err(format!("{}: {l}", mine.map_or("the tool", |x| &x.key)));
        }
    }
    let mut done: Set<String> = Set::default();
    for e in out["echo"].as_array().into_iter().flatten() {
        let (path, left) = (s(&e["path"]), e["left"].as_array().cloned().unwrap_or_default());
        files.get_mut(&path).unwrap().after = read(&s(&e["file"]))?;
        for x in found[path.trim_start_matches(WORKSPACE)].iter().map(|i| &edits[*i]) {
            if left.contains(&json!(x.was)) {
                notes.push(Note { id: x.key.clone(), stop: false, text: format!("{} holds these words too, but they could not be changed there safely. Change them by hand, or its next run brings them back.", path.trim_start_matches(WORKSPACE)) });
            } else {
                done.insert(x.key.clone());
            }
        }
    }
    for x in edits.iter().filter(|x| !x.was.is_empty() && !done.contains(&x.key) && kind(x).wired != "culture" && points(&x.was).is_none()) {
        if let Some(t) = writers.get(&x.key).filter(|t| !t.is_empty() && !found.iter().any(|f| f.1.iter().any(|i| edits[*i].key == x.key))) {
            notes.push(Note { id: x.key.clone(), stop: false, text: format!("The words were found in no tool, but {} works on this file. If it is run again, look whether the text is still yours.", if t.len() > 3 { format!("{} or one of {} others", t[0], t.len() - 1) } else { t.join(" or ") }) });
        }
    }
    for (path, f) in out["made"].as_object().into_iter().flatten() {
        let b = open(path)?;
        files.insert(path.clone(), Bytes { after: read(&s(f))?, ..b });
    }
    // culture lore comes whole from its tool: nothing but these texts may differ
    for (path, b) in files.iter().filter(|(p, _)| p.ends_with("_l_english.yml")) {
        let read = |b: &[u8]| {
            let mut m: BTreeMap<String, String> = BTreeMap::new();
            world::loc_lines(&String::from_utf8_lossy(b), |k, t| drop(m.insert(k.into(), t.into())));
            m
        };
        let (a, z) = (read(b.before.as_deref().unwrap_or_default()), read(&b.after));
        for k in a.keys().chain(z.keys()).collect::<std::collections::BTreeSet<_>>() {
            let (x, y) = (a.get(k).map_or("", |s| s), z.get(k).map_or("", |s| s));
            match edits.iter().find(|e| e.key == *k) {
                Some(e) if e.now == y => {}
                None if x == y => {}
                Some(_) => return Err(format!("{path}: {k} would not read as asked. Nothing was written.")),
                None => return Err(format!("{path}: {k} would change too, because its tool holds other words than the mod. Bring them in step first.")),
            }
        }
    }
    let mut files: Vec<Bytes> = files.into_values().filter(|f| f.before.as_ref() != Some(&f.after)).collect();
    files.sort_by_key(|f| f.path.starts_with(WORKSPACE));
    notes.sort_by(|a, b| a.id.cmp(&b.id));
    notes.dedup();
    Ok(Built { files, notes, edits })
}

struct Stage(PathBuf);
impl Stage {
    fn new() -> Result<Stage, String> {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let s = std::env::temp_dir().join(format!("lr_texts_{}_{t}", std::process::id()));
        std::fs::create_dir(&s).map_err(|e| format!("{}: {e}", s.display()))?;
        Ok(Stage(s))
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

type Found = (BTreeMap<String, Vec<usize>>, Map<String, Vec<String>>);

/// Tool files that hold the old words of a text, and tools that name its file.
fn sources(p: &Project, texts: &Texts, edits: &[Edit], notes: &mut Vec<Note>) -> Result<Found, String> {
    let l = &p.lore_texts;
    let mut same: Map<&str, usize> = Map::default();
    texts.all.iter().for_each(|t| *same.entry(t.raw.as_str()).or_default() += 1);
    let mut want = Vec::new();
    for (i, x) in edits.iter().enumerate().filter(|(_, x)| !x.was.is_empty() && !x.now.is_empty() && texts.kinds[texts.kind_of(&x.key).unwrap()].wired != "culture") {
        let mine = edits.iter().filter(|y| y.was == x.was && y.now == x.now).count();
        if points(&x.was).is_some() {
            continue;
        } else if x.was.chars().count() < 25 {
            notes.push(Note { id: x.key.clone(), stop: false, text: "Too short to be looked for in the tools: if a tool writes this file, change it there too.".into() });
        } else if same.get(x.was.as_str()).is_some_and(|n| *n > mine) {
            notes.push(Note { id: x.key.clone(), stop: false, text: "Other keys have the very same words, so the tools were left alone.".into() });
        } else {
            want.push((i, forms(&x.was)));
        }
    }
    let skip = Regex::new(if l.skip.is_empty() { "^$" } else { &l.skip }).map_err(|e| format!("lore_texts.skip: {e}"))?;
    let o = parse::quiet("git").arg("-C").arg(&p.workspace).args(["ls-files", "-z", "-co", "--exclude-standard"]).args(&l.sources).output().map_err(|e| format!("git: {e}"))?;
    let mut fs: Vec<String> = String::from_utf8_lossy(&o.stdout).split('\0').map(String::from).collect();
    if !o.status.success() {
        // a workspace that is no repository
        fs = l.sources.iter().flat_map(|s| ["py", "json", "txt", "yml"].into_iter().flat_map(|e| parse::files(&p.workspace, s, e)).collect::<Vec<_>>()).map(|f| f.0).collect();
    }
    fs.sort();
    fs.dedup();
    let names: Map<&str, &str> = edits.iter().filter_map(|x| Some((x.key.as_str(), texts.get(&x.key)?.file.rsplit('/').next()?))).collect();
    let hits: Vec<(String, Vec<usize>, Vec<String>)> = fs
        .into_par_iter()
        .filter(|f| [".py", ".json", ".txt", ".yml"].iter().any(|e| f.ends_with(e)) && !skip.is_match(f))
        .filter_map(|f| {
            let at = p.workspace.join(&f);
            if std::fs::metadata(&at).ok()?.len() > 3_000_000 {
                return None;
            }
            let t = String::from_utf8(std::fs::read(at).ok()?).ok()?.replace("\r\n", "\n");
            let v: Vec<usize> = want.iter().filter(|(_, fs)| fs.iter().any(|x| t.contains(x.as_str()))).map(|x| x.0).collect();
            let n: Vec<String> = if f.ends_with(".py") { names.iter().filter(|(_, n)| t.contains(**n)).map(|(k, _)| k.to_string()).collect() } else { vec![] };
            (!v.is_empty() || !n.is_empty()).then_some((f, v, n))
        })
        .collect();
    let (mut found, mut writers) = (BTreeMap::new(), Map::<String, Vec<String>>::default());
    for (f, v, n) in hits {
        n.into_iter().for_each(|k| writers.entry(k).or_default().push(f.clone()));
        if !v.is_empty() {
            found.insert(f, v);
        }
    }
    Ok((found, writers))
}

pub fn apply(p: &Project, b: &Built) -> Result<write::Record, String> {
    let n = b.edits.len();
    let what = format!("Lore texts: {}{}", b.edits.iter().map(|x| x.key.as_str()).take(8).collect::<Vec<_>>().join(", "), if n > 8 { " ..." } else { "" });
    let r = write::put(p, b.files.clone(), &what)?;
    let mut left = load_drafts(p)?;
    left.retain(|x| !b.edits.iter().any(|y| y.key == x.key && y.now == x.now));
    save_drafts(p, &left)?;
    Ok(r)
}

/// Words of both texts with a mark: ' ' in both, '-' only before, '+' only after.
pub fn words(a: &str, b: &str) -> Vec<(char, String)> {
    let mut v: Vec<(char, String)> = Vec::new();
    for c in similar::TextDiff::from_words(a, b).iter_all_changes() {
        let m = match c.tag() { similar::ChangeTag::Equal => ' ', similar::ChangeTag::Delete => '-', similar::ChangeTag::Insert => '+' };
        match v.last_mut() {
            Some(x) if x.0 == m => x.1 += c.value(),
            _ => v.push((m, c.value().into())),
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_of_a_file() {
        let t = "\u{feff}l_english:\r\n a_lore: \"One 'x' \\\"y\\\"\" # note\r\n b_lore:0 \"Two\"\r\n # set kingdoms BEGIN\r\n c_lore: \"Three\"\r\n";
        let mut s = t.to_string();
        set_line(&mut s, "a_lore", "One 'x' \\\"y\\\"", "Öne").unwrap();
        assert!(s.contains(" a_lore: \"Öne\" # note\r\n b_lore"));
        set_line(&mut s, "a_lore", "Öne", "One 'x' \\\"y\\\"").unwrap();
        assert_eq!(s, t);
        set_line(&mut s, "d_lore", "", "Four").unwrap();
        assert!(s.contains("\"Two\"\r\n d_lore: \"Four\"\r\n # set"));
        set_line(&mut s, "d_lore", "Four", "").unwrap();
        assert_eq!(s, t);
        assert!(set_line(&mut s, "b_lore", "Other", "x").is_err() && set_line(&mut s, "z_lore", "x", "y").is_err());
        let mut e = "l_english:\n a: \"x\"".to_string();
        set_line(&mut e, "b", "", "y").unwrap();
        assert_eq!(e, "l_english:\n a: \"x\"\n b: \"y\"\n");
    }
    #[test]
    fn culture_blocks() {
        let t = "# note\n\n[a]\nShort a.\nLong 1.\nLong 2.\n\n[b]\nShort b.\n";
        let x = set_culture(t, "LR_lore_b_long", "P1.\\n\\nP2.").unwrap();
        assert!(x.ends_with("[b]\nShort b.\nP1.\nP2.\n"));
        assert_eq!(set_culture(&x, "LR_lore_b_long", "").unwrap(), t);
        assert!(set_culture(t, "LR_lore_a_short", "New.").unwrap().contains("[a]\nNew.\nLong 1.\nLong 2.\n\n[b]"));
        let y = set_culture(t, "LR_lore_c_short", "C.").unwrap();
        assert!(y.ends_with("Short b.\n\n[c]\nC.\n"));
        let t2 = t.replace('\n', "\r\n");
        assert_eq!(set_culture(&set_culture(&t2, "LR_lore_a_long", "Q.").unwrap(), "LR_lore_a_long", "Long 1.\\n\\nLong 2.").unwrap(), t2);
    }
    #[test]
    fn eyes_and_files() {
        let t = Texts { kinds: vec![Kind { key: "_lore$".into(), wired: "title_line".into(), ..Default::default() }], ..Default::default() };
        assert_eq!(t.edit("k_x_lore", "  One.  \n\nTwo.\n").now, "One.\\n\\nTwo.");
        let raw = "\\n\\nEver since. ";
        assert_eq!(t.edit("event.1.desc", &to_eye(raw)).now, raw);
        assert_eq!(to_eye("One.\\n\\nTwo."), "One.\n\nTwo.");
        assert!(quote("He came. -Livy") && !quote("well-known - 12"));
        assert_eq!(words("a b c", "a x c").iter().map(|w| w.0).collect::<String>(), " -+ ");
        assert!(forms("It's é\\n\\nB").contains(&"It's \\u00e9\\\\n\\\\nB".to_string()));
    }
}
