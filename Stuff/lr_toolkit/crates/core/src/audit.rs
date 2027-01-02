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
    ("districts", "A building belongs to one kind of district", "the kind loaded last takes it from the others"),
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
    /// Every error and warning found, as it stands on the list.
    #[serde(skip)]
    pub ids: Vec<String>,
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
            let mut all: Vec<String> = ids.iter().cloned().collect();
            all.sort();
            let mut new: Vec<_> = hard.into_iter().filter(|i| !old.contains(id(i).as_str())).collect();
            new.sort_by(|a, b| (a.level, a.kind, &a.key, &a.text).cmp(&(b.level, b.kind, &b.key, &b.text)));
            Row { check, about, otherwise, seconds: t.elapsed().as_secs_f64(), known: total - new.len(), new, gone, info: info.len(), skipped, ids: all }
        })
        .collect())
}

/// Makes what these rows found the list of known ones. Checks that did not run keep theirs.
pub fn accept(p: &crate::Project, rows: &[Row]) -> Result<(), String> {
    let mut k = known(p)?;
    for r in rows.iter().filter(|r| r.skipped.is_none()) {
        k.remove(r.check);
        if !r.ids.is_empty() {
            k.insert(r.check.into(), r.ids.clone());
        }
    }
    project::save(&known_file(p), &(serde_json::to_string_pretty(&k).map_err(|e| e.to_string())? + "\n"))
}

fn one(check: &str, s: &Stuff) -> Result<Vec<Issue>, String> {
    Ok(match check {
        "history" => checks::run(s.w),
        "sets" => sets::issues(s.w, map::Raster::load(s.w).ok().as_ref()),
        "bookmarks" => bookmarks(s),
        "early_triggers" => early(s),
        "doctrines" => doctrines(s),
        "regions" => regions(s),
        "map" => {
            let l = land::Land::load(s.w)?;
            l.faults(s.w).into_iter().map(|n| issue(if n.stop { "error" } else { "info" }, "map", "", n.text, n.at.map_or(String::new(), |a| format!("at {} {}", a.0, a.1)))).collect()
        }
        "roads" => roads(s)?,
        "governments" => governments(s),
        "cultures" => cultures(s),
        "arms" => arms(s),
        "districts" => districts(s),
        "else_if" => else_if(s),
        "text_files" => text_files(s),
        "text_keys" => text_keys(s),
        "decision_names" => decision_names(s),
        "leftovers" => leftovers(s),
        "sealed" => sealed(s)?,
        _ => return Err("not written".into()),
    })
}

/// Every node of a file, blocks before what is in them.
fn walk<'a, 'b>(n: &'b [Node<'a>], f: &mut dyn FnMut(&'b Node<'a>)) {
    for x in n {
        f(x);
        if let Some(b) = x.block() {
            walk(b, f);
        }
    }
}
/// The files of one folder of common/.
fn of<'a>(v: &'a [File], sub: &'a str) -> impl Iterator<Item = &'a File> {
    v.iter().filter(move |f| f.rel.starts_with(sub) && f.rel.as_bytes().get(sub.len()) == Some(&b'/'))
}
/// The names things are defined under in a folder, with where.
fn tops(v: &[File], sub: &str) -> Vec<(String, String)> {
    of(v, sub).flat_map(|f| parse(&f.text).0.iter().filter(|n| n.block().is_some()).filter_map(|n| Some((n.key?.to_string(), format!("{}:{}", f.rel, n.line)))).collect::<Vec<_>>()).collect()
}

fn bookmarks(s: &Stuff) -> Vec<Issue> {
    let (w, mut out) = (s.w, vec![]);
    let groups: Set<String> = tops(&s.common, "common/bookmarks/groups").into_iter().map(|x| x.0).collect();
    for b in &w.bookmarks {
        let at = w.files[b.file as usize].clone();
        if !groups.contains(&b.group) {
            out.push(issue("info", "bookmark_off", &b.key, format!("its group {} is not there, so it does not show", b.group), at));
            continue;
        }
        let st = State::at(w, b.date);
        for (who, title) in b.rulers.iter().filter(|r| !r.0.is_empty()) {
            let Some(p) = w.person(who) else {
                out.push(issue("error", "bookmark_nobody", &b.key, format!("no character {who}"), at.clone()));
                continue;
            };
            if p.birth.is_some_and(|d| d > b.date) || p.death.is_some_and(|d| d <= b.date) {
                out.push(issue("error", "bookmark_not_alive", &b.key, format!("{who} does not live on {}", b.date), at.clone()));
            }
            if title.is_empty() {
                continue;
            }
            match w.title_ix.get(title) {
                None => out.push(issue("error", "bookmark_title", &b.key, format!("{who}: no title {title}"), at.clone())),
                Some(t) => {
                    let holds = st.holder[*t as usize].map(|h| st.who[h as usize].as_str());
                    if holds != Some(who.as_str()) {
                        out.push(issue("error", "bookmark_title", &b.key, format!("{title} is held by {}, not by {who}", holds.unwrap_or("nobody")), at.clone()));
                    }
                }
            }
        }
    }
    out
}

fn early(s: &Stuff) -> Vec<Issue> {
    // folders where neither the base game nor we used one, until a start of the game proved it
    const PROVED: &[&str] = &["culture/creation_names", "holy_orders", "traits"];
    // our subfolders of folders where the base game uses them
    const OWN: &[&str] = &["decisions/", "customizable_localization/", "scripted_effects/"];
    let names: Set<String> = [&s.game_common, &s.common].into_iter().flat_map(|v| tops(v, "common/scripted_triggers")).map(|x| x.0).collect();
    let folder = |f: &File| f.rel.split('/').skip(1).take(f.rel.split('/').count().saturating_sub(2)).collect::<Vec<_>>().join("/");
    let used = |v: &[File]| -> Vec<(String, String, String)> {
        v.par_iter()
            .flat_map_iter(|f| {
                let (n, _) = parse(&f.text);
                let mut o = Map::<String, u32>::default();
                walk(&n, &mut |x| {
                    if let Some(k) = x.key.filter(|k| names.contains(*k))
                        && (x.block().is_some() || matches!(x.str(), Some("yes" | "no")))
                    {
                        o.entry(k.to_string()).or_insert(x.line);
                    }
                });
                let d = folder(f);
                o.into_iter().map(move |(k, l)| (d.clone(), k, format!("{}:{l}", f.rel)))
            })
            .collect()
    };
    let game: Set<String> = used(&s.game_common).into_iter().map(|x| x.0).collect();
    used(&s.common)
        .into_iter()
        .filter(|(d, ..)| !game.contains(d) && !PROVED.contains(&d.as_str()) && !OWN.iter().any(|o| d.starts_with(o)))
        .map(|(d, k, at)| issue("error", "early_trigger", &k, format!("common/{d} may load before scripted triggers"), at))
        .collect()
}

fn doctrines(s: &Stuff) -> Vec<Issue> {
    let mut out = vec![];
    for (k, at) in tops(&s.common, "common/religion/doctrine_types") {
        if k.bytes().any(|c| c.is_ascii_uppercase()) {
            out.push(issue("warning", "doctrine_capitals", &k, "the key has to be in small letters", at));
        }
    }
    for f in of(&s.common, "common/religion").filter(|f| f.rel.contains("/faith_types/") || f.rel.contains("/rite_types/") || f.rel.contains("/religion")) {
        let (n, _) = parse(&f.text);
        for t in &n {
            let (Some(k), Some(b)) = (t.key, t.block()) else { continue };
            let mut seen: Map<&str, u32> = Map::default();
            let list = b.iter().filter(|x| matches!(x.key, Some("doctrines" | "tenets"))).filter_map(|x| x.block()).flatten().filter_map(|x| Some((x.str()?, x.line)));
            let plain = b.iter().filter(|x| matches!(x.key, Some("doctrine" | "tenet"))).filter_map(|x| Some((x.str()?, x.line)));
            for (d, l) in list.chain(plain) {
                if seen.insert(d, l).is_some() {
                    out.push(issue("error", "doctrine_twice", k, format!("lists {d} twice"), format!("{}:{l}", f.rel)));
                }
            }
        }
    }
    out
}

fn regions(s: &Stuff) -> Vec<Issue> {
    let (w, mut out) = (s.w, vec![]);
    for f in load(&w.project().mod_path, "map_data/geographical_regions", "txt") {
        let (n, _) = parse(&f.text);
        for r in &n {
            let (Some(k), Some(b)) = (r.key, r.block()) else { continue };
            for x in b {
                let (Some(kind), Some(v)) = (x.key, x.block()) else { continue };
                let at = format!("{}:{}", f.rel, x.line);
                let items = v.iter().filter_map(|i| i.str());
                match kind {
                    "duchies" | "kingdoms" | "empires" | "hegemonies" if !v.is_empty() => out.push(issue("error", "region_titles", k, format!("lists {kind}"), at)),
                    "regions" => items.filter(|i| !w.regions.contains_key(*i)).for_each(|i| out.push(issue("error", "region_unknown", k, format!("no region {i}"), at.clone()))),
                    "counties" => items.filter(|i| w.title(i).is_none()).for_each(|i| out.push(issue("error", "region_county", k, format!("no county {i}"), at.clone()))),
                    _ => {}
                }
            }
        }
    }
    out
}

/// The road lines the game has drawn: which pairs of neighbours have one. Format as in tools/patch_day/lr_splines.py.
fn splines(f: &Path) -> Result<(Set<u64>, Vec<String>), String> {
    #[derive(PartialEq, Clone, Copy)]
    enum K {
        Word(u16),
        Num(u64),
    }
    let b = std::fs::read(f).map_err(|e| format!("{}: {e}", f.display()))?;
    let (mut i, mut o) = (0, vec![]);
    while i + 2 <= b.len() {
        let t = u16::from_le_bytes([b[i], b[i + 1]]);
        i += 2;
        let n = match t {
            0x0c | 0x0d | 0x14 => 4,
            0x29c => 8,
            _ => 0,
        };
        let Some(v) = b.get(i..i + n) else { return Err(format!("{} ends in the middle", f.display())) };
        o.push(if n == 0 { K::Word(t) } else { K::Num(v.iter().rev().fold(0, |a, x| a << 8 | *x as u64)) });
        i += n;
    }
    let (eq, open, close) = (K::Word(1), K::Word(3), K::Word(4));
    let part = |name: u16| -> Result<Map<u64, Vec<u64>>, String> {
        let bad = || format!("{}: the format is not the one known", f.display());
        let mut i = o.windows(4).position(|x| x[0] == K::Word(name) && x[1] == eq && x[2] == open && x[3] == open).ok_or_else(bad)? + 3;
        let mut r = Map::default();
        while o.get(i) == Some(&open) {
            let Some(K::Num(k)) = o.get(i + 3) else { return Err(bad()) };
            i += 7;
            let mut v = vec![];
            while let Some(K::Num(x)) = o.get(i) {
                v.push(*x);
                i += 1;
            }
            if o.get(i) != Some(&close) {
                return Err(bad());
            }
            i += 2;
            r.insert(*k, v);
        }
        Ok(r)
    };
    let (points, lines, pairs) = (part(1524)?, part(1525)?, part(1526)?);
    let mut broken = vec![];
    broken.extend(lines.iter().filter(|(_, v)| v.iter().any(|x| !points.contains_key(x))).map(|(k, _)| format!("line {k} names a point that is not there")));
    broken.extend(pairs.iter().filter(|(_, v)| v.iter().any(|x| !lines.contains_key(x))).map(|(k, _)| format!("pair {k} names a line that is not there")));
    Ok((pairs.into_keys().collect(), broken))
}

fn roads(s: &Stuff) -> Result<Vec<Issue>, String> {
    let w = s.w;
    let file = "gfx/map/spline_network/spline_network.splnet";
    let (pairs, broken) = splines(&w.project().mod_path.join(file))?;
    let mut out: Vec<_> = broken.into_iter().map(|t| issue("error", "road_lines", "", t, file.into())).collect();
    let has = |a: u64, b: u64| {
        const H: u64 = 1 << 23;
        let (a, b) = (a * 100, b * 100);
        [(a, b, 0), (a | H, b | H, 1), (a | H, b, 1), (a, b | H, 1), (a, b, 1)].iter().any(|(x, y, t)| pairs.contains(&((x.max(y) << 35) | (x.min(y) << 6) | t)))
    };
    // a duchy's market: the town it names, if that lies in it at the start, else the first one of its capital
    let mut town: Map<String, String> = Map::default();
    for f in of(&s.common, "common/landed_titles") {
        let (n, _) = parse(&f.text);
        walk(&n, &mut |x| {
            if let (Some(k), Some(b)) = (x.key, x.block())
                && let Some(m) = is_title(k).then(|| get(b, "market_capital")).flatten()
            {
                town.insert(k.into(), m.into());
            }
        });
    }
    let starts: Vec<_> = w.project().starts.iter().filter(|x| x.live).collect();
    let markets: Vec<Set<u32>> = starts
        .iter()
        .map(|x| {
            let st = State::at(w, x.date());
            let mut land: Map<u32, Vec<u32>> = Map::default();
            for c in w.counties() {
                if let Some(d) = st.over(w, c, 2) {
                    land.entry(d).or_default().push(c);
                }
            }
            land.iter()
                .filter_map(|(d, cs)| {
                    let d = &w.titles[*d as usize];
                    let named = town.get(&d.key).and_then(|b| w.title(b)).filter(|b| b.parent.is_some_and(|c| cs.contains(&c)));
                    let first = || {
                        let c = w.title_ix.get(d.capital.as_deref()?).filter(|c| cs.contains(c))?;
                        w.titles[*c as usize].children.first().map(|b| &w.titles[*b as usize])
                    };
                    named.or_else(first)?.province
                })
                .collect()
        })
        .collect();
    for f in of(&s.common, "common/roads/road_types") {
        let (n, _) = parse(&f.text);
        for r in &n {
            let (Some(k), Some(b)) = (r.key, r.block()) else { continue };
            let Some(l) = b.iter().find(|x| x.key == Some("provinces")).and_then(|x| x.block()) else { continue };
            let p: Vec<u32> = l.iter().filter_map(|x| x.str()?.parse().ok()).collect();
            let at = format!("{}:{}", f.rel, r.line);
            for x in p.windows(2).filter(|x| !has(x[0] as u64, x[1] as u64)) {
                out.push(issue("error", "road_no_line", k, format!("no line from {} to {}", x[0], x[1]), at.clone()));
            }
            for (st, m) in starts.iter().zip(&markets) {
                for e in [p.first(), p.last()].into_iter().flatten().filter(|e| !m.contains(e)) {
                    out.push(issue("error", "road_no_market", k, format!("{}: province {e} is no market", st.name), at.clone()));
                }
            }
        }
    }
    Ok(out)
}

fn governments(s: &Stuff) -> Vec<Issue> {
    let mut listed: Set<String> = Set::default();
    for f in of(&s.common, "common/defines") {
        let (n, _) = parse(&f.text);
        walk(&n, &mut |x| {
            if x.key == Some("GOVERNMENT_TYPES") {
                listed.extend(x.block().into_iter().flatten().filter_map(|v| v.str()).map(String::from));
            }
        });
    }
    let all = tops(&s.common, "common/governments");
    let have: Set<&str> = all.iter().map(|x| x.0.as_str()).collect();
    let mut out: Vec<_> = all.iter().filter(|(k, _)| k.ends_with("_government") && !listed.contains(k)).map(|(k, at)| issue("error", "government_unlisted", k, "not in GOVERNMENT_TYPES", at.clone())).collect();
    out.extend(listed.iter().filter(|k| !have.contains(k.as_str())).map(|k| issue("warning", "government_gone", k, "in GOVERNMENT_TYPES, but no such government", "common/defines".into())));
    out
}

fn cultures(s: &Stuff) -> Vec<Issue> {
    let have: Set<String> = files(&s.w.project().mod_path, "history/cultures", "txt").into_iter().filter_map(|(r, _)| Some(r.rsplit('/').next()?.trim_end_matches(".txt").to_string())).collect();
    let mut out = vec![];
    for f in of(&s.common, "common/culture/cultures") {
        let (n, _) = parse(&f.text);
        for c in &n {
            let (Some(k), Some(b)) = (c.key, c.block()) else { continue };
            let at = format!("{}:{}", f.rel, c.line);
            let mut gov = false;
            walk(b, &mut |x| gov |= x.str().is_some_and(|v| v.starts_with("lux_tradition_gov_")));
            if !gov {
                out.push(issue("warning", "culture_no_government", k, "no government tradition", at.clone()));
            }
            let h = get(b, "heritage").unwrap_or("");
            if !have.contains(k) && !have.contains(h) {
                out.push(issue("warning", "culture_no_history", k, format!("no file in history/cultures, nor one for {h}"), at));
            }
        }
    }
    out
}

fn arms(s: &Stuff) -> Vec<Issue> {
    let mut v: Vec<&File> = of(&s.common, "common/coat_of_arms/coat_of_arms").collect();
    v.sort_by(|a, b| a.name().cmp(b.name()));
    let mut first: Map<String, String> = Map::default();
    let mut out = vec![];
    for f in v {
        for n in &parse(&f.text).0 {
            let Some(k) = n.key.filter(|k| *k != "template" && !k.starts_with('@')) else { continue };
            let at = format!("{}:{}", f.rel, n.line);
            if let Some(t) = n.str().filter(|t| !first.contains_key(*t)) {
                out.push(issue("error", "arms_late", k, format!("borrows {t}, which is not loaded yet"), at.clone()));
                continue;
            }
            if let Some(o) = first.insert(k.into(), at.clone()) {
                out.push(issue("warning", "arms_twice", k, format!("first in {}", o.split(':').next().unwrap_or("")), at));
            }
        }
    }
    out
}

fn districts(s: &Stuff) -> Vec<Issue> {
    let mut of_building: BTreeMap<String, Vec<(String, String, String)>> = BTreeMap::new();
    for f in of(&s.common, "common/districts") {
        let (n, _) = parse(&f.text);
        for d in &n {
            let (Some(k), Some(b)) = (d.key, d.block()) else { continue };
            let list = b.iter().filter(|x| matches!(x.key, Some("buildings"))).filter_map(|x| x.block()).flatten().filter_map(|x| x.str());
            let mut here: Vec<&str> = get(b, "primary_building").into_iter().chain(list).collect();
            here.sort();
            here.dedup();
            for x in here {
                of_building.entry(x.into()).or_default().push((get(b, "type").unwrap_or("regular").into(), k.into(), format!("{}:{}", f.rel, d.line)));
            }
        }
    }
    of_building
        .into_iter()
        .filter(|(_, v)| v.iter().any(|x| x.0 != v[0].0))
        .map(|(b, v)| issue("error", "building_two_kinds", &b, v.iter().map(|x| format!("{} ({})", x.1, x.0)).collect::<Vec<_>>().join(", "), v[v.len() - 1].2.clone()))
        .collect()
}

fn else_if(s: &Stuff) -> Vec<Issue> {
    s.common
        .par_iter()
        .chain(&s.events)
        .filter(|f| f.text.contains("trigger_else_if"))
        .flat_map_iter(|f| {
            let mut o = vec![];
            else_if_look(&parse(&f.text).0, &f.rel, "", &mut o);
            o
        })
        .collect()
}
#[cfg(test)]
fn else_if_in(t: &str) -> Vec<Issue> {
    let mut o = vec![];
    else_if_look(&parse(t).0, "", "", &mut o);
    o
}
fn else_if_look(n: &[Node], f: &str, top: &str, out: &mut Vec<Issue>) {
    let mut open: Option<u32> = None;
    let mut close = |open: &mut Option<u32>| {
        if let Some(l) = open.take() {
            out.push(issue("error", "else_if_open", top, "trigger_else_if without a trigger_else after it", format!("{f}:{l}")));
        }
    };
    for x in n {
        match x.key {
            Some("trigger_else_if") => open = Some(x.line),
            Some("trigger_else") => open = None,
            _ => close(&mut open),
        }
    }
    close(&mut open);
    for x in n {
        if let Some(b) = x.block() {
            else_if_look(b, f, if top.is_empty() { x.key.unwrap_or("") } else { top }, out);
        }
    }
}

fn text_files(s: &Stuff) -> Vec<Issue> {
    let mut out = vec![];
    for f in &s.texts {
        let Some(t) = f.text.strip_prefix('\u{feff}') else {
            out.push(issue("error", "text_no_mark", &f.rel, "no byte order mark", f.rel.clone()));
            continue;
        };
        let head = t.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).unwrap_or("");
        let lang = f.name().trim_end_matches(".yml").rsplit_once("_l_").map_or("", |x| x.1);
        if lang.is_empty() {
            out.push(issue("error", "text_file_name", &f.rel, "the name has to end in _l_<language>.yml", f.rel.clone()));
        } else if head.is_empty() {
            out.push(issue("info", "text_empty", &f.rel, "nothing but comments", f.rel.clone()));
        } else if head.split('#').next().unwrap_or("").trim() != format!("l_{lang}:") {
            out.push(issue("error", "text_first_line", &f.rel, format!("begins with '{}', not with l_{lang}:", head.chars().take(40).collect::<String>()), f.rel.clone()));
        }
    }
    out
}

/// The game keeps texts by this hash of their key (MurmurHash3, 32 bits).
pub fn hash(k: &str) -> u32 {
    let d = k.as_bytes();
    let mix = |v: u32| v.wrapping_mul(0xcc9e2d51).rotate_left(15).wrapping_mul(0x1b873593);
    let (c, rest) = d.as_chunks::<4>();
    let mut h = c.iter().fold(0u32, |h, x| (h ^ mix(u32::from_le_bytes(*x))).rotate_left(13).wrapping_mul(5).wrapping_add(0xe6546b64));
    if !rest.is_empty() {
        h ^= mix(rest.iter().rev().fold(0, |a, x| a << 8 | *x as u32));
    }
    h ^= d.len() as u32;
    h = (h ^ (h >> 16)).wrapping_mul(0x85ebca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2ae35);
    h ^ (h >> 16)
}

fn text_keys(s: &Stuff) -> Vec<Issue> {
    let keys = |v: &[File]| -> Set<String> {
        v.par_iter()
            .flat_map_iter(|f| {
                let mut o = vec![];
                crate::world::loc_lines(&f.text, |k, _| o.push(k.to_string()));
                o
            })
            .collect::<Vec<_>>()
            .into_iter()
            .collect()
    };
    let english: Vec<File> = load(&s.w.project().game_path, "localization/english", "yml");
    let game = keys(&english);
    let ours = keys(&s.texts.iter().filter(|f| f.rel.contains("english")).map(|f| File { rel: f.rel.clone(), text: f.text.clone() }).collect::<Vec<_>>());
    let mut by: Map<u32, Vec<&str>> = Map::default();
    for k in game.union(&ours) {
        by.entry(hash(k)).or_default().push(k);
    }
    by.into_values()
        .filter(|v| v.len() > 1 && v.iter().any(|k| !game.contains(*k)))
        .map(|mut v| {
            v.sort();
            let mine = v.iter().find(|k| !game.contains(**k)).copied().unwrap_or(v[0]);
            issue("error", "text_same_hash", mine, format!("same hash as {}", v.iter().filter(|k| **k != mine).copied().collect::<Vec<_>>().join(", ")), String::new())
        })
        .collect()
}

fn decision_names(s: &Stuff) -> Vec<Issue> {
    let d: Set<String> = tops(&s.common, "common/decisions").into_iter().map(|x| x.0).collect();
    let rx = regex::Regex::new(r"\.Get(?:Definitive)?Name(?:NoTier)?(?:\]|\|)").unwrap();
    let mut out = vec![];
    for f in s.texts.iter().filter(|f| f.rel.contains("english")) {
        crate::world::loc_lines(&f.text, |k, t| {
            if d.contains(k) && rx.is_match(t) {
                out.push(issue("warning", "decision_link", k, "a title link in the name", f.rel.clone()));
            }
        });
    }
    out
}

fn leftovers(s: &Stuff) -> Vec<Issue> {
    let root = &s.w.project().mod_path;
    let more: Vec<File> = ["history", "gui", "map_data"].iter().flat_map(|d| load(root, d, if *d == "gui" { "gui" } else { "txt" })).collect();
    let who = regex::Regex::new(r#"\((?:Cameron|[Uu]ser|the user)(?:,? (?:\d{4}-)?\d{1,2}-\d{1,2})?(?:\)|: )"#).unwrap();
    s.common
        .par_iter()
        .chain(&s.events)
        .chain(&s.texts)
        .chain(&more)
        .flat_map_iter(|f| {
            let mut o = vec![];
            for (i, l) in f.text.lines().enumerate() {
                let at = || format!("{}:{}", f.rel, i + 1);
                if l.starts_with("<<<<<<< ") || l.starts_with(">>>>>>> ") {
                    o.push(issue("error", "merge_mark", &f.rel, "a merge was left half done", at()));
                }
                if f.rel.starts_with("localization") && l.contains('\u{a7}') {
                    o.push(issue("warning", "ck2_colour", &f.rel, "a CK2 colour code", at()));
                }
                let c = code_end(l);
                if c < l.len() && who.is_match(&l[c..]) {
                    o.push(issue("warning", "attribution", &f.rel, format!("names who asked: {}", l[c..].chars().take(70).collect::<String>()), at()));
                }
            }
            o
        })
        .collect()
}

fn sealed(s: &Stuff) -> Result<Vec<Issue>, String> {
    let st = port::status(s.w.project())?;
    let all = |v: &[String], level, kind, text: &str| -> Vec<Issue> { v.iter().map(|f| issue(level, kind, f, text, f.clone())).collect() };
    let mut out = all(&st.new, "warning", "game_new", "new in the game, not decided on");
    out.extend(all(&st.changed, "warning", "game_changed", "the game has changed it since our copy was made"));
    // windows and texts are not sealed: without our copy the game's own loads
    let (open, shut): (Vec<String>, Vec<String>) = st.missing.iter().cloned().partition(|f| f.starts_with("gui/") || f.starts_with("localization/"));
    out.extend(all(&shut, "error", "copy_missing", "the list says we have a copy, but there is none"));
    out.extend(all(&open, "info", "copy_missing", "no copy of ours, so the game's own loads"));
    out.extend(all(&st.gone, "info", "game_gone", "no longer in the game"));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hashes_as_the_game() {
        assert_eq!(hash("d_hyparchy_zeugitane_adj"), 0x07C267A8);
        assert_eq!(hash("LR_caesar_court_pp_gallia_latin"), 0x07C267A8);
    }
    #[test]
    fn chains() {
        let go = |t: &str| else_if_in(t).len();
        assert_eq!(go("a = { trigger_if = { } trigger_else_if = { } trigger_else = { } }"), 0);
        assert_eq!(go("a = { trigger_if = { } trigger_else_if = { } b = yes }"), 1);
        assert_eq!(go("a = { NOT = { trigger_if = { } trigger_else_if = { } } }"), 1);
    }
}
