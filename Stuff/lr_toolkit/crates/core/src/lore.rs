//! The lore timeline: reading it, finding what the mod does not tell yet, and dates that would make a bookmark.
use crate::{Date, Map, World, history::State};
use rayon::prelude::*;
use serde::Serialize;

#[derive(Serialize, Clone, Debug, Default)]
pub struct Entry {
    pub id: String,
    pub year: i32,
    pub label: String,
    pub title: String,
    pub summary: String,
    pub source: String,
    pub section: String,
    pub regions: Vec<String>,
    pub era: String,
    /// Nothing in the mod was found to tell it.
    pub untold: bool,
    pub tags: Vec<String>,
    /// Real year, BC negative.
    pub real: i32,
    /// Whole wording of the document; empty for entries added beside the documents.
    pub text: String,
    pub original: Option<Original>,
    pub replaces: Vec<String>,
    /// The list of replaced entries was made by hand, not guessed.
    pub decided: bool,
    pub replaced_by: Vec<String>,
    /// Why it no longer counts.
    pub aside: String,
    pub draft: bool,
    pub by_hand: Vec<[String; 2]>,
    pub not: Vec<[String; 2]>,
    pub found: Vec<Found>,
}

impl Entry {
    /// Set aside by hand, or replaced by another entry.
    pub fn out(&self) -> bool {
        !self.aside.is_empty() || !self.replaced_by.is_empty()
    }
}

/// What the document makes of an entry that was changed by hand.
#[derive(Serialize, Clone, Debug, Default)]
pub struct Original {
    pub year: i32,
    pub title: String,
    pub summary: String,
    pub regions: Vec<String>,
}

/// A place in the mod that tells an entry, and how it was found.
#[derive(Serialize, Clone, Debug, Default)]
pub struct Found {
    pub kind: String,
    pub key: String,
    pub label: String,
    pub file: String,
    pub line: u32,
    pub how: String,
    pub terms: Vec<String>,
    /// Keys of the texts that say it.
    pub texts: Vec<String>,
}

pub fn load(w: &World) -> Result<Vec<Entry>, String> {
    let p = w.project();
    let f = p.data(&p.lore);
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&f).map_err(|e| format!("{}: {e}", f.display()))?).map_err(|e| e.to_string())?;
    Ok(read(&v))
}

pub fn read(v: &serde_json::Value) -> Vec<Entry> {
    let s = |x: &serde_json::Value| x.as_str().unwrap_or("").to_string();
    let all = |x: &serde_json::Value| -> Vec<String> { x.as_array().into_iter().flatten().map(s).collect() };
    let pairs = |x: &serde_json::Value| -> Vec<[String; 2]> { x.as_array().into_iter().flatten().map(|t| [s(&t["type"]), s(&t["key"])]).collect() };
    let mut out: Vec<Entry> = v["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| Entry {
            id: s(&e["id"]),
            year: e["lr_year"].as_i64().unwrap_or(0) as i32,
            label: s(&e["real_label"]),
            title: s(&e["title"]),
            summary: s(&e["summary"]),
            source: s(&e["source"]["doc"]),
            section: s(&e["source"]["section"]),
            regions: all(&e["region"]),
            era: s(&e["era"]),
            untold: e["untold"].as_bool().unwrap_or(false) && e["aside"].is_null() && e["replaced_by"].is_null(),
            real: e["real_year"].as_i64().unwrap_or(0) as i32,
            text: s(&e["text"]),
            original: e["original"].is_object().then(|| {
                let o = &e["original"];
                Original { year: o["real_year"].as_i64().unwrap_or(0) as i32, title: s(&o["title"]), summary: s(&o["summary"]), regions: all(&o["region"]) }
            }),
            replaces: all(&e["replaces"]),
            decided: e["decided"].as_bool().unwrap_or(false),
            replaced_by: all(&e["replaced_by"]),
            aside: s(&e["aside"]),
            draft: e["draft"].as_bool().unwrap_or(false),
            by_hand: pairs(&e["by_hand"]),
            not: pairs(&e["not"]),
            found: e["tags"].as_array().into_iter().flatten().map(|t| Found { kind: s(&t["type"]), key: s(&t["key"]), label: s(&t["label"]), file: s(&t["file"]), line: t["line"].as_u64().unwrap_or(0) as u32, how: s(&t["match"]), terms: all(&t["terms"]), texts: t["loc_keys"].as_array().into_iter().flatten().map(|l| s(&l["key"])).collect() }).collect(),
            tags: e["tags"].as_array().into_iter().flatten().map(|t| format!("{} {}", s(&t["type"]), s(&t["key"]))).collect(),
        })
        .collect();
    out.sort_by_key(|e| e.year);
    out
}

/// The revised lore goes before the inherited one.
pub fn weight(source: &str) -> f32 {
    if source.starts_with("kat") { 1. } else { 1.5 }
}

#[derive(Serialize, Clone, Debug)]
pub struct Idea {
    pub date: String,
    pub label: String,
    pub score: f32,
    pub why: String,
    /// Counties with a holder then, and how many of those holders are made-up lords.
    pub held: usize,
    pub counties: usize,
    pub made_up: usize,
    pub events: Vec<Entry>,
    /// The largest realms at that date: ruler, title, counties.
    pub realms: Vec<(String, String, usize)>,
}

/// Dates where the lore is busy, the map is filled in and no bookmark stands yet.
pub fn bookmark_ideas(w: &World, lore: &[Entry], want: usize) -> Vec<Idea> {
    let lore: Vec<Entry> = lore.iter().filter(|e| !e.out()).cloned().collect();
    let p = w.project();
    let taken: Vec<i32> = p.starts.iter().map(|s| s.date().0).chain(w.bookmarks.iter().map(|b| b.date.0)).collect();
    let (Some(a), Some(z)) = (lore.first().map(|e| e.year), p.starts.iter().map(|s| s.date().0).max()) else { return vec![] };
    let mut c: Vec<(f32, i32)> = (a..=z)
        .filter(|y| lore.iter().any(|e| e.year == *y))
        .map(|y| {
            // a start is about what has just happened and what is about to
            let near = lore.iter().filter(|e| (y - 12..=y + 15).contains(&e.year));
            let mut lands: Map<&str, ()> = Map::default();
            let mut s = 0.;
            for e in near {
                s += weight(&e.source) / (1. + (e.year - y).abs() as f32 / 6.);
                for r in &e.regions {
                    lands.insert(r, ());
                }
            }
            s *= 1. + lands.len() as f32 * 0.08;
            let d = taken.iter().map(|t| (t - y).abs()).min().unwrap_or(999);
            (s * (d as f32 / 25.).min(1.), y)
        })
        .collect();
    c.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut pick: Vec<(f32, i32)> = Vec::new();
    for x in c {
        if pick.len() < want * 2 && pick.iter().all(|q| (q.1 - x.1).abs() > 25) {
            pick.push(x);
        }
    }
    let n = w.counties();
    let mut out: Vec<Idea> = pick
        .into_par_iter()
        .map(|(s, y)| {
            let d = Date(y, 1, 1);
            let st = State::at(w, d);
            let held: Vec<&str> = n.iter().filter_map(|c| st.holder[*c as usize]).map(|h| st.who[h as usize].as_str()).collect();
            let made = held.iter().filter(|h| w.person(h).is_none_or(|q| p.is_filler(&w.files[q.file as usize]))).count();
            let full = held.len() as f32 / n.len().max(1) as f32;
            let real = 1. - made as f32 / held.len().max(1) as f32;
            let events: Vec<Entry> = lore.iter().filter(|e| (y - 12..=y + 15).contains(&e.year)).cloned().collect();
            let near = taken.iter().min_by_key(|t| (*t - y).abs()).map(|t| p.calendar.label(*t)).unwrap_or_default();
            Idea {
                date: d.to_string(),
                label: p.calendar.label(y),
                score: s * (0.4 + 0.4 * full + 0.2 * real),
                why: format!("{} lore entries from 12 years before to 15 after; nearest existing start {near}", events.len()),
                held: held.len(),
                counties: n.len(),
                made_up: made,
                events,
                realms: biggest(w, &st, 6),
            }
        })
        .collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out.truncate(want);
    out
}

/// Sovereigns by counties, vassals included.
pub fn biggest(w: &World, s: &State, n: usize) -> Vec<(String, String, usize)> {
    let mut v: Vec<_> = s.realms(w).into_iter().enumerate().filter(|(i, r)| !r.is_empty() && s.liege_of(*i as u32).is_none()).map(|(i, r)| (r.len(), i as u32)).collect();
    v.sort_by(|a, b| b.cmp(a));
    v.into_iter().take(n).map(|(k, i)| (s.who[i as usize].clone(), s.primary(i).map(|t| w.titles[t as usize].key.clone()).unwrap_or_default(), k)).collect()
}
