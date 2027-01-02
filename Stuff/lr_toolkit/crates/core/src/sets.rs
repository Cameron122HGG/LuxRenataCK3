//! Title sets: how much of the map each covers, which titles only repeat another, and what is missing.
use crate::{Map, Set, World, checks::Issue, history::State, map::Raster, world::tier};
use rayon::prelude::*;
use serde::Serialize;

pub const KINDS: &[(&str, &str)] = &[
    ("set_county_twice", "Two titles of one rank in one set claim the same county."),
    ("set_county_undefined", "A layout names a county that does not exist."),
    ("set_title_undefined", "A layout names a title that does not exist."),
    ("set_split", "A title's land lies in separate pieces that do not touch."),
    ("set_capital", "The title's capital lies outside its land."),
    ("set_duchy_outside", "A duchy of the set lies in two of its kingdoms."),
    ("set_no_arms", "A set title without a coat of arms."),
    ("set_no_name", "A set title without a name."),
];

/// set -> rank -> title -> counties
pub type Layout = std::collections::BTreeMap<String, Map<usize, std::collections::BTreeMap<String, Vec<u32>>>>;

#[derive(Serialize, Clone, Debug, Default)]
pub struct Clone_ {
    pub title: String,
    pub set: String,
    pub same_as: String,
    pub other_set: String,
    pub overlap: f32,
    pub counties: usize,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct SetStats {
    pub key: String,
    pub name: String,
    pub counties: usize,
    /// Share of the map's counties and of its land area.
    pub map_percent: f32,
    pub area_percent: f32,
    pub titles: [usize; 6],
    /// Titles with exactly the land of a title in another layout, and those at least nine tenths alike.
    pub clones: usize,
    pub near_clones: usize,
    /// Kingdoms holding a single duchy: two titles for one piece of land.
    pub doubled: usize,
    pub with_name: usize,
    pub with_arms: usize,
    pub with_lore: usize,
    /// Names, arms and lore lines present, out of what every title should have.
    pub complete_percent: f32,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Report {
    pub land: usize,
    pub in_any_set: usize,
    /// How many counties lie in 0, 1, 2 ... sets.
    pub depth: Vec<usize>,
    pub sets: Vec<SetStats>,
    pub clones: Vec<Clone_>,
    pub uncovered: Vec<String>,
}

/// Layouts from the civilisation map regions: one region for each title, named <prefix><set>_<title>.
pub fn layouts(w: &World) -> (Layout, Vec<Issue>) {
    let prefix = &w.project().layout_prefix;
    let mut out = Layout::new();
    let mut bad = Vec::new();
    if prefix.is_empty() {
        return (out, bad);
    }
    for (k, _) in w.regions.iter().filter(|r| r.0.starts_with(prefix.as_str())) {
        let rest = &k[prefix.len()..];
        // the longest tail that is a title; a set's own name may hold an underscore
        let hit = rest.match_indices('_').map(|(i, _)| (&rest[..i], &rest[i + 1..])).find(|x| w.title(x.1).is_some());
        let Some((set, title)) = hit else {
            bad.push(Issue { level: "error", kind: "set_title_undefined", key: k.clone(), text: "no title of this name".into(), place: String::new(), date: String::new() });
            continue;
        };
        let mut cs = Vec::new();
        for c in w.region_counties(k) {
            match w.title_ix.get(&c) {
                Some(i) => cs.push(*i),
                None => bad.push(Issue { level: "error", kind: "set_county_undefined", key: title.into(), text: c, place: k.clone(), date: String::new() }),
            }
        }
        cs.sort();
        out.entry(set.into()).or_default().entry(tier(title)).or_default().insert(title.into(), cs);
    }
    (out, bad)
}

/// The borders of a date as a layout of their own, so sets can be compared with them.
pub fn dejure_layout(w: &World, s: &State) -> Map<usize, std::collections::BTreeMap<String, Vec<u32>>> {
    let mut o: Map<usize, std::collections::BTreeMap<String, Vec<u32>>> = Map::default();
    for c in w.counties() {
        for r in 2..6 {
            if let Some(t) = s.over(w, c, r) {
                o.entry(r).or_default().entry(w.titles[t as usize].key.clone()).or_default().push(c);
            }
        }
    }
    o.values_mut().flat_map(|m| m.values_mut()).for_each(|v| v.sort());
    o
}

pub fn names(w: &World) -> Map<String, String> {
    let p = w.project();
    let v: serde_json::Value = std::fs::read_to_string(p.data(&p.registry)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let c = v["collections"].as_object();
    c.into_iter().flatten().filter_map(|(k, x)| Some((k.clone(), x["name"].as_str()?.to_string()))).collect()
}

pub fn overlap(a: &[u32], b: &[u32]) -> f32 {
    let (mut i, mut j, mut n) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            _ => {
                n += 1;
                i += 1;
                j += 1;
            }
        }
    }
    let u = a.len() + b.len() - n;
    if u == 0 { 0. } else { n as f32 / u as f32 }
}

pub fn report(w: &World, map: Option<&Raster>) -> Report {
    let (lay, _) = layouts(w);
    let land = w.counties();
    let names = names(w);
    let s = State::at(w, w.project().main_start());
    let base = dejure_layout(w, &s);

    // every title of every layout of two counties or more, and who owns each county, so only neighbours are compared
    struct Row<'a> {
        set: &'a str,
        title: &'a str,
        rank: usize,
        cs: &'a [u32],
    }
    const START: &str = "(start borders)";
    let mut rows: Vec<Row> = Vec::new();
    for (set, ranks) in lay.iter().map(|(k, v)| (k.as_str(), v)).chain([(START, &base)]) {
        for (r, ts) in ranks {
            rows.extend(ts.iter().filter(|t| !t.1.is_empty()).map(|(t, cs)| Row { set, title: t, rank: *r, cs }));
        }
    }
    let mut by: Map<u32, Vec<u32>> = Map::default();
    for (i, r) in rows.iter().enumerate() {
        r.cs.iter().for_each(|c| by.entry(*c).or_default().push(i as u32));
    }
    let clones: Vec<Clone_> = rows
        .par_iter()
        .filter(|r| r.set != START)
        .filter_map(|r| {
            let cand: Set<u32> = r.cs.iter().flat_map(|c| &by[c]).copied().collect();
            cand.into_iter()
                .map(|i| &rows[i as usize])
                .filter(|o| o.set != r.set && o.rank == r.rank)
                .map(|o| (overlap(r.cs, o.cs), o))
                .filter(|x| x.0 >= 0.9)
                .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.title.cmp(a.1.title)))
                .map(|(v, o)| Clone_ { title: r.title.into(), set: r.set.into(), same_as: o.title.into(), other_set: o.set.into(), overlap: v, counties: r.cs.len() })
        })
        .collect();

    let area = |cs: &Set<u32>| -> f32 {
        map.map_or(0., |m| {
            let all: u64 = m.area.iter().map(|a| *a as u64).sum();
            cs.iter().filter_map(|c| m.slot.get(c)).map(|s| m.area[*s as usize] as u64).sum::<u64>() as f32 * 100. / all.max(1) as f32
        })
    };
    let mut depth: Map<u32, usize> = Map::default();
    let mut sets = Vec::new();
    for (k, ranks) in &lay {
        let cs: Set<u32> = ranks.values().flat_map(|m| m.values()).flatten().copied().collect();
        cs.iter().for_each(|c| *depth.entry(*c).or_default() += 1);
        let mut x = SetStats {
            key: k.clone(),
            name: names.get(k).cloned().unwrap_or_else(|| crate::world::cap(&k.replace('_', " "))),
            counties: cs.len(),
            map_percent: cs.len() as f32 * 100. / land.len().max(1) as f32,
            area_percent: area(&cs),
            ..Default::default()
        };
        let mut n = 0;
        for (r, ts) in ranks {
            x.titles[*r] = ts.len();
            for t in ts.keys() {
                n += 1;
                x.with_name += w.loc.contains_key(t) as usize;
                x.with_arms += w.arms.contains(t) as usize;
                x.with_lore += w.loc.contains_key(&format!("{t}_lore")) as usize;
            }
        }
        if let (Some(ks), Some(ds)) = (ranks.get(&3), ranks.get(&2)) {
            x.doubled = ks.values().filter(|k| ds.values().any(|d| d == *k)).count();
        }
        x.clones = clones.iter().filter(|c| &c.set == k && c.overlap >= 0.9999).count();
        x.near_clones = clones.iter().filter(|c| &c.set == k && c.overlap < 0.9999).count();
        x.complete_percent = (x.with_name + x.with_arms + x.with_lore) as f32 * 100. / (3 * n).max(1) as f32;
        sets.push(x);
    }
    sets.sort_by_key(|s| std::cmp::Reverse(s.counties));
    let deepest = depth.values().copied().max().unwrap_or(0);
    let mut hist = vec![0; deepest + 1];
    land.iter().for_each(|c| hist[depth.get(c).copied().unwrap_or(0)] += 1);
    let uncovered = land.iter().filter(|c| !depth.contains_key(c)).map(|c| w.titles[*c as usize].key.clone()).collect();
    Report { land: land.len(), in_any_set: land.len() - hist[0], depth: hist, sets, clones, uncovered }
}

pub fn issues(w: &World, map: Option<&Raster>) -> Vec<Issue> {
    let (lay, mut v) = layouts(w);
    let name = |c: u32| w.titles[c as usize].key.clone();
    for (set, ranks) in &lay {
        let mut add = |level, kind, key: &str, text: String| v.push(Issue { level, kind, key: key.into(), text, place: set.clone(), date: String::new() });
        for ts in ranks.values() {
            let mut own: Map<u32, &str> = Map::default();
            for (t, cs) in ts {
                let ti = w.title(t).unwrap();
                for c in cs {
                    if let Some(o) = own.insert(*c, t) {
                        add("error", "set_county_twice", t, format!("{} also lies in {o}", name(*c)));
                    }
                }
                if let Some(c) = ti.capital.as_deref().and_then(|c| w.title_ix.get(c)) {
                    if !cs.is_empty() && !cs.contains(c) {
                        add("warning", "set_capital", t, format!("capital {} is not in its land", name(*c)));
                    }
                }
                if !w.arms.contains(t) {
                    add("info", "set_no_arms", t, String::new());
                }
                if !w.loc.contains_key(t) {
                    add("warning", "set_no_name", t, String::new());
                }
                if let Some(m) = map {
                    let p = m.pieces(cs);
                    if p.len() > 1 {
                        // islands are normal: a piece counts when some other county of the map touches it
                        let odd: Vec<String> = p[1..]
                            .iter()
                            .filter(|q| q.iter().any(|c| m.near[m.slot[c] as usize].iter().any(|n| !cs.contains(&m.counties[*n as usize]))))
                            .map(|q| q.iter().take(3).map(|c| name(*c)).collect::<Vec<_>>().join(" "))
                            .collect();
                        if !odd.is_empty() {
                            add("info", "set_split", t, format!("{} cut off: {}", odd.len(), odd.join("; ")));
                        }
                    }
                }
            }
        }
        if let (Some(ks), Some(ds)) = (ranks.get(&3), ranks.get(&2)) {
            for (d, cs) in ds {
                let over: Vec<&String> = ks.iter().filter(|k| k.1.iter().any(|c| cs.contains(c))).map(|k| k.0).collect();
                if over.len() > 1 {
                    add("warning", "set_duchy_outside", d, over.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "));
                }
            }
        }
    }
    v
}
