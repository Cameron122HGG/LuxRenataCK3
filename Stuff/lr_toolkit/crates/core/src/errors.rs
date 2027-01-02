//! The game's error.log and ck3-tiger's reports, grouped so that one cause is one line.
use crate::{Map, Project};
use regex::Regex;
use serde::Serialize;
use std::{path::{Path, PathBuf}, sync::LazyLock};

#[derive(Serialize, Clone, Debug, Default)]
pub struct Group {
    pub level: String,
    pub kind: String,
    /// The message with names and numbers taken out.
    pub pattern: String,
    pub count: usize,
    pub first: String,
    /// "path:line" in the mod, most frequent first.
    pub places: Vec<String>,
}

static HEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[\d\d:\d\d:\d\d\]\[(\w)\]\[([^\]:]+)(?::\d+)?\]:\s?(.*)$").unwrap());
static VARY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"'[^']*'|"[^"]*"|\b\d[\w.]*\b|[\w/\\. -]+\.(?:txt|gui|yml|dds|asset)"#).unwrap());
static PLACE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"((?:common|events|history|gui|gfx|localization|map_data|music)/[^\n"':]+?\.\w+)(?:['"]?\s*(?:,|:)?\s*(?:near )?(?:line:?|:)\s*(\d+))?"#).unwrap()
});

pub fn read_log(path: &Path) -> Result<(usize, Vec<Group>), String> {
    let text = String::from_utf8_lossy(&std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?).into_owned();
    let mut items: Vec<(String, String, String)> = Vec::new();
    for l in text.lines() {
        if let Some(c) = HEAD.captures(l) {
            items.push((c[1].into(), c[2].into(), c[3].into()));
        } else if let Some(x) = items.last_mut().filter(|x| x.2.len() < 2000) {
            x.2.push('\n');
            x.2.push_str(l);
        }
    }
    let n = items.len();
    let mut g: Map<(String, String), (Group, Map<String, usize>)> = Map::default();
    for (lv, src, msg) in items {
        // "Script system error!" says nothing by itself: the cause is on the next line
        let head = msg.lines().take(if msg.lines().next().is_some_and(|l| l.trim_end().ends_with('!')) { 2 } else { 1 }).map(str::trim).collect::<Vec<_>>().join(" ");
        let pat = VARY.replace_all(&head, "…").trim().to_string();
        let e = g.entry((src.clone(), pat.clone())).or_insert_with(|| {
            let level = if lv == "E" { "error" } else { "warning" };
            (Group { level: level.into(), kind: src, pattern: pat, first: msg.clone(), ..Default::default() }, Map::default())
        });
        e.0.count += 1;
        for c in PLACE.captures_iter(&msg.replace('\\', "/")) {
            let p = c.get(2).map_or(c[1].to_string(), |l| format!("{}:{}", &c[1], l.as_str()));
            *e.1.entry(p).or_default() += 1;
        }
    }
    Ok((n, finish(g)))
}

fn finish<K>(g: Map<K, (Group, Map<String, usize>)>) -> Vec<Group> {
    let mut v: Vec<Group> = g
        .into_values()
        .map(|(mut x, p)| {
            let mut p: Vec<_> = p.into_iter().collect();
            p.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            x.places = p.into_iter().take(200).map(|x| x.0).collect();
            x
        })
        .collect();
    v.sort_by(|a, b| b.count.cmp(&a.count).then(a.pattern.cmp(&b.pattern)));
    v
}

/// Tiger's JSON reports in the project's folder, newest first. Running tiger itself stays a separate, deliberate step.
pub fn tiger_runs(p: &Project) -> Vec<PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(p.data(&p.tiger_folder))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|f| f.extension().is_some_and(|x| x == "json") && f.file_name().is_some_and(|n| n.to_string_lossy().starts_with("tiger")))
        .collect();
    v.sort_by_key(|f| std::cmp::Reverse(f.metadata().and_then(|m| m.modified()).ok()));
    v
}

/// Level, rule and message of one report, and where it is.
type Finding = ((String, String, String), String);

fn tiger_items(path: &Path) -> Result<Vec<Finding>, String> {
    let e = |x: String| format!("{}: {x}", path.display());
    let v: Vec<serde_json::Value> = serde_json::from_slice(&std::fs::read(path).map_err(|x| e(x.to_string()))?).map_err(|x| e(x.to_string()))?;
    let s = |x: &serde_json::Value, k: &str| x[k].as_str().unwrap_or("").to_string();
    Ok(v.iter()
        .map(|r| {
            let l = &r["locations"][0];
            ((s(r, "severity"), s(r, "key"), s(r, "message")), format!("{}:{}", s(l, "path").replace('\\', "/"), l["linenr"].as_u64().unwrap_or(0)))
        })
        .collect())
}

pub fn read_tiger(path: &Path) -> Result<(usize, Vec<Group>), String> {
    let it = tiger_items(path)?;
    Ok((it.len(), group(it)))
}

fn group(it: Vec<Finding>) -> Vec<Group> {
    let mut g: Map<(String, String), (Group, Map<String, usize>)> = Map::default();
    for ((lv, key, msg), place) in it {
        let pat = VARY.replace_all(&msg, "…").replace('`', "");
        let e = g
            .entry((key.clone(), pat.clone()))
            .or_insert_with(|| (Group { level: lv.to_lowercase(), kind: key, pattern: pat, first: msg, ..Default::default() }, Map::default()));
        e.0.count += 1;
        *e.1.entry(place).or_default() += 1;
    }
    finish(g)
}

/// What a newer run reports that an older one did not, and the reverse. Line numbers move, so they are not compared.
pub fn compare_tiger(old: &Path, new: &Path) -> Result<(Vec<Group>, Vec<Group>), String> {
    let (a, b) = (tiger_items(old)?, tiger_items(new)?);
    let key = |f: &Finding| (f.0.clone(), f.1.rsplit_once(':').map_or("", |x| x.0).to_string());
    let only = |a: &[Finding], b: &[Finding]| {
        let mut n: Map<_, i32> = Map::default();
        b.iter().for_each(|x| *n.entry(key(x)).or_default() += 1);
        let left: Vec<Finding> = a
            .iter()
            .filter(|x| {
                let c = n.entry(key(x)).or_default();
                *c -= 1;
                *c < 0
            })
            .cloned()
            .collect();
        group(left)
    };
    Ok((only(&b, &a), only(&a, &b)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn patterns() {
        let m = "Region 'LR_x' have multiple entries for the province '2949'";
        assert_eq!(VARY.replace_all(m, "…"), "Region … have multiple entries for the province …");
        let c = PLACE.captures("Error in file: common/decisions/a b.txt line: 12 (x)").unwrap();
        assert_eq!((&c[1], &c[2]), ("common/decisions/a b.txt", "12"));
    }
}
