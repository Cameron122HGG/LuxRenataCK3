//! What in the mod's history is still the base game's: same person, same title, same day (moved by the calendar).
use crate::{Date, Map, World, history::State, world};
use rayon::prelude::*;
use serde::Serialize;

#[derive(Serialize, Clone, Debug)]
pub struct Row {
    pub title: String,
    pub name: String,
    /// Changes of holder in all, and how many of them go to somebody out of the base game's history.
    pub changes: usize,
    pub vanilla: usize,
    pub percent: f32,
    /// At the main start, the holder is a base game character.
    pub at_start: bool,
    pub holder: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Report {
    pub people: usize,
    pub vanilla_people: usize,
    pub rows: Vec<Row>,
    /// (start, counties, counties held by a base game character, by a made-up lord, by nobody)
    pub starts: Vec<(String, usize, usize, usize, usize)>,
    /// (year, counties with a holder, of those a made-up lord, of those a base game character)
    pub centuries: Vec<(i32, usize, usize, usize)>,
}

/// The mod's characters that are the base game's: same name key and same birth, once the calendar is added. Births on 1 January
/// are often made up and would match by chance, so those need the same death too.
pub fn vanilla_people(w: &World) -> crate::Set<u32> {
    let p = w.project();
    let off = p.calendar.offset;
    let mv = |d: Date| Date(d.0 + off, d.1, d.2);
    let base: crate::Set<(String, Date, Option<Date>)> = world::each(&p.vanilla_snapshot, "history/characters", world::raw_people)
        .into_par_iter()
        .flat_map_iter(|(_, _, v)| v)
        .filter_map(|c| {
            let b = mv(c.birth?);
            Some((c.name, b, if (b.1, b.2) == (1, 1) { c.death.map(mv) } else { None }))
        })
        .collect();
    (0..w.people.len() as u32)
        .into_par_iter()
        .filter(|i| {
            let c = &w.people[*i as usize];
            c.birth.is_some_and(|b| base.contains(&(c.name.clone(), b, if (b.1, b.2) == (1, 1) { c.death } else { None }))) && !p.is_filler(&w.files[c.file as usize])
        })
        .collect()
}

pub fn report(w: &World) -> Report {
    let p = w.project();
    let van = vanilla_people(w);
    let is_van = |k: &str| w.person_ix.get(k).is_some_and(|i| van.contains(i));
    let is_fill = |k: &str| w.person(k).is_some_and(|c| p.is_filler(&w.files[c.file as usize]));
    let now = State::at(w, p.main_start());
    let mut rows: Vec<Row> = w
        .hist
        .par_iter()
        .enumerate()
        .filter_map(|(i, h)| {
            let t = &w.titles[i];
            let hs: Vec<&str> = h.iter().filter_map(|e| e.holder.as_deref()).filter(|x| *x != "0").collect();
            if hs.is_empty() || p.is_retired(&t.key) {
                return None;
            }
            let n = hs.iter().filter(|x| is_van(x)).count();
            let holder = now.holder[i].map(|x| now.who[x as usize].clone()).unwrap_or_default();
            (n > 0).then(|| Row {
                title: t.key.clone(),
                name: w.name(&t.key),
                changes: hs.len(),
                vanilla: n,
                percent: n as f32 * 100. / hs.len() as f32,
                at_start: is_van(&holder),
                holder,
            })
        })
        .collect();
    rows.sort_by(|a, b| b.at_start.cmp(&a.at_start).then(b.percent.total_cmp(&a.percent)).then(b.vanilla.cmp(&a.vanilla)).then(a.title.cmp(&b.title)));
    let cs = w.counties();
    let count = |s: &State| {
        let (mut v, mut f, mut none) = (0, 0, 0);
        for c in &cs {
            match s.holder[*c as usize].map(|h| s.who[h as usize].as_str()) {
                None => none += 1,
                Some(h) if is_van(h) => v += 1,
                Some(h) if is_fill(h) => f += 1,
                _ => {}
            }
        }
        (v, f, none)
    };
    let starts = p
        .starts
        .iter()
        .map(|s| {
            let (v, f, n) = count(&State::at(w, s.date()));
            (s.name.clone(), cs.len(), v, f, n)
        })
        .collect();
    let first = w.hist.iter().flatten().filter(|e| e.holder.is_some()).map(|e| e.date.0).min().unwrap_or(0);
    let last = p.starts.iter().map(|s| s.date().0).max().unwrap_or(first);
    let years: Vec<i32> = (first.div_euclid(100) * 100..=last).step_by(100).collect();
    let mut centuries: Vec<_> = years
        .into_par_iter()
        .map(|y| {
            let (v, f, n) = count(&State::at(w, Date(y, 1, 1)));
            (y, cs.len() - n, f, v)
        })
        .collect();
    centuries.sort();
    Report { people: w.people.len(), vanilla_people: van.len(), rows, starts, centuries }
}

/// Counties nobody holds at a date, grouped by the kingdom over them.
pub fn gaps(w: &World, at: Date) -> Vec<(String, Vec<String>)> {
    let s = State::at(w, at);
    let mut m: Map<String, Vec<String>> = Map::default();
    for c in w.counties() {
        if s.holder[c as usize].is_none() {
            let k = s.over(w, c, 3).map_or("(no kingdom)".into(), |k| w.titles[k as usize].key.clone());
            m.entry(k).or_default().push(w.titles[c as usize].key.clone());
        }
    }
    let mut v: Vec<_> = m.into_iter().collect();
    v.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
    v
}
