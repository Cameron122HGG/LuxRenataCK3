//! Faults in titles, title history and characters.
use crate::{Date, Map, World, history::State, world::tier};
use serde::Serialize;

#[derive(Serialize, Clone, Debug)]
pub struct Issue {
    /// error: wrong in game. warning: probably wrong. info: worth a look.
    pub level: &'static str,
    pub kind: &'static str,
    pub key: String,
    pub text: String,
    pub place: String,
    pub date: String,
}

pub const KINDS: &[(&str, &str)] = &[
    ("braces", "A block that is never closed, or closed once too often."),
    ("title_twice", "A title defined in two places; the last one wins."),
    ("history_undefined", "History for a title that no longer exists."),
    ("history_twice", "A title with more than one history block."),
    ("same_date", "One title gives two different values for the same field on one date."),
    ("county_holder_zero", "holder = 0 on a county with land. The game destroys it."),
    ("holder_undefined", "The holder is not a character that exists."),
    ("holder_unborn", "The holder takes the title before birth."),
    ("holder_dead", "The holder takes the title after death."),
    ("start_dead", "At a start, the holder is dead and nobody has followed."),
    ("start_empty", "At a start, a county has no holder."),
    ("start_landless", "At a start, a ruler holds a title with land of its own, but no county."),
    ("liege_undefined", "The liege is a title that does not exist."),
    ("liege_rank", "The liege title is not of a higher rank."),
    ("liege_vacant", "At a start, the liege title has no holder, so the vassal is independent."),
    ("liege_circle", "At a start, two rulers are each other's lieges."),
    ("dejure_rank", "A de jure liege of the wrong rank."),
    ("dejure_undefined", "A de jure liege that does not exist."),
    ("capital_undefined", "The capital is not a title that exists."),
    ("no_name", "A title without a name."),
    ("person_twice", "A character defined twice."),
    ("no_birth", "A character without a birth date."),
    ("lifespan", "Death before birth, or a life of more than 110 years."),
    ("parent_undefined", "A parent who does not exist."),
    ("parent_age", "A parent too young, too old or already dead at the birth."),
    ("parent_sex", "A father who is a woman, or a mother who is a man."),
];

pub fn about(kind: &str) -> &'static str {
    KINDS.iter().chain(crate::sets::KINDS).find(|k| k.0 == kind).map_or("", |k| k.1)
}

pub fn run(w: &World) -> Vec<Issue> {
    let mut v = Vec::new();
    titles(w, &mut v);
    people(w, &mut v);
    for s in w.project().starts.clone() {
        start(w, &s.name, s.date(), s.live, &mut v);
    }
    v.sort_by(|a, b| (lvl(a.level), a.kind, &a.key, &a.date).cmp(&(lvl(b.level), b.kind, &b.key, &b.date)));
    v
}

fn lvl(l: &str) -> u8 {
    ["error", "warning", "info"].iter().position(|x| *x == l).unwrap_or(3) as u8
}

fn titles(w: &World, v: &mut Vec<Issue>) {
    let mut add = |level, kind, key: &str, text: String, place: String, date: String| v.push(Issue { level, kind, key: key.into(), text, place, date });
    for (f, l, m) in &w.parse_errors {
        add("error", "braces", &w.files[*f as usize], m.clone(), w.at(*f, *l), String::new());
    }
    for (k, a, b) in &w.dup_titles {
        let (a, b) = (&w.titles[*a as usize], &w.titles[*b as usize]);
        add("warning", "title_twice", k, format!("first at {}", w.at(a.file, a.line)), w.at(b.file, b.line), String::new());
    }
    for (k, f, l) in &w.orphan_hist {
        add("warning", "history_undefined", k, "no title of this name in landed_titles".into(), w.at(*f, *l), String::new());
    }
    for (k, b) in w.hist_blocks.iter().filter(|b| b.1.len() > 1) {
        let p: Vec<_> = b.iter().map(|x| w.at(x.0, x.1)).collect();
        add("info", "history_twice", k, format!("{} blocks: {}", b.len(), p.join(", ")), p[1].clone(), String::new());
    }
    for (i, h) in w.hist.iter().enumerate() {
        let t = &w.titles[i];
        let landed = t.key.starts_with("c_") && !t.children.is_empty();
        for (j, e) in h.iter().enumerate() {
            let at = || w.at(e.file, e.line);
            let d = e.date.to_string();
            if let Some(p) = j.checked_sub(1).map(|j| &h[j]).filter(|p| p.date == e.date) {
                for (n, a, b) in [("holder", &p.holder, &e.holder), ("liege", &p.liege, &e.liege), ("government", &p.government, &e.government), ("de_jure_liege", &p.de_jure, &e.de_jure)] {
                    if let (Some(a), Some(b)) = (a, b) {
                        if a != b {
                            add("warning", "same_date", &t.key, format!("{n} is both {a} and {b}"), at(), d.clone());
                        }
                    }
                }
            }
            if let Some(x) = e.holder.as_deref() {
                if x == "0" {
                    if landed {
                        add("error", "county_holder_zero", &t.key, "give the county to somebody instead".into(), at(), d.clone());
                    }
                } else if let Some(p) = w.person(x) {
                    if p.birth.is_some_and(|b| b > e.date) {
                        add("error", "holder_unborn", &t.key, format!("{x} is born {}", p.birth.unwrap()), at(), d.clone());
                    } else if p.death.is_some_and(|b| b < e.date) {
                        add("error", "holder_dead", &t.key, format!("{x} died {}", p.death.unwrap()), at(), d.clone());
                    }
                } else {
                    add("error", "holder_undefined", &t.key, format!("no character {x}"), at(), d.clone());
                }
            }
            if let Some(l) = e.liege.as_deref().filter(|l| *l != "0") {
                if w.title(l).is_none() {
                    add("error", "liege_undefined", &t.key, format!("no title {l}"), at(), d.clone());
                } else if tier(l) <= tier(&t.key) {
                    add("error", "liege_rank", &t.key, format!("liege {l}"), at(), d.clone());
                }
            }
            if let Some(l) = e.de_jure.as_deref().filter(|l| *l != "0") {
                if w.title(l).is_none() {
                    add("error", "dejure_undefined", &t.key, format!("no title {l}"), at(), d.clone());
                } else if tier(l) != tier(&t.key) + 1 {
                    add("warning", "dejure_rank", &t.key, format!("de jure under {l}"), at(), d.clone());
                }
            }
        }
        if w.title_ix.get(&t.key) != Some(&(i as u32)) {
            continue;
        }
        if let Some(c) = t.capital.as_deref().filter(|c| w.title(c).is_none()) {
            add("error", "capital_undefined", &t.key, format!("no title {c}"), w.at(t.file, t.line), String::new());
        }
        if !w.loc.contains_key(&t.key) {
            add("warning", "no_name", &t.key, "no localization".into(), w.at(t.file, t.line), String::new());
        }
    }
}

fn people(w: &World, v: &mut Vec<Issue>) {
    let mut add = |level, kind, key: &str, text: String, place: String, date: String| v.push(Issue { level, kind, key: key.into(), text, place, date });
    for (k, a, b) in &w.dup_people {
        let (a, b) = (&w.people[*a as usize], &w.people[*b as usize]);
        add("error", "person_twice", k, format!("first at {}", w.at(a.file, a.line)), w.at(b.file, b.line), String::new());
    }
    for p in &w.people {
        let at = || w.at(p.file, p.line);
        let Some(b) = p.birth else {
            add("warning", "no_birth", &p.key, String::new(), at(), String::new());
            continue;
        };
        if let Some(d) = p.death {
            let y = d.years_since(b);
            if d < b || y > 110 {
                add("error", "lifespan", &p.key, format!("born {b}, died {d}"), at(), String::new());
            }
        }
        for (k, dad) in [(&p.father, true), (&p.mother, false)] {
            if k.is_empty() || k == "0" {
                continue;
            }
            let word = if dad { "father" } else { "mother" };
            let Some(q) = w.person(k) else {
                add("error", "parent_undefined", &p.key, format!("{word} {k}"), at(), String::new());
                continue;
            };
            if q.female == dad {
                add("error", "parent_sex", &p.key, format!("{word} {k}"), at(), String::new());
            }
            let Some(qb) = q.birth else { continue };
            let age = b.years_since(qb);
            let (lo, hi) = if dad { (14, 80) } else { (13, 52) };
            if age < lo || age > hi {
                let l = if age < 10 { "error" } else { "warning" };
                add(l, "parent_age", &p.key, format!("{word} {k} is {age} at the birth"), at(), b.to_string());
            }
            // a father may die up to nine months before the birth
            if q.death.is_some_and(|d| if dad { b.years_since(d) >= 1 } else { d < b }) {
                add("error", "parent_age", &p.key, format!("{word} {k} died {}", q.death.unwrap()), at(), b.to_string());
            }
        }
    }
}

fn start(w: &World, name: &str, date: Date, live: bool, v: &mut Vec<Issue>) {
    let s = State::at(w, date);
    let hard = if live { "error" } else { "info" };
    let soft = if live { "warning" } else { "info" };
    let mut add = |level, kind, t: u32, text: String| {
        let x = &w.titles[t as usize];
        let e = w.hist[t as usize].iter().rev().find(|e| e.date <= date);
        let place = e.map_or(w.at(x.file, x.line), |e| w.at(e.file, e.line));
        v.push(Issue { level, kind, key: x.key.clone(), text: format!("{name}: {text}"), place, date: date.to_string() });
    };
    for c in w.counties() {
        if s.holder[c as usize].is_none() {
            add(soft, "start_empty", c, "no holder".into());
        }
    }
    // a title counts as land only if counties lie under it: families, sees and companies have none
    let mut land = vec![false; w.titles.len()];
    for c in w.counties() {
        land[c as usize] = true;
        (2..6).filter_map(|r| s.over(w, c, r)).for_each(|t| land[t as usize] = true);
    }
    let mut rings: Map<u32, ()> = Map::default();
    for (i, h) in s.who.iter().enumerate() {
        let i = i as u32;
        let held = &s.held[i as usize];
        let dead = w.person(h).and_then(|p| p.death).filter(|d| *d <= date);
        if let Some(d) = dead {
            held.iter().for_each(|t| add(hard, "start_dead", *t, format!("{h} died {d}")));
            continue;
        }
        let county = held.iter().any(|t| w.titles[*t as usize].key.starts_with("c_") && !w.titles[*t as usize].children.is_empty());
        if !county {
            if let Some(t) = held.iter().find(|t| land[**t as usize]) {
                add(soft, "start_landless", *t, format!("{h} holds no county"));
            }
        }
        for t in held {
            if let Some(l) = s.liege[*t as usize].filter(|l| s.holder[*l as usize].is_none()) {
                if Some(t) == held.first() {
                    add("info", "liege_vacant", *t, format!("{} has no holder", w.titles[l as usize].key));
                }
            }
        }
        let ch = s.chain(i);
        if let Some(l) = s.liege_of(*ch.last().unwrap()).filter(|l| ch.contains(l)) {
            if rings.insert(l, ()).is_none() {
                add(hard, "liege_circle", held[0], format!("with {}", s.who[l as usize]));
            }
        }
    }
}
