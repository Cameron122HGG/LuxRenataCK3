//! Monad: is the sealed base current, and what does another mod need before it works on top of it.
use crate::{Map, Project, Set, World, calendar::shift_script, drafts::BOM, parse, project::save, world};
use rayon::prelude::*;
use regex::Regex;
use serde::Serialize;
use sha1::{Digest, Sha1};
use std::{path::{Path, PathBuf}, sync::LazyLock};

/// Folders whose files the sealed base takes over from the game.
pub const SEALED: &[&str] = &["common", "events", "history", "map_data"];
const OPEN: &[&str] = &["gui", "localization", "gfx", "music", "sound"];
/// In data files a base game title key means the mod's own renamed title; in behaviour files, the separate Vanilla set.
const DATA: &[&str] = &["common/province_terrain/", "map_data/", "common/coat_of_arms/", "common/culture/", "common/landed_titles/", "history/", "common/dynasties/", "common/bookmarks/"];

#[derive(Serialize, Clone, Debug, Default)]
pub struct Status {
    pub version: String,
    pub by_state: std::collections::BTreeMap<String, usize>,
    /// Game files the manifest has no answer for, files gone from the game, files the game changed since.
    pub new: Vec<String>,
    pub gone: Vec<String>,
    pub changed: Vec<String>,
    /// Marked as the mod's copy, but not there.
    pub missing: Vec<String>,
}

fn manifest(p: &Project) -> Result<(String, Map<String, String>, Map<String, String>), String> {
    let f = p.data(&p.manifest);
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&f).map_err(|e| format!("{}: {e}", f.display()))?).map_err(|e| e.to_string())?;
    let m = |k: &str, g: &dyn Fn(&serde_json::Value) -> Option<String>| v[k].as_object().into_iter().flatten().filter_map(|(k, x)| Some((k.clone(), g(x)?))).collect();
    Ok((
        v["vanilla_version"].as_str().unwrap_or("").into(),
        m("files", &|x| x.as_str().map(String::from)),
        m("bases", &|x| x["sha1"].as_str().map(String::from)),
    ))
}

pub fn status(p: &Project) -> Result<Status, String> {
    let (version, files, bases) = manifest(p)?;
    let mut s = Status { version, ..Default::default() };
    for v in files.values() {
        *s.by_state.entry(v.clone()).or_default() += 1;
    }
    // the game is three layers that load at the same paths
    let top = p.game_path.parent().unwrap_or(Path::new("."));
    let mut live: Map<String, PathBuf> = Map::default();
    for layer in [top.join("clausewitz"), top.join("jomini"), p.game_path.clone()] {
        for d in SEALED {
            for e in walkdir::WalkDir::new(layer.join(d)).into_iter().flatten().filter(|e| e.file_type().is_file()) {
                if let Ok(r) = e.path().strip_prefix(&layer) {
                    live.insert(r.to_string_lossy().replace('\\', "/"), e.into_path());
                }
            }
        }
    }
    if live.is_empty() {
        return Err(format!("No game files at {}", p.game_path.display()));
    }
    let text = |f: &str| matches!(f.rsplit('.').next(), Some("txt" | "yml" | "gui" | "json" | "csv"));
    s.new = live.keys().filter(|k| text(k) && !files.contains_key(*k)).cloned().collect();
    s.gone = files.keys().filter(|k| SEALED.iter().any(|d| k.starts_with(&format!("{d}/"))) && !live.contains_key(*k)).cloned().collect();
    s.changed = bases
        .par_iter()
        .filter(|(k, h)| live.get(*k).and_then(|f| std::fs::read(f).ok()).is_some_and(|b| format!("{:x}", Sha1::digest(&b)) != **h))
        .map(|x| x.0.clone())
        .collect();
    s.missing = files.iter().filter(|(k, v)| *v == "lr_copy" && !p.mod_path.join(k).exists()).map(|x| x.0.clone()).collect();
    for v in [&mut s.new, &mut s.gone, &mut s.changed, &mut s.missing] {
        v.sort();
    }
    Ok(s)
}

pub struct Renames {
    script: Map<String, String>,
    data: Map<String, String>,
    faiths: Map<String, String>,
    rites: Map<String, String>,
}

impl Renames {
    pub fn load(w: &World) -> Renames {
        let p = w.project();
        let read = |f: &Path| -> serde_json::Value { std::fs::read(f).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() };
        let flat = |v: &serde_json::Value| -> Vec<(String, String)> {
            v.as_object().into_iter().flatten().filter_map(|(a, b)| Some((a.clone(), b.as_str()?.to_string()))).filter(|(a, b)| a != b && !a.starts_with('_')).collect()
        };
        let all = |l: &[String]| -> Map<String, String> { l.iter().flat_map(|f| flat(&read(&p.data(f)))).collect() };
        // passes ran one after the other, so a key may have been renamed twice
        let mut maps: Vec<PathBuf> = parse::files(&p.workspace, &p.renames.faiths_rites, "json").into_iter().map(|x| x.1).filter(|f| f.file_name().is_some_and(|n| n.to_string_lossy().starts_with("rename_map"))).collect();
        maps.sort_by_key(|f| f.metadata().and_then(|m| m.modified()).ok());
        let chain = |kind: &str| {
            let mut out: Map<String, String> = Map::default();
            if p.renames.faiths_rites.is_empty() {
                return out;
            }
            for f in &maps {
                let step: Map<String, String> = flat(&read(f)[kind]).into_iter().collect();
                for v in out.values_mut() {
                    if let Some(n) = step.get(v) {
                        *v = n.clone();
                    }
                }
                for (a, b) in step {
                    out.entry(a).or_insert(b);
                }
            }
            out
        };
        let mut r = Renames { script: all(&p.renames.titles_script), data: all(&p.renames.titles_data), faiths: chain("faiths"), rites: chain("rites") };
        // the base game's landless titles the mod defines itself (heads of faith, orders, companies) keep their key
        let mut landed: Set<String> = Set::default();
        let mut seen: Set<String> = Set::default();
        for (_, _, v) in world::each(&p.vanilla_snapshot, "common/landed_titles", |n| {
            fn go(n: &[parse::Node], out: &mut Vec<(String, bool)>) -> bool {
                let mut any = false;
                for x in n {
                    if let (Some(k), Some(b)) = (x.key.filter(|k| world::is_title(k)), x.block()) {
                        let c = go(b, out) | k.starts_with("c_");
                        out.push((k.to_string(), c));
                        any |= c;
                    }
                }
                any
            }
            let mut v = Vec::new();
            go(n, &mut v);
            v
        }) {
            for (k, l) in v {
                if l {
                    landed.insert(k.clone());
                }
                seen.insert(k);
            }
        }
        r.script.retain(|k, _| !(seen.contains(k) && !landed.contains(k) && w.title(k).is_some()));
        r
    }
    pub fn count(&self) -> [usize; 4] {
        [self.script.len(), self.data.len(), self.faiths.len(), self.rites.len()]
    }
}

static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z_][\w-]*").unwrap());
static YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\bcurrent_year\s*(?:[<>!=?]=?)\s*)(\d{3,4})\b").unwrap());
static REF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(title|character):([\w-]+)").unwrap());

#[derive(Serialize, Clone, Debug, Default)]
pub struct PortFile {
    pub path: String,
    /// add, merge, by hand, off, asset
    pub action: &'static str,
    pub why: String,
    pub dates: usize,
    pub renamed: std::collections::BTreeMap<String, String>,
    /// Keys the base defines too: one of the two would win, silently.
    pub also_ours: Vec<String>,
    pub unknown: Vec<String>,
    pub conflicts: usize,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct PortReport {
    pub from: String,
    pub files: Vec<PortFile>,
    pub replace_paths: Vec<String>,
    pub notes: Vec<String>,
    pub out: String,
}

impl PortReport {
    pub fn count(&self, a: &str) -> usize {
        self.files.iter().filter(|f| f.action == a).count()
    }
}

/// Renames and dates in code only: comments and quoted text stay as the author wrote them.
fn convert(text: &str, rel: &str, r: &Renames, by: i32, f: &mut PortFile) -> String {
    let data = DATA.iter().any(|d| rel.starts_with(d));
    let titles = if data { &r.data } else { &r.script };
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let (code, rest) = line.split_at(parse::code_end(line));
        for (i, part) in code.split('"').enumerate() {
            if i > 0 {
                out.push('"');
            }
            if i % 2 == 1 {
                out.push_str(part);
                continue;
            }
            let mut last = 0;
            for m in WORD.find_iter(part) {
                let k = m.as_str();
                let pre = part[..m.start()].trim_end();
                if part[..m.start()].bytes().last().is_some_and(|c| c.is_ascii_digit() || matches!(c, b'.' | b'@' | b'$')) {
                    continue;
                }
                let after = |words: &[&str]| {
                    let p = pre.strip_suffix(':').or(pre.strip_suffix('=').map(|p| p.trim_end_matches('?').trim_end())).unwrap_or("");
                    words.iter().any(|w| p.ends_with(w) && !p[..p.len() - w.len()].bytes().last().is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_'))
                };
                let to = if world::is_title(k) {
                    titles.get(k)
                } else if after(&["faith", "religion"]) {
                    r.faiths.get(k).or_else(|| if data { r.rites.get(k) } else { None })
                } else if after(&["rite"]) {
                    r.rites.get(k)
                } else {
                    None
                };
                if let Some(to) = to {
                    out.push_str(&part[last..m.start()]);
                    out.push_str(to);
                    last = m.end();
                    f.renamed.insert(k.into(), to.clone());
                }
            }
            out.push_str(&part[last..]);
        }
        out.push_str(rest);
    }
    let (t, n) = shift_script(&out, by, -4000, 1999);
    let mut years = 0;
    let t = YEAR.replace_all(&t, |c: &regex::Captures| {
        let y: i32 = c[2].parse().unwrap_or(0);
        if y < 2000 {
            years += 1;
            format!("{}{}", &c[1], y + by)
        } else {
            c[0].to_string()
        }
    });
    f.dates = n + years;
    t.into_owned()
}

fn lf(s: &str) -> String {
    s.trim_start_matches('\u{feff}').replace("\r\n", "\n")
}

/// Works out what every file of `src` needs. With `out`, writes the converted mod there; `src` is never changed.
pub fn port(w: &World, src: &Path, out: Option<&Path>) -> Result<PortReport, String> {
    let p = w.project();
    if !src.is_dir() {
        return Err(format!("{} is not a folder", src.display()));
    }
    if let Some(o) = out {
        if o.starts_with(src) || o.starts_with(&p.mod_path) {
            return Err("The converted copy has to go outside both mods.".into());
        }
        if o.exists() && std::fs::read_dir(o).is_ok_and(|mut d| d.next().is_some()) {
            return Err(format!("{} is not empty. Choose a new folder.", o.display()));
        }
    }
    let (_, states, _) = manifest(p).unwrap_or_default();
    let ren = Renames::load(w);
    let by = p.calendar.offset;
    // what the mod defines itself is not unknown
    let own_t: Set<String> = world::each(src, "common/landed_titles", |n| {
        fn go(n: &[parse::Node], o: &mut Vec<String>) {
            for x in n {
                if let (Some(k), Some(b)) = (x.key.filter(|k| world::is_title(k)), x.block()) {
                    o.push(k.into());
                    go(b, o)
                }
            }
        }
        let mut v = Vec::new();
        go(n, &mut v);
        v
    })
    .into_iter()
    .flat_map(|x| x.2)
    .collect();
    let own_c: Set<String> = world::each(src, "history/characters", world::raw_people).into_iter().flat_map(|x| x.2).map(|c| c.key).collect();

    let mut rels: Vec<(String, PathBuf)> = SEALED.iter().chain(OPEN).flat_map(|d| walkdir::WalkDir::new(src.join(d)).into_iter().flatten()).filter(|e| e.file_type().is_file()).filter_map(|e| Some((e.path().strip_prefix(src).ok()?.to_string_lossy().replace('\\', "/"), e.into_path()))).collect();
    rels.sort();
    // top-level keys of our files, folder by folder, only where the mod has files
    let dirs: Set<String> = rels.iter().filter(|r| r.0.starts_with("common/") && r.0.ends_with(".txt")).filter_map(|r| r.0.rsplit_once('/').map(|x| x.0.to_string())).collect();
    let ours: Map<String, Map<String, String>> = dirs
        .into_par_iter()
        .map(|d| {
            let m = world::each(&p.mod_path, &d, |n| n.iter().filter(|x| x.block().is_some()).filter_map(|x| x.key.map(String::from)).collect::<Vec<_>>()).into_iter().flat_map(|(f, _, v)| v.into_iter().map(move |k| (k, f.clone()))).collect();
            (d, m)
        })
        .collect();

    let files: Result<Vec<PortFile>, String> = rels
        .par_iter()
        .map(|(rel, path)| {
            let mut f = PortFile { path: rel.clone(), ..Default::default() };
            let script = rel.ends_with(".txt") && SEALED.iter().any(|d| rel.starts_with(&format!("{d}/")));
            if !script && !(rel.ends_with(".yml") || rel.ends_with(".gui")) {
                f.action = "asset";
                if let Some(o) = out {
                    let to = o.join(rel);
                    std::fs::create_dir_all(to.parent().unwrap()).and_then(|_| std::fs::copy(path, &to)).map_err(|e| format!("{rel}: {e}"))?;
                }
                return Ok(f);
            }
            let raw = parse::read(path);
            let new = if script { convert(&raw, rel, &ren, by, &mut f) } else { raw.clone() };
            if script {
                let (n, _) = parse::parse(&new);
                let d = rel.rsplit_once('/').map_or("", |x| x.0);
                if let Some(m) = ours.get(d) {
                    f.also_ours = n.iter().filter(|x| x.block().is_some()).filter_map(|x| x.key).filter_map(|k| m.get(k).filter(|o| *o != rel).map(|o| format!("{k} ({o})"))).collect();
                }
                let code: String = new.lines().map(|l| &l[..parse::code_end(l)]).collect::<Vec<_>>().join("\n");
                let mut u: Vec<String> = REF.captures_iter(&code).filter(|c| if &c[1] == "title" { w.title(&c[2]).is_none() && !own_t.contains(&c[2]) } else { w.person(&c[2]).is_none() && !own_c.contains(&c[2]) }).map(|c| c[0].to_string()).collect();
                if rel.starts_with("history/titles/") {
                    u.extend(n.iter().filter_map(|x| x.key).filter(|k| world::is_title(k) && w.title(k).is_none() && !own_t.contains(*k)).map(|k| format!("title {k}")));
                }
                u.sort();
                u.dedup();
                f.unknown = u;
            }
            let base = p.vanilla_snapshot.join(rel);
            let our = p.mod_path.join(rel);
            let state = states.get(rel).map_or("", |s| s.as_str());
            let mut text = new;
            if matches!(state, "inert" | "monad_exclude") {
                f.action = "off";
                f.why = "the base switches this game file off on purpose".into();
            } else if our.exists() && base.exists() {
                // both changed the game's file: put the mod's changes onto the base's copy
                let mut skip = PortFile::default();
                let old = if script { convert(&parse::read(&base), rel, &ren, by, &mut skip) } else { parse::read(&base) };
                let o = parse::read(&our);
                if state == "dev_replaced" {
                    f.action = "by hand";
                    f.why = "the base wrote this file anew, so the mod's changes have no place to go by themselves".into();
                } else {
                    match merge(&lf(&o), &lf(&old), &lf(&text)) {
                        Ok((t, 0)) => {
                            f.action = "merge";
                            f.why = "changes put onto the base's copy of this game file".into();
                            text = t;
                        }
                        Ok((t, n)) => {
                            f.action = "by hand";
                            f.conflicts = n;
                            f.why = format!("{n} places where both changed the same lines");
                            text = t;
                        }
                        Err(e) => {
                            f.action = "by hand";
                            f.why = e;
                        }
                    }
                }
            } else if our.exists() {
                f.action = "by hand";
                f.why = "would replace one of the base's own files".into();
            } else if base.exists() && SEALED.iter().any(|d| rel.starts_with(&format!("{d}/"))) {
                f.action = "by hand";
                f.why = "a game file the base leaves out; it would bring that content back".into();
            } else {
                f.action = "add";
            }
            if let Some(o) = out {
                let to = if matches!(f.action, "add" | "merge") { o.join(rel) } else { o.join("_to_do_by_hand").join(rel) };
                save(&to, &(BOM.to_string() + text.trim_start_matches('\u{feff}')))?;
            }
            Ok(f)
        })
        .collect();
    let files = files?;

    let desc = parse::read(&src.join("descriptor.mod"));
    let (n, _) = parse::parse(&desc);
    let mut rep = PortReport {
        from: parse::get(&n, "name").unwrap_or("(no name)").into(),
        replace_paths: n.iter().filter(|x| x.key == Some("replace_path")).filter_map(|x| x.str().map(String::from)).collect(),
        files,
        ..Default::default()
    };
    if !rep.replace_paths.is_empty() {
        rep.notes.push("The mod empties whole folders (replace_path). The converted copy leaves those lines out, because they would empty the base too.".into());
    }
    if rep.files.iter().any(|f| f.path.starts_with("map_data/")) {
        rep.notes.push("The mod changes the map. Province numbers differ from the base's map, so this part needs the map tools, not a conversion.".into());
    }
    if let Some(o) = out {
        let d = format!("version=\"1.0\"\ntags={{ \"Total Conversion\" }}\nname=\"{} (for {})\"\nsupported_version=\"{}\"\ndependencies={{ \"{}\" }}\n", rep.from.replace('"', ""), p.name, parse::get(&n, "supported_version").unwrap_or("1.21.*"), base_name(p));
        save(&o.join("descriptor.mod"), &d)?;
        rep.out = o.display().to_string();
        save(&o.join("PORT_REPORT.json"), &serde_json::to_string_pretty(&rep).map_err(|e| e.to_string())?)?;
    }
    Ok(rep)
}

fn base_name(p: &Project) -> String {
    let t = parse::read(&p.mod_path.join("descriptor.mod"));
    parse::get(&parse::parse(&t).0, "name").unwrap_or(&p.name).to_string()
}

/// Three-way merge through git. Returns the text and the number of conflicts.
fn merge(ours: &str, base: &str, theirs: &str) -> Result<(String, usize), String> {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    if base == theirs {
        return Ok((ours.into(), 0));
    }
    if ours == base {
        return Ok((theirs.into(), 0));
    }
    let dir = std::env::temp_dir().join(format!("lrt_{}_{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let f = [("base_mod", ours), ("game", base), ("other_mod", theirs)].map(|(n, t)| {
        let p = dir.join(n);
        (std::fs::write(&p, t), p).1
    });
    let r = parse::quiet("git").current_dir(&dir).args(["merge-file", "-p", "--diff3", "base_mod", "game", "other_mod"]).output();
    let _ = f.iter().map(std::fs::remove_file).count();
    let _ = std::fs::remove_dir(&dir);
    let r = r.map_err(|e| format!("git is needed for merging: {e}"))?;
    match r.status.code() {
        // the exit code is the number of conflicts, up to 127
        Some(n @ 0..=127) => Ok((String::from_utf8_lossy(&r.stdout).into_owned(), n as usize)),
        _ => Err(format!("git could not merge this file: {}", String::from_utf8_lossy(&r.stderr).trim())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn m(v: &[(&str, &str)]) -> Map<String, String> {
        v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }
    #[test]
    fn converts_code_only() {
        let r = Renames { script: m(&[("k_france", "k_vanilla_france")]), data: m(&[("k_france", "k_warlord_france")]), faiths: m(&[("slavic_pagan", "rodnovery")]), rites: m(&[("slavic_pagan", "rodnovery_plock")]) };
        let mut f = PortFile::default();
        let s = "title:k_france = { faith = faith:slavic_pagan rite ?= slavic_pagan x = \"k_france\" } # k_france\ncurrent_year >= 1066 set = slavic_pagan k_france_adj\n";
        let t = convert(s, "events/a.txt", &r, 5000, &mut f);
        assert_eq!(t, "title:k_vanilla_france = { faith = faith:rodnovery rite ?= rodnovery_plock x = \"k_france\" } # k_france\ncurrent_year >= 6066 set = slavic_pagan k_france_adj\n");
        assert_eq!(convert("k_france = { 1066.1.1 = { } }", "history/titles/a.txt", &r, 5000, &mut f), "k_warlord_france = { 6066.1.1 = { } }");
    }
}
