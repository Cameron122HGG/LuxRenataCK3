//! Tools anybody can add: a JSON file with a question in it, no code and no rebuild.
//!
//! { "name": "Kings without a dynasty", "from": "titles", "at": "6066.1.1",
//!   "where": [["rank","is","k"], ["holder","present"], ["dynasty","missing"]],
//!   "show": ["key","name","holder_name"], "count_by": "rank" }
use crate::{Date, World, calendar, checks::Issue, history::State, lore, world};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Tool {
    #[serde(skip)]
    pub file: String,
    pub name: String,
    #[serde(default)]
    pub about: String,
    /// titles, characters, counties, lore, issues or files
    pub from: String,
    /// The date to read holders and borders at; the main start if empty.
    #[serde(default)]
    pub at: String,
    /// For files: a folder in the mod and a pattern each line has to match.
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub pattern: String,
    #[serde(default, rename = "where")]
    pub tests: Vec<Vec<String>>,
    #[serde(default)]
    pub show: Vec<String>,
    #[serde(default)]
    pub count_by: String,
}

pub const SOURCES: &[(&str, &[&str])] = &[
    ("titles", &["key", "name", "rank", "file", "capital", "landless", "set", "holder", "holder_name", "holder_made_up", "dynasty", "culture", "faith", "government", "liege", "de_jure", "top_ruler", "has_arms", "has_lore", "changes"]),
    ("counties", &["key", "name", "baronies", "holder", "holder_name", "top_ruler", "top_title", "duchy", "kingdom", "empire", "culture", "faith", "sets"]),
    ("characters", &["key", "name", "dynasty", "house", "culture", "faith", "female", "born", "died", "age", "father", "mother", "traits", "titles", "made_up", "file"]),
    ("lore", &["id", "year", "label", "title", "summary", "source", "regions", "era", "untold", "tags", "set_aside", "replaced_by", "text"]),
    ("issues", &["level", "kind", "key", "text", "place", "date"]),
    ("files", &["file", "line", "text"]),
];
pub const OPS: &[&str] = &["is", "not", "has", "starts", "matches", "over", "under", "present", "missing"];

#[derive(Serialize, Clone, Debug, Default)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

pub fn load_all(home: &Path) -> (Vec<Tool>, Vec<String>) {
    let (mut v, mut bad) = (Vec::new(), Vec::new());
    for (rel, p) in crate::parse::files(&home.join("tools"), "", "json") {
        match std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice::<Tool>(&b).map_err(|e| e.to_string())) {
            Ok(mut t) => {
                t.file = rel;
                v.push(t)
            }
            Err(e) => bad.push(format!("{rel}: {e}")),
        }
    }
    (v, bad)
}

enum Test {
    Is(String),
    Not(String),
    Has(String),
    Starts(String),
    Matches(Regex),
    Over(f64),
    Under(f64),
    Present,
    Missing,
}

impl Test {
    fn new(op: &str, v: &str) -> Result<Test, String> {
        let num = || match Date::key(v) {
            Some(d) => Ok(date_num(d)),
            None => v.parse().map_err(|_| format!("'{v}' is not a number or date")),
        };
        Ok(match op {
            "is" => Test::Is(v.into()),
            "not" => Test::Not(v.into()),
            "has" => Test::Has(v.to_lowercase()),
            "starts" => Test::Starts(v.into()),
            "matches" => Test::Matches(Regex::new(v).map_err(|e| e.to_string())?),
            "over" => Test::Over(num()?),
            "under" => Test::Under(num()?),
            "present" => Test::Present,
            "missing" => Test::Missing,
            _ => return Err(format!("'{op}' is not a test. Use one of: {}", OPS.join(", "))),
        })
    }
    fn ok(&self, s: &str) -> bool {
        let num = || Date::key(s).map(date_num).or_else(|| s.parse().ok());
        match self {
            Test::Is(v) => s == v,
            Test::Not(v) => s != v,
            Test::Has(v) => s.to_lowercase().contains(v),
            Test::Starts(v) => s.starts_with(v.as_str()),
            Test::Matches(r) => r.is_match(s),
            Test::Over(v) => num().is_some_and(|x| x > *v),
            Test::Under(v) => num().is_some_and(|x| x < *v),
            Test::Present => !s.is_empty(),
            Test::Missing => s.is_empty(),
        }
    }
}
fn date_num(d: calendar::Date) -> f64 {
    d.0 as f64 + d.1 as f64 / 13. + d.2 as f64 / 500.
}

fn yes(b: bool) -> String {
    if b { "yes" } else { "no" }.into()
}

pub fn run(w: &World, t: &Tool, issues: &dyn Fn() -> Vec<Issue>) -> Result<Table, String> {
    let (_, fields) = SOURCES.iter().find(|s| s.0 == t.from).ok_or_else(|| format!("'{}' is not a source. Use one of: {}", t.from, SOURCES.iter().map(|s| s.0).collect::<Vec<_>>().join(", ")))?;
    let known = |f: &str| if fields.contains(&f) { Ok(()) } else { Err(format!("{} has no field '{f}'. It has: {}", t.from, fields.join(", "))) };
    let mut tests = Vec::new();
    for x in &t.tests {
        let (Some(f), Some(op)) = (x.first(), x.get(1)) else { return Err("a test needs a field and a comparison".into()) };
        known(f)?;
        tests.push((f.clone(), Test::new(op, x.get(2).map_or("", |s| s))?));
    }
    let show: Vec<String> = if t.show.is_empty() { fields.iter().take(4).map(|s| s.to_string()).collect() } else { t.show.clone() };
    show.iter().try_for_each(|f| known(f))?;
    if !t.count_by.is_empty() {
        known(&t.count_by)?;
    }
    let date = if t.at.is_empty() { w.project().main_start() } else { w.project().calendar.read(&t.at).ok_or_else(|| format!("'{}' is not a date", t.at))? };

    let mut rows = Vec::new();
    let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
    let mut take = |get: &dyn Fn(&str) -> String| {
        if tests.iter().all(|(f, x)| x.ok(&get(f))) {
            if t.count_by.is_empty() { rows.push(show.iter().map(|f| get(f)).collect()) } else { *counts.entry(get(&t.count_by)).or_default() += 1 }
        }
    };
    match t.from.as_str() {
        "titles" | "counties" => {
            let s = State::at(w, date);
            let (lay, _) = crate::sets::layouts(w);
            let mut set_of: crate::Map<&str, Vec<&str>> = Default::default();
            let mut sets_on: crate::Map<u32, Vec<&str>> = Default::default();
            for (k, ranks) in &lay {
                for (ti, cs) in ranks.values().flatten() {
                    set_of.entry(ti).or_default().push(k);
                    for c in cs {
                        let v = sets_on.entry(*c).or_default();
                        if v.last() != Some(&k.as_str()) {
                            v.push(k)
                        }
                    }
                }
            }
            let key = |i: Option<u32>| i.map(|i| w.titles[i as usize].key.clone()).unwrap_or_default();
            let ids: Vec<u32> = if t.from == "counties" { w.counties() } else { w.title_ix.values().copied().collect() };
            let mut ids: Vec<_> = ids.into_iter().filter(|i| t.from == "counties" || !w.titles[*i as usize].key.starts_with("b_")).collect();
            ids.sort();
            for i in ids {
                let x = &w.titles[i as usize];
                let h = s.holder[i as usize];
                let who = h.map(|h| s.who[h as usize].as_str()).unwrap_or("");
                let p = w.person(who);
                take(&|f| match f {
                    "key" => x.key.clone(),
                    "name" => w.text(&x.key).unwrap_or_default(),
                    "rank" => x.key[..1].into(),
                    "file" => w.at(x.file, x.line),
                    "capital" => x.capital.clone().unwrap_or_default(),
                    "landless" => yes(x.landless),
                    "set" => set_of.get(x.key.as_str()).map(|v| v.join(" ")).unwrap_or_default(),
                    "sets" => sets_on.get(&i).map(|v| v.join(" ")).unwrap_or_default(),
                    "holder" => who.into(),
                    "holder_name" => if who.is_empty() { String::new() } else { w.person_name(who) },
                    "holder_made_up" => yes(p.is_some_and(|p| w.project().is_filler(&w.files[p.file as usize]))),
                    "dynasty" => p.map(|p| if p.house.is_empty() { p.dynasty.clone() } else { p.house.clone() }).unwrap_or_default(),
                    "culture" if t.from == "counties" => w.county_people(i, date).0,
                    "faith" if t.from == "counties" => w.county_people(i, date).1,
                    "culture" => p.map(|p| p.culture.clone()).unwrap_or_default(),
                    "faith" => p.map(|p| p.faith.clone()).unwrap_or_default(),
                    "government" => s.government[i as usize].clone().unwrap_or_default(),
                    "liege" => key(s.liege[i as usize]),
                    "de_jure" => key(s.de_jure[i as usize]),
                    "top_ruler" => h.map(|h| s.who[s.top(h) as usize].clone()).unwrap_or_default(),
                    "top_title" => h.map(|h| key(s.primary(s.top(h)))).unwrap_or_default(),
                    "duchy" => key(s.over(w, i, 2)),
                    "kingdom" => key(s.over(w, i, 3)),
                    "empire" => key(s.over(w, i, 4)),
                    "baronies" => x.children.len().to_string(),
                    "has_arms" => yes(w.arms.contains(&x.key)),
                    "has_lore" => yes(w.loc.contains_key(&format!("{}_lore", x.key))),
                    _ => w.hist[i as usize].iter().filter(|e| e.holder.is_some()).count().to_string(),
                });
            }
        }
        "characters" => {
            let s = State::at(w, date);
            for p in &w.people {
                let d = |x: Option<Date>| x.map(|d| d.to_string()).unwrap_or_default();
                take(&|f| match f {
                    "key" => p.key.clone(),
                    "name" => w.name(&p.name),
                    "dynasty" => p.dynasty.clone(),
                    "house" => p.house.clone(),
                    "culture" => p.culture.clone(),
                    "faith" => p.faith.clone(),
                    "female" => yes(p.female),
                    "born" => d(p.birth),
                    "died" => d(p.death),
                    "age" => p.birth.filter(|b| *b <= date && p.death.is_none_or(|x| x > date)).map(|b| date.years_since(b).to_string()).unwrap_or_default(),
                    "father" => p.father.clone(),
                    "mother" => p.mother.clone(),
                    "traits" => p.traits.join(" "),
                    "titles" => s.who_ix.get(&p.key).map(|h| s.held[*h as usize].iter().map(|t| w.titles[*t as usize].key.as_str()).collect::<Vec<_>>().join(" ")).unwrap_or_default(),
                    "made_up" => yes(w.project().is_filler(&w.files[p.file as usize])),
                    _ => w.at(p.file, p.line),
                });
            }
        }
        "lore" => {
            for e in lore::load(w)? {
                take(&|f| match f {
                    "id" => e.id.clone(),
                    "year" => e.year.to_string(),
                    "label" => e.label.clone(),
                    "title" => e.title.clone(),
                    "summary" => e.summary.clone(),
                    "source" => e.source.clone(),
                    "regions" => e.regions.join(" "),
                    "era" => e.era.clone(),
                    "untold" => yes(e.untold),
                    "set_aside" => e.aside.clone(),
                    "replaced_by" => e.replaced_by.join(" "),
                    "text" => e.text.clone(),
                    _ => e.tags.join(", "),
                });
            }
        }
        "issues" => {
            for e in issues() {
                take(&|f| match f {
                    "level" => e.level.into(),
                    "kind" => e.kind.into(),
                    "key" => e.key.clone(),
                    "text" => e.text.clone(),
                    "place" => e.place.clone(),
                    _ => e.date.clone(),
                });
            }
        }
        _ => {
            if t.folder.is_empty() || t.pattern.is_empty() || t.folder.contains("..") {
                return Err("a files tool needs a folder of the mod and a pattern".into());
            }
            let r = Regex::new(&t.pattern).map_err(|e| e.to_string())?;
            for ext in ["txt", "yml", "gui"] {
                for (rel, p) in crate::parse::files(&w.project().mod_path, &t.folder, ext) {
                    for (n, l) in crate::parse::read(&p).lines().enumerate().filter(|l| r.is_match(l.1)) {
                        take(&|f| match f {
                            "file" => rel.clone(),
                            "line" => (n + 1).to_string(),
                            _ => l.trim().into(),
                        });
                    }
                }
            }
        }
    }
    if t.count_by.is_empty() {
        return Ok(Table { columns: show, rows });
    }
    let mut c: Vec<_> = counts.into_iter().collect();
    c.sort_by_key(|x| std::cmp::Reverse(x.1));
    Ok(Table { columns: vec![t.count_by.clone(), "count".into()], rows: c.into_iter().map(|(a, n)| vec![a, n.to_string()]).collect() })
}

impl Table {
    pub fn csv(&self) -> String {
        let q = |s: &String| if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.clone() };
        let line = |v: &Vec<String>| v.iter().map(q).collect::<Vec<_>>().join(",") + "\n";
        "\u{feff}".to_string() + &line(&self.columns) + &self.rows.iter().map(line).collect::<String>()
    }
}

/// Used by the app's editor to offer a first set of columns.
pub fn fields(from: &str) -> &'static [&'static str] {
    SOURCES.iter().find(|s| s.0 == from).map_or(&[], |s| s.1)
}
pub use world::tier as rank;
