//! The mod in memory. Files are parsed in parallel, then merged in path order so the last definition wins as in the game.
use crate::{Date, Map, Project, parse::*};
use rayon::prelude::*;
use std::{path::Path, time::Instant};

#[derive(Debug, Clone, Default)]
pub struct Title {
    pub key: String,
    pub parent: Option<u32>,
    pub children: Vec<u32>,
    pub file: u32,
    pub line: u32,
    pub capital: Option<String>,
    pub color: Option<[u8; 3]>,
    pub province: Option<u32>,
    pub landless: bool,
}

pub const TIERS: &str = "bcdkeh";
pub fn tier(key: &str) -> usize {
    key.chars().next().and_then(|c| TIERS.find(c)).unwrap_or(0)
}
pub fn is_title(k: &str) -> bool {
    let b = k.as_bytes();
    b.len() > 2 && b[1] == b'_' && TIERS.as_bytes().contains(&b[0])
}

#[derive(Debug, Clone, Default)]
pub struct Entry {
    pub date: Date,
    pub file: u32,
    pub line: u32,
    pub holder: Option<String>,
    pub liege: Option<String>,
    pub de_jure: Option<String>,
    pub government: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Person {
    pub key: String,
    pub name: String,
    pub dynasty: String,
    pub house: String,
    pub culture: String,
    pub faith: String,
    pub father: String,
    pub mother: String,
    pub female: bool,
    pub birth: Option<Date>,
    pub death: Option<Date>,
    pub traits: Vec<String>,
    pub file: u32,
    pub line: u32,
}

#[derive(Debug, Clone, Default)]
pub struct Region {
    pub counties: Vec<String>,
    pub regions: Vec<String>,
}

#[derive(Default)]
pub struct World {
    pub project: Option<Project>,
    pub files: Vec<String>,
    pub titles: Vec<Title>,
    pub title_ix: Map<String, u32>,
    /// History by title index, each sorted by date (ties keep file order).
    pub hist: Vec<Vec<Entry>>,
    /// Titles in the order history first names them: what decides between two titles of one rank.
    pub hist_order: Vec<u32>,
    /// History for titles nothing defines.
    pub orphan_hist: Vec<(String, u32, u32)>,
    pub hist_blocks: Map<String, Vec<(u32, u32)>>,
    pub dup_titles: Vec<(String, u32, u32)>,
    pub people: Vec<Person>,
    pub person_ix: Map<String, u32>,
    pub dup_people: Vec<(String, u32, u32)>,
    pub regions: Map<String, Region>,
    /// province -> dated (culture, rite or faith)
    pub prov_hist: Map<u32, Vec<(Date, Option<String>, Option<String>)>>,
    pub loc: Map<String, String>,
    pub arms: crate::Set<String>,
    /// dynasty or house -> the text key of its name
    pub families: Map<String, String>,
    pub bookmarks: Vec<Bookmark>,
    pub parse_errors: Vec<(u32, u32, String)>,
    pub timings: Vec<(&'static str, f64)>,
}

#[derive(Debug, Clone, Default)]
pub struct Bookmark {
    pub key: String,
    pub group: String,
    pub date: Date,
    pub rulers: Vec<(String, String)>,
    pub file: u32,
}

fn own(s: Option<&str>) -> Option<String> {
    s.map(String::from)
}
fn strip(s: &str) -> String {
    s.strip_prefix("title:").or(s.strip_prefix("character:")).unwrap_or(s).to_string()
}

/// Parses every file under `sub` in parallel and lets `f` keep what it needs. Results stay in path order.
pub fn each<T: Send>(root: &Path, sub: &str, f: impl Fn(&[Node]) -> T + Sync) -> Vec<(String, Vec<(u32, String)>, T)> {
    each_with(root, sub, &Overlay::default(), f)
}

/// Files of the mod with the overlay's put in their place or beside them.
fn files_with(root: &Path, sub: &str, ext: &str, over: &Overlay) -> Vec<(String, std::path::PathBuf)> {
    let mut v = files(root, sub, ext);
    if !over.is_empty() {
        let have: crate::Set<String> = v.iter().map(|x| x.0.clone()).collect();
        v.extend(over.keys().filter(|k| k.starts_with(&format!("{sub}/")) && k.ends_with(&format!(".{ext}")) && !have.contains(*k)).map(|k| (k.clone(), root.join(k))));
        v.sort();
    }
    v
}

fn each_with<T: Send>(root: &Path, sub: &str, over: &Overlay, f: impl Fn(&[Node]) -> T + Sync) -> Vec<(String, Vec<(u32, String)>, T)> {
    files_with(root, sub, "txt", over)
        .into_par_iter()
        .map(|(rel, p)| {
            let s = over.get(&rel).cloned().unwrap_or_else(|| read(&p));
            let (n, e) = parse(&s);
            let t = f(&n);
            (rel, e, t)
        })
        .collect()
}

struct RawTitle {
    t: Title,
    parent: Option<usize>,
}

fn color(n: &Node) -> Option<[u8; 3]> {
    let v: Vec<f32> = n.block()?.iter().filter_map(|x| x.str()?.parse().ok()).collect();
    if v.len() < 3 {
        return None;
    }
    let hsv = n.tag.is_some_and(|t| t.starts_with("hsv"));
    if hsv {
        let full = n.tag == Some("hsv360");
        let (h, s, l) = if full { (v[0] / 360., v[1] / 100., v[2] / 100.) } else { (v[0], v[1], v[2]) };
        let i = (h * 6.).floor();
        let f = h * 6. - i;
        let (p, q, t) = (l * (1. - s), l * (1. - f * s), l * (1. - (1. - f) * s));
        let c = match i as i32 % 6 {
            0 => [l, t, p],
            1 => [q, l, p],
            2 => [p, l, t],
            3 => [p, q, l],
            4 => [t, p, l],
            _ => [l, p, q],
        };
        return Some(c.map(|x| (x * 255.) as u8));
    }
    let k = if v.iter().all(|x| *x <= 1.) { 255. } else { 1. };
    Some([(v[0] * k) as u8, (v[1] * k) as u8, (v[2] * k) as u8])
}

fn raw_titles(nodes: &[Node], parent: Option<usize>, out: &mut Vec<RawTitle>) {
    for n in nodes {
        let (Some(k), Some(b)) = (n.key, n.block()) else { continue };
        if !is_title(k) {
            continue;
        }
        let me = out.len();
        out.push(RawTitle {
            parent,
            t: Title {
                key: k.into(),
                line: n.line,
                capital: own(get(b, "capital")).map(|s| strip(&s)),
                color: b.iter().find(|x| x.key == Some("color")).and_then(color),
                province: get(b, "province").and_then(|x| x.parse().ok()),
                landless: get(b, "landless") == Some("yes"),
                ..Default::default()
            },
        });
        raw_titles(b, Some(me), out);
    }
}

pub fn raw_history(nodes: &[Node]) -> Vec<(String, u32, Vec<Entry>)> {
    nodes
        .iter()
        .filter_map(|n| {
            let (k, b) = (n.key?, n.block()?);
            is_title(k).then(|| {
                let es = b.iter().filter_map(|e| {
                    let (date, b) = (Date::key(e.key?)?, e.block()?);
                    let mut x = Entry { date, line: e.line, ..Default::default() };
                    for f in b {
                        let Some(v) = f.str() else { continue };
                        match f.key {
                            Some("holder" | "holder_ignore_head_of_faith_requirement") => x.holder = Some(strip(v)),
                            Some("liege") => x.liege = Some(strip(v)),
                            Some("de_jure_liege") => x.de_jure = Some(strip(v)),
                            Some("government") => x.government = Some(v.into()),
                            _ => {}
                        }
                    }
                    Some(x)
                });
                (k.to_string(), n.line, es.collect())
            })
        })
        .collect()
}

pub fn raw_people(nodes: &[Node]) -> Vec<Person> {
    nodes
        .iter()
        .filter_map(|n| {
            let (k, b) = (n.key?, n.block()?);
            let mut p = Person { key: k.into(), line: n.line, ..Default::default() };
            for f in b {
                let Some(fk) = f.key else { continue };
                match &f.val {
                    Val::Str(v) => match fk {
                        "name" => p.name = v.to_string(),
                        "dynasty" => p.dynasty = v.to_string(),
                        "dynasty_house" => p.house = v.to_string(),
                        "culture" => p.culture = v.to_string(),
                        "rite" | "religion" | "faith" => p.faith = v.to_string(),
                        "father" => p.father = strip(v),
                        "mother" => p.mother = strip(v),
                        "female" => p.female = *v == "yes",
                        "trait" => p.traits.push(v.to_string()),
                        _ => {}
                    },
                    Val::Block(b) => {
                        let Some(d) = Date::key(fk) else { continue };
                        for x in b {
                            match x.key {
                                // the game takes the date of the block and ignores the value inside (read from a save, 2 January 2027: 127 of 127)
                                Some("birth") => p.birth = Some(d),
                                Some("death") => p.death = Some(d),
                                _ => {}
                            }
                        }
                    }
                }
            }
            Some(p)
        })
        .collect()
}

/// `key:0 "text"` lines of a localization file.
pub fn loc_lines(s: &str, mut f: impl FnMut(&str, &str)) {
    for l in s.lines() {
        let l = l.trim_start();
        let Some((k, r)) = l.split_once(':') else { continue };
        if k.is_empty() || k.contains([' ', '#', '"']) {
            continue;
        }
        let Some(a) = r.find('"') else { continue };
        if !r[..a].trim().bytes().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Some(z) = r.rfind('"').filter(|z| *z > a) else { continue };
        f(k, &r[a + 1..z]);
    }
}

fn raw_loc(root: &Path, subs: &[&str], over: &Overlay, keep: fn(&str) -> bool) -> Vec<Vec<(String, String)>> {
    let fs: Vec<_> = subs.iter().flat_map(|s| files_with(root, s, "yml", over)).collect();
    fs.into_par_iter()
        .map(|(rel, p)| {
            let mut v = Vec::new();
            loc_lines(&over.get(&rel).cloned().unwrap_or_else(|| read(&p)), |k, t| {
                if keep(k) {
                    v.push((k.to_string(), t.to_string()))
                }
            });
            v
        })
        .collect()
}

impl World {
    pub fn load(project: Project) -> World {
        World::load_with(project, &Overlay::default())
    }
    pub fn load_with(project: Project, over: &Overlay) -> World {
        let t0 = Instant::now();
        let root = project.mod_path.clone();
        let game = project.game_path.clone();
        let mut w = World::default();
        // every folder at once; rayon shares the files out over the cores
        let (((titles, hist), (people, provs)), ((regions, arms), ((loc_v, loc_m), (marks, fams)))) = rayon::join(
            || {
                rayon::join(
                    || {
                        rayon::join(
                            || {
                                each_with(&root, "common/landed_titles", over, |n| {
                                    let mut v = Vec::new();
                                    raw_titles(n, None, &mut v);
                                    v
                                })
                            },
                            || each_with(&root, "history/titles", over, raw_history),
                        )
                    },
                    || {
                        rayon::join(
                            || each_with(&root, "history/characters", over, raw_people),
                            || {
                                each_with(&root, "history/provinces", over, |n| {
                                    let mut v = Vec::new();
                                    for p in n {
                                        let (Some(id), Some(b)) = (p.key.and_then(|k| k.parse::<u32>().ok()), p.block()) else { continue };
                                        let pick = |b: &[Node]| (own(get(b, "culture")), own(get(b, "rite").or(get(b, "religion")).or(get(b, "faith"))));
                                        let mut h = Vec::new();
                                        let (c, r) = pick(b);
                                        h.push((Date(i32::MIN, 1, 1), c, r));
                                        for e in b {
                                            if let (Some(d), Some(x)) = (e.key.and_then(Date::key), e.block()) {
                                                let (c, r) = pick(x);
                                                if c.is_some() || r.is_some() {
                                                    h.push((d, c, r));
                                                }
                                            }
                                        }
                                        v.push((id, h));
                                    }
                                    v
                                })
                            },
                        )
                    },
                )
            },
            || {
                rayon::join(
                    || {
                        rayon::join(
                            || {
                                each_with(&root, "map_data/geographical_regions", over, |n| {
                                    let list = |b: &[Node], k: &str| {
                                        b.iter().filter(|x| x.key == Some(k)).filter_map(|x| x.block()).flatten().filter_map(|x| own(x.str())).collect::<Vec<_>>()
                                    };
                                    n.iter()
                                        .filter_map(|r| Some((r.key?.to_string(), r.block()?)))
                                        .map(|(k, b)| (k, Region { counties: list(b, "counties"), regions: list(b, "regions") }))
                                        .collect::<Vec<_>>()
                                })
                            },
                            || {
                                each_with(&root, "common/coat_of_arms/coat_of_arms", over, |n| {
                                    n.iter().filter_map(|x| x.key).filter(|k| is_title(k)).map(String::from).collect::<Vec<_>>()
                                })
                            },
                        )
                    },
                    || {
                        rayon::join(
                            || {
                                rayon::join(
                                    || raw_loc(&game, &["localization/english"], &Overlay::default(), |k| is_title(k) || k.starts_with("dynn_")),
                                    || raw_loc(&root, &["localization/english", "localization/replace/english"], over, |_| true),
                                )
                            },
                            || {
                                let fam = |d: &str| each_with(&root, d, over, |n| n.iter().filter_map(|x| Some((x.key?.to_string(), get(x.block()?, "name")?.to_string()))).collect::<Vec<_>>());
                                let marks = each_with(&root, "common/bookmarks/bookmarks", over, |n| {
                                    n.iter()
                                        .filter_map(|m| {
                                            let (k, b) = (m.key?, m.block()?);
                                            Some(Bookmark {
                                                key: k.into(),
                                                group: get(b, "group")?.into(),
                                                date: Date::key(get(b, "start_date")?)?,
                                                rulers: b
                                                    .iter()
                                                    .filter(|c| c.key == Some("character"))
                                                    .filter_map(|c| {
                                                        let c = c.block()?;
                                                        Some((get(c, "history_id").unwrap_or("").into(), get(c, "title").unwrap_or("").into()))
                                                    })
                                                    .collect(),
                                                file: 0,
                                            })
                                        })
                                        .collect::<Vec<_>>()
                                });
                                let mut f = fam("common/dynasties");
                                f.extend(fam("common/dynasty_houses"));
                                (marks, f)
                            },
                        )
                    },
                )
            },
        );
        w.timings.push(("read and parse", t0.elapsed().as_secs_f64()));
        let t1 = Instant::now();

        for (f, e, v) in titles {
            let fi = w.file(f, e);
            let mut ids: Vec<u32> = Vec::with_capacity(v.len());
            for r in v {
                let mut t = r.t;
                t.file = fi;
                t.parent = r.parent.map(|p| ids[p]);
                let id = w.titles.len() as u32;
                if let Some(old) = w.title_ix.get(&t.key) {
                    let o = *old;
                    w.dup_titles.push((t.key.clone(), o, id));
                }
                if let Some(p) = t.parent {
                    w.titles[p as usize].children.push(id);
                }
                w.title_ix.insert(t.key.clone(), id);
                ids.push(id);
                w.titles.push(t);
            }
        }
        w.hist = vec![Vec::new(); w.titles.len()];
        let mut seen = vec![false; w.titles.len()];
        for (f, e, v) in hist {
            let fi = w.file(f, e);
            for (k, line, es) in v {
                w.hist_blocks.entry(k.clone()).or_default().push((fi, line));
                let Some(&i) = w.title_ix.get(&k) else {
                    w.orphan_hist.push((k, fi, line));
                    continue;
                };
                if !std::mem::replace(&mut seen[i as usize], true) {
                    w.hist_order.push(i);
                }
                w.hist[i as usize].extend(es.into_iter().map(|mut x| {
                    x.file = fi;
                    x
                }));
            }
        }
        w.hist.par_iter_mut().for_each(|h| h.sort_by_key(|e| e.date));
        for (f, e, v) in people {
            let fi = w.file(f, e);
            for mut p in v {
                p.file = fi;
                let id = w.people.len() as u32;
                if let Some(o) = w.person_ix.insert(p.key.clone(), id) {
                    w.dup_people.push((p.key.clone(), o, id));
                }
                w.people.push(p);
            }
        }
        for (f, e, v) in provs {
            w.file(f, e);
            for (id, h) in v {
                w.prov_hist.entry(id).or_default().extend(h);
            }
        }
        for h in w.prov_hist.values_mut() {
            h.sort_by_key(|x| x.0);
        }
        for (f, e, v) in regions {
            w.file(f, e);
            w.regions.extend(v);
        }
        for (f, e, v) in arms {
            w.file(f, e);
            w.arms.extend(v);
        }
        for (f, e, v) in fams {
            w.file(f, e);
            w.families.extend(v);
        }
        for (f, e, v) in marks {
            let fi = w.file(f, e);
            w.bookmarks.extend(v.into_iter().map(|mut b| {
                b.file = fi;
                b
            }));
        }
        for v in loc_v.into_iter().chain(loc_m) {
            w.loc.extend(v);
        }
        w.timings.push(("put together", t1.elapsed().as_secs_f64()));
        w.timings.push(("total", t0.elapsed().as_secs_f64()));
        w.project = Some(project);
        w
    }

    fn file(&mut self, f: String, errs: Vec<(u32, String)>) -> u32 {
        let i = self.files.len() as u32;
        self.files.push(f);
        self.parse_errors.extend(errs.into_iter().map(|(l, m)| (i, l, m)));
        i
    }
    pub fn project(&self) -> &Project {
        self.project.as_ref().expect("world has a project")
    }
    pub fn title(&self, key: &str) -> Option<&Title> {
        self.title_ix.get(key).map(|i| &self.titles[*i as usize])
    }
    pub fn person(&self, key: &str) -> Option<&Person> {
        self.person_ix.get(key).map(|i| &self.people[*i as usize])
    }
    pub fn at(&self, file: u32, line: u32) -> String {
        format!("{}:{line}", self.files[file as usize])
    }
    /// Plain text of a key, with $other$ keys filled in and formatting removed.
    pub fn text(&self, key: &str) -> Option<String> {
        let mut s = self.loc.get(key)?.clone();
        for _ in 0..4 {
            let Some(a) = s.find('$') else { break };
            let Some(z) = s[a + 1..].find('$').map(|z| a + 1 + z) else { break };
            let k = s[a + 1..z].split('|').next().unwrap_or("").to_string();
            let Some(r) = self.loc.get(&k) else { break };
            s.replace_range(a..=z, r);
        }
        Some(clean(&s))
    }
    pub fn name(&self, key: &str) -> String {
        self.text(key).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| key.to_string())
    }
    pub fn person_name(&self, key: &str) -> String {
        match self.person(key) {
            Some(p) => {
                let n = self.name(&p.name);
                let h = [&p.house, &p.dynasty].into_iter().find(|x| !x.is_empty()).map(|d| self.dynasty_name(d)).unwrap_or_default();
                if h.is_empty() { n } else { format!("{n} {h}") }
            }
            None => key.to_string(),
        }
    }
    pub fn dynasty_name(&self, d: &str) -> String {
        if let Some(k) = self.families.get(d) {
            return self.name(k);
        }
        let bare = d.trim_start_matches("dynasty_").trim_start_matches("house_").trim_start_matches("lr_");
        for k in [d.to_string(), format!("{d}_name"), format!("dynn_{d}"), format!("dynn_{bare}")] {
            if let Some(t) = self.text(&k) {
                return t;
            }
        }
        if d.bytes().all(|c| c.is_ascii_digit()) { return String::new() }
        bare.split('_').map(cap).collect::<Vec<_>>().join(" ")
    }
    /// Landed counties: those with a barony on the map.
    pub fn counties(&self) -> Vec<u32> {
        (0..self.titles.len() as u32)
            .filter(|i| {
                let t = &self.titles[*i as usize];
                t.key.starts_with("c_") && self.title_ix[&t.key] == *i && t.children.iter().any(|b| self.titles[*b as usize].province.is_some())
            })
            .collect()
    }
    pub fn region_counties(&self, key: &str) -> Vec<String> {
        fn go(w: &World, k: &str, depth: u8, out: &mut Vec<String>) {
            let Some(r) = w.regions.get(k).filter(|_| depth < 12) else { return };
            out.extend(r.counties.iter().cloned());
            r.regions.iter().for_each(|x| go(w, x, depth + 1, out));
        }
        let mut v = Vec::new();
        go(self, key, 0, &mut v);
        v.sort();
        v.dedup();
        v
    }
    /// Culture and rite of a county's first barony at a date.
    pub fn county_people(&self, c: u32, at: Date) -> (String, String) {
        let prov = self.titles[c as usize].children.iter().find_map(|b| self.titles[*b as usize].province);
        let (mut cu, mut ri) = (String::new(), String::new());
        for (d, a, b) in prov.and_then(|p| self.prov_hist.get(&p)).into_iter().flatten() {
            if *d > at {
                break;
            }
            if let Some(a) = a {
                cu = a.clone();
            }
            if let Some(b) = b {
                ri = b.clone();
            }
        }
        (cu, ri)
    }
}

pub fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Removes [code] and #format marks.
pub fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '[' => {
                while it.next().is_some_and(|x| x != ']') {}
            }
            '#' if it.peek() == Some(&'!') => {
                it.next();
            }
            '#' if it.peek().is_some_and(|x| x.is_alphabetic()) => {
                while it.next().is_some_and(|x| x != ' ') {}
            }
            '\\' if it.peek() == Some(&'n') => {
                it.next();
                out.push(' ');
            }
            _ => out.push(c),
        }
    }
    out
}
