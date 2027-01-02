//! Title sets in the making: kingdoms of whole duchies, a crown over them, who has the right, words, gift, arms and texts.
//! A draft is a JSON file in drafts/sets. `check` says what is missing; `row` is what the builders in tools/new_sets read.
use crate::{Map, Project, Set, World, history::State, map::Raster, parse, project::{safe_name, save}, sets};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::PathBuf};

/// Where the wizard finds things, in the project file. Without it the wizard draws and checks, but cannot build.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Look {
    /// File that says which duchy each county belongs to in the ordinary layout, and the mark that says so.
    pub duchies: String,
    pub duchy_mark: String,
    /// Prefix left off the duchies in the builders' rows.
    pub duchy_prefix: String,
    /// Share of a kingdom's counties a ruler needs to restore it.
    pub share: f32,
    pub library: String,
    pub pictures: String,
    /// The builders: script that runs them all, folder for rows, file with the version of the layouts.
    pub run: String,
    pub rows: String,
    pub version: String,
    /// Folders of the workspace the builders need beside those Git knows, and the folders Git is asked for.
    pub folders: Vec<String>,
    pub extra: Vec<String>,
    /// Other folders they write to, for backups of their own: kept inside the copies too.
    pub elsewhere: Vec<String>,
    /// Where the builders believe mod and workspace to be; empty: where they are.
    pub said_mod: String,
    pub said_workspace: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Kingdom {
    pub key: String,
    pub name: String,
    pub adjective: String,
    pub color: [u8; 3],
    /// County, with c_.
    pub seat: String,
    pub duchies: Vec<String>,
    /// Emblem of its arms.
    pub charge: String,
    /// One sentence under the title.
    pub lore: String,
    /// The first words of its decision.
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Gift {
    pub icon: String,
    pub most: u32,
    pub modifiers: BTreeMap<String, f64>,
    pub name: String,
    /// What it does, in words.
    pub short: String,
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Arms {
    pub band: String,
    pub sign: String,
    pub second: String,
    pub emblem: String,
    pub count: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Draft {
    pub key: String,
    pub name: String,
    pub author: String,
    pub sources: String,
    pub group: String,
    pub group_name: String,
    pub era: String,
    /// From this day on the decisions show.
    pub date: String,
    pub folder: String,
    pub picture: String,
    /// heritage:x, culture:x or faith:x
    pub right: Vec<String>,
    pub about: String,
    pub kingdoms: Vec<Kingdom>,
    /// An existing title, or empty for one of its own.
    pub crown_title: String,
    pub crown: String,
    pub crown_adjective: String,
    pub crown_seat: String,
    pub crown_color: [u8; 3],
    /// Kingdoms of which one has to be among the three.
    pub need: Vec<String>,
    /// Kingdom, king, queen, empire, emperor, empress; empty for the ordinary words.
    pub words: [String; 6],
    pub throne: String,
    pub crown_decision: String,
    pub crown_text: String,
    pub crown_confirm: String,
    pub done: String,
    pub peoples: String,
    pub join_text: String,
    pub gift: Gift,
    pub arms: Arms,
}

impl Default for Draft {
    fn default() -> Self {
        Draft {
            key: String::new(), name: String::new(), author: String::new(), sources: String::new(), group: String::new(), group_name: String::new(),
            era: "medieval".into(), date: "5936.1.1".into(), folder: String::new(), picture: "LR_temp_realm".into(), right: vec![], about: String::new(), kingdoms: vec![],
            crown_title: String::new(), crown: String::new(), crown_adjective: String::new(), crown_seat: String::new(), crown_color: [150, 120, 60], need: vec![], words: Default::default(),
            throne: String::new(), crown_decision: String::new(), crown_text: String::new(), crown_confirm: String::new(), done: String::new(), peoples: String::new(), join_text: String::new(),
            gift: GIFTS[0].gift(), arms: Arms { band: "red".into(), sign: "yellow".into(), second: "white".into(), emblem: String::new(), count: 1 },
        }
    }
}

pub const COLOURS: [&str; 9] = ["red", "blue", "green", "yellow", "white", "black", "purple", "orange", "brown"];
pub const WORDS: [&str; 6] = ["Kingdom", "King", "Queen", "Great kingdom", "Great king", "Great queen"];

pub struct Ready {
    pub about: &'static str,
    icon: &'static str,
    most: u32,
    mods: &'static [(&'static str, f64)],
}
impl Ready {
    pub fn gift(&self) -> Gift {
        Gift { icon: self.icon.into(), most: self.most, modifiers: self.mods.iter().map(|m| (m.0.to_string(), m.1)).collect(), short: self.about.into(), ..Default::default() }
    }
}
/// Gifts of the size the sets in the game have: what one restored kingdom gives.
pub const GIFTS: &[Ready] = &[
    Ready { about: "+2% taxes from vassals", icon: "economy", most: 5, mods: &[("vassal_tax_contribution_mult", 0.02)] },
    Ready { about: "+3% levies from vassals", icon: "martial", most: 5, mods: &[("vassal_levy_contribution_mult", 0.03)] },
    Ready { about: "+3 opinion of rulers of other cultures", icon: "social", most: 5, mods: &[("different_culture_opinion", 3.)] },
    Ready { about: "+2 opinion of direct vassals", icon: "social", most: 5, mods: &[("direct_vassal_opinion", 2.)] },
    Ready { about: "+4 vassal limit", icon: "family", most: 5, mods: &[("vassal_limit", 4.)] },
    Ready { about: "+4% knight effectiveness", icon: "prowess", most: 5, mods: &[("knight_effectiveness_mult", 0.04)] },
    Ready { about: "-4% cost of mercenaries", icon: "martial", most: 5, mods: &[("mercenary_hire_cost_mult", -0.04)] },
    Ready { about: "+1 advantage when defending", icon: "outdoors", most: 4, mods: &[("defender_advantage", 1.)] },
    Ready { about: "+1 advantage in hills, +4% speed at sea", icon: "compass", most: 5, mods: &[("hills_advantage", 1.), ("naval_movement_speed_mult", 0.04)] },
    Ready { about: "+1 advantage in mountains, +3% monthly piety", icon: "rock", most: 4, mods: &[("mountains_advantage", 1.), ("monthly_piety_gain_mult", 0.03)] },
    Ready { about: "+6% speed in winter, +1 advantage in forest", icon: "horse", most: 5, mods: &[("winter_movement_speed", 0.06), ("forest_advantage", 1.)] },
    Ready { about: "+5% raid speed, levies return 5% faster", icon: "horse", most: 4, mods: &[("raid_speed", 0.05), ("levy_reinforcement_rate", 0.05)] },
    Ready { about: "+3% heavy cavalry damage and toughness", icon: "horse", most: 5, mods: &[("heavy_cavalry_damage_mult", 0.03), ("heavy_cavalry_toughness_mult", 0.03)] },
    Ready { about: "+4% monthly piety", icon: "learning", most: 5, mods: &[("monthly_piety_gain_mult", 0.04)] },
    Ready { about: "+6% garrisons", icon: "rock", most: 5, mods: &[("garrison_size", 0.06)] },
    Ready { about: "+2% army speed, levies return 5% faster", icon: "martial", most: 4, mods: &[("movement_speed", 0.02), ("levy_reinforcement_rate", 0.05)] },
    Ready { about: "+5% speed at sea, +4% income from trade", icon: "trade_goods", most: 4, mods: &[("naval_movement_speed_mult", 0.05), ("monthly_income_from_trade_mult", 0.04)] },
    Ready { about: "12% less attrition in the desert, levies return 4% faster", icon: "travel", most: 5, mods: &[("desert_attrition_mult", -0.12), ("levy_reinforcement_rate", 0.04)] },
];

/// What the mod offers for the pick lists, and the land in its ordinary duchies.
#[derive(Default)]
pub struct Stock {
    /// duchy -> counties, county -> duchy
    pub land: BTreeMap<String, Vec<u32>>,
    pub of: Map<u32, String>,
    pub heritages: Vec<String>,
    /// culture -> heritage
    pub cultures: BTreeMap<String, String>,
    pub faiths: Vec<String>,
    pub modifiers: Set<String>,
    pub emblems: BTreeMap<String, PathBuf>,
    pub pictures: Vec<String>,
    pub icons: Set<String>,
    pub eras: Vec<(String, String)>,
    pub groups: Vec<(String, String)>,
    pub sets: Set<String>,
    /// Rows the wizard wrote before.
    pub built: BTreeMap<String, Value>,
    pub sorts: Set<i64>,
    /// Counties that lie in some set already, and in which.
    pub taken: Map<u32, Vec<String>>,
}

impl Stock {
    pub fn load(w: &World) -> Stock {
        let p = w.project();
        let l = &p.set_wizard;
        let root = &p.mod_path;
        let mut s = Stock::default();
        // title:c_x = { set_variable = { name = MARK value = title:d_y } }
        for n in &parse::parse(&parse::read(&root.join(&l.duchies))).0 {
            marks(n, &l.duchy_mark, w, &mut s);
        }
        s.land.values_mut().for_each(|v| v.sort());
        for (_, f) in parse::files(root, "common/culture/cultures", "txt") {
            for n in &parse::parse(&parse::read(&f)).0 {
                if let (Some(k), Some(h)) = (n.key, n.block().and_then(|b| parse::get(b, "heritage"))) {
                    s.cultures.insert(k.into(), h.into());
                }
            }
        }
        s.heritages = s.cultures.values().cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        for (_, f) in parse::files(root, "common/religion/religion_types", "txt") {
            for r in &parse::parse(&parse::read(&f)).0 {
                for x in r.block().into_iter().flatten().filter(|x| x.key == Some("faiths")).filter_map(|x| x.block()).flatten() {
                    s.faiths.extend(x.key.filter(|_| x.block().is_some()).map(String::from));
                }
            }
        }
        for (_, f) in parse::files(root, "common/religion/faith_types", "txt") {
            s.faiths.extend(parse::parse(&parse::read(&f)).0.iter().filter(|n| n.block().is_some()).filter_map(|n| n.key).map(String::from));
        }
        s.faiths.sort();
        s.faiths.dedup();
        for (_, f) in parse::files(root, "common/modifiers", "txt") {
            for n in &parse::parse(&parse::read(&f)).0 {
                s.modifiers.extend(n.block().into_iter().flatten().filter_map(|x| x.key).map(String::from));
            }
        }
        let stem = |f: &str| f.rsplit('/').next().unwrap_or("").trim_end_matches(".dds").to_string();
        for r in [&p.game_path, root] {
            s.emblems.extend(parse::files(r, "gfx/coat_of_arms/colored_emblems", "dds").into_iter().map(|(f, p)| (stem(&f), p)));
            s.icons.extend(parse::files(r, "gfx/interface/icons/modifiers", "dds").into_iter().filter_map(|(f, _)| Some(stem(&f).strip_suffix("_positive")?.to_string())));
        }
        s.pictures = parse::files(root, "gfx/interface/illustrations/decisions", "dds").into_iter().map(|x| stem(&x.0)).filter(|n| l.pictures.is_empty() || n.starts_with(&l.pictures)).collect();
        let reg: Value = std::fs::read(p.data(&p.registry)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        s.eras = reg["eras"].as_array().into_iter().flatten().filter_map(|e| Some((e["id"].as_str()?.into(), e["name"].as_str()?.into()))).collect();
        s.groups = reg["groups"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.into()))).collect();
        s.sets = reg["collections"].as_object().into_iter().flatten().map(|x| x.0.clone()).collect();
        for (_, f) in parse::files(&p.data(&l.rows), "", "json") {
            if let Some(v) = std::fs::read(&f).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
                s.built.insert(f.file_stem().unwrap_or_default().to_string_lossy().into_owned(), v);
            }
        }
        for (_, f) in parse::files(root, "common/decision_group_types", "txt") {
            for n in &parse::parse(&parse::read(&f)).0 {
                s.sorts.extend(n.block().and_then(|b| parse::get(b, "sort_order")).and_then(|x| x.parse::<i64>().ok()));
            }
        }
        for (k, ranks) in sets::layouts(w).0 {
            let c: Set<u32> = ranks.values().flat_map(|m| m.values()).flatten().copied().collect();
            s.sets.insert(k.clone());
            // the ordinary layout is no set to compete with
            if c.len() < s.of.len() * 9 / 10 {
                c.into_iter().for_each(|c| s.taken.entry(c).or_default().push(k.clone()));
            }
        }
        s
    }
    pub fn counties(&self, k: &Kingdom) -> Vec<u32> {
        let mut v: Vec<u32> = k.duchies.iter().filter_map(|d| self.land.get(d)).flatten().copied().collect();
        v.sort();
        v.dedup();
        v
    }
}

fn marks(n: &parse::Node, mark: &str, w: &World, s: &mut Stock) {
    let Some(b) = n.block() else { return };
    if let Some(c) = n.key.and_then(|k| k.strip_prefix("title:")).and_then(|c| w.title_ix.get(c)) {
        for v in b.iter().filter(|x| x.key == Some("set_variable")).filter_map(|x| x.block()) {
            if let (Some(m), Some(d)) = (parse::get(v, "name"), parse::get(v, "value").and_then(|d| d.strip_prefix("title:"))) {
                if m == mark && s.of.insert(*c, d.into()).is_none() {
                    s.land.entry(d.into()).or_default().push(*c);
                }
            }
        }
    }
    b.iter().for_each(|x| marks(x, mark, w, s));
}

/// A name as a key: small letters, accents dropped.
pub fn slug(s: &str) -> String {
    let mut o = String::new();
    for c in s.to_lowercase().chars() {
        let c = match c {
            'a'..='z' | '0'..='9' => c,
            'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
            'ç' | 'ć' | 'č' => 'c',
            'è'..='ë' | 'ē' | 'ę' | 'ě' | 'ė' => 'e',
            'ì'..='ï' | 'ī' | 'ı' => 'i',
            'ñ' | 'ń' | 'ň' => 'n',
            'ò'..='ö' | 'ō' | 'ő' | 'ø' => 'o',
            'ù'..='ü' | 'ū' | 'ů' | 'ű' => 'u',
            'ý' | 'ÿ' => 'y',
            'š' | 'ś' | 'ş' => 's',
            'ž' | 'ź' | 'ż' => 'z',
            'ł' => 'l',
            'ḥ' | 'ḫ' => 'h',
            'ṭ' | 'ţ' | 'ț' => 't',
            '\'' | '’' | 'ʿ' | 'ʾ' => continue,
            _ => '_',
        };
        if c != '_' || !(o.is_empty() || o.ends_with('_')) {
            o.push(c);
        }
    }
    o.trim_matches('_').trim_start_matches("the_").to_string()
}
fn is_key(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') && !s.ends_with('_') && !s.contains("__")
}
/// Text from elsewhere: one line, without signs the game would read as script.
fn plain(v: &Value, most: usize) -> String {
    let s: String = v.as_str().unwrap_or("").chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(|c| !"[]$#\"\\{}<>@|".contains(*c) && !c.is_control()).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect()
}
fn the(n: &str) -> String {
    if n.to_lowercase().starts_with("the ") { n.into() } else { format!("the {n}") }
}
fn join(v: &[String]) -> String {
    match v {
        [] => String::new(),
        [a] => a.clone(),
        [a @ .., z] => format!("{} and {z}", a.join(", ")),
    }
}

/// A file from a fan or a friend, in the format the library gives out.
pub fn read_shared(b: &[u8]) -> Result<Draft, String> {
    if b.len() > 200_000 {
        return Err("The file is larger than 200 KB.".into());
    }
    let b = b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b);
    let v: Value = serde_json::from_slice(b).map_err(|e| format!("The file cannot be read: {e}"))?;
    if v["format"] != "lux-renata-title-set" {
        return Err("This is not a Lux Renata title set file.".into());
    }
    if v["version"] != 1 {
        return Err("This version of the format is not known here.".into());
    }
    let mut d = from_land(&plain(&v["name"], 60), v["kingdoms"].as_array().map_or(&[][..], |v| v));
    d.author = plain(&v["author"], 40);
    d.about = plain(&v["about"], 900);
    d.sources = plain(&v["sources"], 400);
    let r = plain(&v["right"], 200);
    if !r.is_empty() {
        d.sources = format!("{}{}Right, in the sender's words: {r}", d.sources, if d.sources.is_empty() { "" } else { " | " });
    }
    d.crown = plain(&v["crown"], 60);
    Ok(d)
}

fn from_land(name: &str, land: &[Value]) -> Draft {
    let mut d = Draft { name: name.into(), key: slug(name), ..Default::default() };
    for (i, k) in land.iter().take(25).enumerate() {
        let n = plain(&k["name"], 60);
        // names stand inside sentences: "the lands of the Tatars"
        let n = n.strip_prefix("The ").map_or(n.clone(), |x| format!("the {x}"));
        let du: Vec<String> = k["duchies"].as_array().into_iter().flatten().take(80).map(|x| plain(x, 80)).filter(|x| x.starts_with("d_")).collect();
        d.kingdoms.push(Kingdom { key: slug(&n), name: n, adjective: plain(&k["adjective"], 60), color: colour(i), seat: plain(&k["seat"], 80), duchies: du, lore: plain(&k["lore"], 300), ..Default::default() });
    }
    d
}

/// Entry of the library: what was decided once, and its division where one is drawn.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub region: String,
    pub from: i32,
    pub to: i32,
    pub status: String,
    pub what: String,
    pub src: String,
    #[serde(rename = "use")]
    pub use_: String,
    pub care: String,
    pub check: String,
    pub land: Vec<Value>,
}
impl Entry {
    pub fn draft(&self) -> Draft {
        let mut d = from_land(&self.name, &self.land);
        d.sources = self.src.clone();
        d.about = self.what.clone();
        d
    }
}
pub fn library(p: &Project) -> Vec<Entry> {
    std::fs::read(p.data(&p.set_wizard.library)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Colours far enough apart for neighbours, calm as the map's.
pub fn colour(i: usize) -> [u8; 3] {
    let h = (i as f32 * 0.381966).fract() * 6.;
    let (v, s) = (150. - (i % 3) as f32 * 18., 0.52);
    let f = h.fract();
    let (p, q, t) = (v * (1. - s), v * (1. - s * f), v * (1. - s * (1. - f)));
    match h as u32 { 0 => [v, t, p], 1 => [q, v, p], 2 => [p, v, t], 3 => [p, q, v], 4 => [t, p, v], _ => [v, p, q] }.map(|x| x as u8)
}

pub fn load(p: &Project) -> Vec<(String, Draft)> {
    parse::files(&p.home.join("drafts/sets"), "", "json").into_iter().filter_map(|(r, f)| Some((r.trim_end_matches(".json").to_string(), serde_json::from_slice(&std::fs::read(f).ok()?).ok()?))).collect()
}

#[derive(Serialize, Clone, Debug)]
pub struct Note {
    /// It cannot be built before this is put right.
    pub stop: bool,
    /// Step of the wizard it belongs to.
    pub step: usize,
    pub text: String,
}
pub const STEPS: [&str; 7] = ["Idea", "Land", "Right and words", "Crown", "Gift", "Arms", "Texts"];

#[derive(Serialize, Clone, Debug)]
pub struct Reach {
    pub kingdom: String,
    pub counties: usize,
    pub needed: usize,
    /// For each start: name of the start, the realm with most of it, its counties there, whether it has seat and share, and the right.
    pub at: Vec<(String, String, usize, bool, bool)>,
}

impl Draft {
    pub fn save(&self, p: &Project) -> Result<PathBuf, String> {
        if self.key.is_empty() {
            return Err("The set needs a key first.".into());
        }
        let f = p.home.join(format!("drafts/sets/{}.json", safe_name(&self.key)));
        save(&f, &(serde_json::to_string_pretty(self).map_err(|e| e.to_string())? + "\n"))?;
        Ok(f)
    }
    pub fn kingdom_key(&self, k: &str) -> String {
        format!("k_{}_{k}", self.key)
    }
    pub fn crown_key(&self) -> String {
        if self.crown_title.is_empty() { format!("e_{}_{}", self.key, slug(&self.crown)) } else { self.crown_title.clone() }
    }
    /// For others to open: names, land and lore, nothing about script.
    pub fn shared(&self) -> Value {
        json!({ "format": "lux-renata-title-set", "version": 1, "name": self.name, "author": self.author, "about": self.about, "sources": self.sources, "right": self.may(None), "crown": self.crown,
            "kingdoms": self.kingdoms.iter().map(|k| json!({ "name": k.name, "adjective": k.adjective, "seat": k.seat, "duchies": k.duchies, "lore": k.lore })).collect::<Vec<_>>() })
    }
    /// Gives a duchy to a kingdom, or takes it out.
    pub fn give(&mut self, duchy: &str, to: Option<usize>) {
        self.kingdoms.iter_mut().for_each(|k| k.duchies.retain(|d| d != duchy));
        if let Some(k) = to.and_then(|i| self.kingdoms.get_mut(i)) {
            k.duchies.push(duchy.into());
        }
    }
    pub fn holds(&self, duchy: &str) -> Option<usize> {
        self.kingdoms.iter().position(|k| k.duchies.iter().any(|d| d == duchy))
    }
    fn word(&self, i: usize) -> String {
        if self.words[i].is_empty() { ["Kingdom", "King", "Queen", "Great Kingdom", "Great King", "Great Queen"][i].into() } else { self.words[i].clone() }
    }
    /// Who has the right, as a sentence.
    pub fn may(&self, w: Option<&World>) -> String {
        let name = |r: &String| {
            let (kind, k) = r.split_once(':').unwrap_or(("", r));
            let t = w.and_then(|w| match kind {
                "heritage" => w.text(&format!("heritage_{k}_name")).or_else(|| w.text(&format!("heritage_{k}"))),
                _ => w.text(&format!("{k}_adj")).or_else(|| w.text(k)),
            });
            let t = t.unwrap_or_else(|| k.split('_').map(crate::world::cap).collect::<Vec<_>>().join(" "));
            if kind == "faith" { format!("{t} (faith)") } else { t }
        };
        let v: Vec<String> = self.right.iter().map(name).collect();
        if v.is_empty() { String::new() } else { format!("Only {} rulers may use {}.", join(&v), if self.name.to_lowercase().starts_with("the ") { self.name.clone() } else { format!("the titles of {}", self.name) }) }
    }

    /// Puts a plain sentence wherever a text is missing, so that the set can be built and read before it is written well.
    pub fn fill(&mut self) {
        let set = |t: &mut String, v: String| {
            if t.trim().is_empty() {
                *t = v
            }
        };
        let (name, word, n) = (self.name.clone(), self.word(0), self.kingdoms.len());
        set(&mut self.about, format!("The lands of {name}."));
        for k in &mut self.kingdoms {
            if k.key.is_empty() {
                k.key = slug(&k.name);
            }
            set(&mut k.adjective, k.name.trim_start_matches("the ").to_string());
            set(&mut k.lore, format!("{} is one of the {n} lands of {name}.", crate::world::cap(&k.name)));
            set(&mut k.text, format!("{} is one of the {n} lands of {name}, and its borders are still remembered.", crate::world::cap(&k.name)));
        }
        let own = self.crown_title.is_empty();
        if own {
            set(&mut self.crown, name.clone());
            set(&mut self.crown_adjective, self.crown.trim_start_matches("the ").to_string());
        }
        set(&mut self.throne, format!("Crown of {name}"));
        set(&mut self.crown_decision, format!("Take the Crown of {name}"));
        set(&mut self.crown_text, format!("Whoever holds three of the lands of {name} can call the lords of the others to one council, and speak there for all of them."));
        set(&mut self.crown_confirm, "Send for the lords".into());
        set(&mut self.done, format!("Every land of {name} answers to one ruler, and its borders stand as they were laid out."));
        set(&mut self.peoples, format!("the peoples of {name}"));
        set(&mut self.join_text, "The lords of the land have watched the stranger for ten years and found that he keeps its customs. They accept him as one of their own.".into());
        set(&mut self.gift.name, format!("Custom of the {word}"));
        set(&mut self.gift.text, format!("The old order of {name} stands again, and its people know their duties."));
        set(&mut self.group, slug(&name));
        if self.group_name.is_empty() {
            self.group_name = name;
        }
        if self.folder.is_empty() {
            self.folder = slug(&self.group_name).split('_').map(crate::world::cap).collect::<Vec<_>>().join("_");
        }
    }

    /// A seat for every kingdom that has none: the capital of its largest duchy. The crown sits in the first kingdom.
    pub fn seats(&mut self, w: &World, s: &Stock) {
        for k in self.kingdoms.iter_mut().filter(|k| k.seat.is_empty()) {
            let all = s.counties(k);
            let mut ds: Vec<&String> = k.duchies.iter().collect();
            ds.sort_by_key(|d| std::cmp::Reverse(s.land.get(*d).map_or(0, |v| v.len())));
            let cap = ds.iter().filter_map(|d| w.title(d)?.capital.clone()).find(|c| w.title_ix.get(c).is_some_and(|i| all.contains(i)));
            k.seat = cap.or(all.first().map(|c| w.titles[*c as usize].key.clone())).unwrap_or_default();
        }
        if self.crown_title.is_empty() && self.crown_seat.is_empty() {
            self.crown_seat = self.kingdoms.first().map(|k| k.seat.clone()).unwrap_or_default();
        }
    }

    pub fn check(&self, w: &World, s: &Stock, m: Option<&Raster>) -> Vec<Note> {
        let mut v: Vec<Note> = Vec::new();
        let mut say = |stop, step, text: String| v.push(Note { stop, step, text });
        let again = s.built.contains_key(&self.key);
        // idea
        if self.name.trim().is_empty() {
            say(true, 0, "The set has no name.".into());
        }
        if !is_key(&self.key) || self.key.len() > 24 {
            say(true, 0, "The key has to start with a small letter and hold only a to z, 0 to 9 and _, at most 24 of them.".into());
        } else if !again && (s.sets.contains(&self.key) || w.title_ix.keys().any(|t| t.starts_with(&format!("k_{}_", self.key)) || t.starts_with(&format!("d_{}_", self.key)))) {
            say(true, 0, format!("The mod has a set or titles called {} already.", self.key));
        } else if again {
            say(false, 0, "This set has been built before. Building it again changes it.".into());
        }
        if !is_key(&self.group) || self.group_name.trim().is_empty() {
            say(true, 0, "The title group needs a key and a name.".into());
        }
        if !s.eras.is_empty() && !s.eras.iter().any(|e| e.0 == self.era) {
            say(true, 0, format!("There is no age '{}'.", self.era));
        }
        if crate::Date::parse(&self.date).is_none() {
            say(true, 0, "The opening date is not written as year.month.day.".into());
        }
        if self.folder.is_empty() || !self.folder.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b' ') {
            say(true, 0, "The folder for its decisions needs a name of plain letters.".into());
        }
        if !s.pictures.contains(&self.picture) {
            say(true, 0, format!("There is no decision picture {}.", self.picture));
        }
        if self.sources.trim().is_empty() {
            say(false, 0, "No source is named. That is allowed, but somebody will ask.".into());
        }
        // land
        let own = self.crown_title.is_empty();
        if !(3..=12).contains(&self.kingdoms.len()) {
            say(true, 1, format!("A set has 3 to 12 kingdoms; this one has {}.", self.kingdoms.len()));
        }
        let (mut keys, mut names, mut land): (Set<&str>, Set<String>, Map<&str, &str>) = Default::default();
        let mut all: Set<u32> = Set::default();
        for k in &self.kingdoms {
            let n = if k.name.is_empty() { "A kingdom without a name" } else { &k.name };
            if k.name.trim().is_empty() {
                say(true, 1, "A kingdom has no name.".into());
            }
            if !is_key(&k.key) {
                say(true, 1, format!("{n}: the key '{}' is not usable.", k.key));
            }
            if !keys.insert(&k.key) || !names.insert(k.name.to_lowercase()) {
                say(true, 1, format!("{n}: two kingdoms share this key or name."));
            }
            for d in &k.duchies {
                if !s.land.contains_key(d) {
                    say(true, 1, format!("{n}: the mod has no duchy {d} with land."));
                }
                if let Some(o) = land.insert(d, &k.name) {
                    say(true, 1, format!("{} lies in {o} and in {n}.", w.name(d)));
                }
            }
            let cs = s.counties(k);
            all.extend(&cs);
            if cs.is_empty() {
                say(true, 1, format!("{n} has no land."));
                continue;
            }
            if k.duchies.len() > 12 {
                say(true, 1, format!("{n} has {} duchies; the builders take 12 at most.", k.duchies.len()));
            }
            match w.title_ix.get(&k.seat) {
                Some(c) if cs.contains(c) => {}
                _ if k.seat.is_empty() => say(true, 1, format!("{n} has no seat.")),
                _ => say(true, 1, format!("{n}: its seat {} does not lie in it.", w.name(&k.seat))),
            }
            if cs.len() < 3 {
                say(false, 1, format!("{n} has only {} counties.", cs.len()));
            }
            if cs.len() > 70 {
                say(false, 1, format!("{n} has {} counties, more than any kingdom should.", cs.len()));
            }
            if let Some(m) = m {
                let p = m.pieces(&cs);
                let cut: Vec<String> = p.iter().skip(1).filter(|q| q.iter().any(|c| m.slot.get(c).is_some_and(|i| !m.near[*i as usize].is_empty()))).map(|q| w.name(&w.titles[q[0] as usize].key)).collect();
                if !cut.is_empty() {
                    say(false, 1, format!("{n} lies in {} pieces; cut off: {}.", cut.len() + 1, cut.join(", ")));
                }
            }
        }
        let mut with: BTreeMap<&str, usize> = BTreeMap::new();
        all.iter().filter_map(|c| s.taken.get(c)).flatten().filter(|k| **k != self.key).for_each(|k| *with.entry(k).or_default() += 1);
        for (k, n) in with.into_iter().filter(|x| x.1 * 10 >= all.len() * 6) {
            say(false, 1, format!("{n} of its {} counties lie in the set '{k}' too.", all.len()));
        }
        if let Some(Value::Object(ks)) = s.built.get(&self.key).map(|b| &b["kings"]) {
            for k in ks.keys().filter(|k| !self.kingdoms.iter().any(|x| x.key == **k)) {
                say(true, 1, format!("The set was built with the kingdom '{k}'. The builders cannot take a kingdom out again: undo that write first, or keep it."));
            }
        }
        // right and words
        if self.right.is_empty() {
            say(true, 2, "Nobody has the right to the set.".into());
        }
        for r in &self.right {
            let ok = match r.split_once(':') {
                Some(("heritage", k)) => s.heritages.contains(&format!("heritage_{k}")),
                Some(("culture", k)) => s.cultures.contains_key(k),
                Some(("faith", k)) => s.faiths.iter().any(|f| f == k),
                _ => false,
            };
            if !ok {
                say(true, 2, format!("The mod does not know {r}."));
            }
        }
        if !self.right.is_empty() && self.right.iter().all(|r| r.starts_with("faith:")) {
            say(true, 2, "A right by faith alone is not enough: the builders need a people too, whose culture spreads in its counties.".into());
        }
        if self.words[1].is_empty() != self.words[2].is_empty() || self.words[4].is_empty() != self.words[5].is_empty() {
            say(true, 2, "A word for the ruler is needed for men and for women, or for neither.".into());
        }
        // crown
        if own {
            if self.crown.trim().is_empty() || slug(&self.crown).is_empty() {
                say(true, 3, "The crown has no name.".into());
            } else if !again && w.title_ix.contains_key(&self.crown_key()) {
                say(true, 3, format!("The title {} exists already.", self.crown_key()));
            }
            if !w.title_ix.get(&self.crown_seat).is_some_and(|c| all.contains(c)) {
                say(true, 3, "The crown's capital has to lie in the set.".into());
            }
        } else if !self.crown_title.starts_with("e_") || w.title(&self.crown_title).is_none() {
            say(true, 3, format!("{} is not a great kingdom of the mod.", self.crown_title));
        } else if s.sets.iter().any(|k| *k != self.key && self.crown_title.starts_with(&format!("e_{k}_"))) {
            say(false, 3, format!("{} belongs to another set.", self.crown_title));
        }
        for n in self.need.iter().filter(|n| !self.kingdoms.iter().any(|k| k.key == **n)) {
            say(true, 3, format!("'{n}', needed for the crown, is no kingdom of the set."));
        }
        // gift
        if !s.icons.contains(&self.gift.icon) {
            say(true, 4, format!("There is no modifier icon '{}'.", self.gift.icon));
        }
        if !(1..=12).contains(&self.gift.most) {
            say(true, 4, "The gift grows with 1 to 12 kingdoms.".into());
        }
        if self.gift.modifiers.is_empty() {
            say(true, 4, "The gift does nothing.".into());
        }
        for (k, x) in &self.gift.modifiers {
            if !s.modifiers.contains(k) {
                say(true, 4, format!("No modifier of the mod uses {k}. Check its spelling."));
            }
            if *x == 0. || !x.is_finite() {
                say(true, 4, format!("{k} has no value."));
            }
        }
        // arms
        for c in [&self.arms.band, &self.arms.sign, &self.arms.second] {
            if !COLOURS.contains(&c.as_str()) {
                say(true, 5, format!("'{c}' is not one of the colours of the arms."));
            }
        }
        if ![1, 3].contains(&self.arms.count) {
            say(true, 5, "The sign of the set stands once or three times.".into());
        }
        for (n, e) in std::iter::once(("The set", &self.arms.emblem)).chain(self.kingdoms.iter().map(|k| (k.name.as_str(), &k.charge))) {
            if !s.emblems.contains_key(e) {
                say(true, 5, if e.is_empty() { format!("{n} has no emblem.") } else { format!("{n}: there is no emblem {e}.") });
            }
        }
        // texts
        let mut texts: Vec<(String, &String)> = vec![
            ("What the set is".into(), &self.about), ("The group of its crown decision".into(), &self.throne), ("The crown decision's name".into(), &self.crown_decision), ("The crown decision".into(), &self.crown_text),
            ("The crown decision's button".into(), &self.crown_confirm), ("The text for the whole set in one realm".into(), &self.done), ("Its peoples".into(), &self.peoples), ("The text for a stranger who earns the right".into(), &self.join_text),
            ("The gift's name".into(), &self.gift.name), ("The gift's effect in words".into(), &self.gift.short), ("The gift's text".into(), &self.gift.text),
        ];
        if own {
            texts.push(("The crown's adjective".into(), &self.crown_adjective));
        }
        for k in &self.kingdoms {
            texts.extend([(format!("{}: adjective", k.name), &k.adjective), (format!("{}: lore", k.name), &k.lore), (format!("{}: text", k.name), &k.text)]);
        }
        let none: Vec<&str> = texts.iter().filter(|t| t.1.trim().is_empty()).map(|t| t.0.as_str()).collect();
        if !none.is_empty() {
            say(true, 6, format!("{} not written yet: {}{}.", if none.len() == 1 { "One text is".into() } else { format!("{} texts are", none.len()) }, none[..none.len().min(4)].join("; "), if none.len() > 4 { " ..." } else { "" }));
        }
        let names = self.kingdoms.iter().map(|k| (format!("{}: name", k.name), &k.name)).chain([("The set's name".to_string(), &self.name), ("The crown's name".to_string(), &self.crown), ("The group's name".to_string(), &self.group_name)]);
        let words = self.words.iter().map(|x| ("A word of its own".to_string(), x));
        for (n, t) in texts.into_iter().chain(names).chain(words) {
            if let Some(c) = t.chars().find(|c| "\"\\$#[]{}|".contains(*c) || c.is_control()) {
                say(true, 6, format!("{n}: the sign {c:?} cannot stand in the game's texts."));
            }
        }
        if self.kingdoms.iter().any(|k| k.lore.contains(" lands of ") && k.lore.starts_with(&format!("{} is one of the ", crate::world::cap(&k.name)))) {
            say(false, 6, "Some texts are still the plain sentences the wizard filled in.".into());
        }
        v.sort_by_key(|n| (n.step, !n.stop));
        v
    }

    /// How close the realms of each start are to restoring each kingdom.
    pub fn reach(&self, w: &World, s: &Stock) -> Vec<Reach> {
        let p = w.project();
        let share = if p.set_wizard.share > 0. { p.set_wizard.share } else { 1. };
        let days: Vec<_> = p.starts.iter().filter(|x| x.live).map(|x| (x.name.clone(), State::at(w, x.date()))).collect();
        self.kingdoms
            .iter()
            .map(|k| {
                let cs = s.counties(k);
                let needed = (share * cs.len() as f32 - 1e-4).ceil() as usize;
                let at = days
                    .iter()
                    .filter_map(|(n, st)| {
                        let top = |c: u32| st.holder[c as usize].map(|h| st.top(h));
                        let mut m: Map<u32, usize> = Map::default();
                        cs.iter().filter_map(|c| top(*c)).for_each(|h| *m.entry(h).or_default() += 1);
                        let seat = w.title_ix.get(&k.seat).and_then(|c| top(*c));
                        let (h, c) = m.into_iter().max_by_key(|x| (x.1, seat == Some(x.0), std::cmp::Reverse(x.0)))?;
                        let who = &st.who[h as usize];
                        let right = w.person(who).is_some_and(|x| self.right.iter().any(|r| match r.split_once(':') {
                            Some(("heritage", k)) => s.cultures.get(&x.culture).is_some_and(|h| h.strip_prefix("heritage_") == Some(k)),
                            Some(("culture", k)) => x.culture == k,
                            _ => false,
                        }));
                        Some((n.clone(), w.person_name(who), c, c >= needed && seat == Some(h), right))
                    })
                    .collect();
                Reach { kingdom: k.name.clone(), counties: cs.len(), needed, at }
            })
            .collect()
    }

    /// The row the builders read.
    pub fn row(&self, w: &World, s: &Stock) -> Value {
        let pre = &w.project().set_wizard.duchy_prefix;
        let mut who = Vec::new();
        let (mut also, mut heritages, mut cultures) = (Vec::new(), Vec::new(), Vec::new());
        for r in &self.right {
            match r.split_once(':') {
                Some(("heritage", k)) => {
                    who.push(format!("has_cultural_pillar = heritage_{k}"));
                    heritages.push(k.to_string());
                }
                Some(("culture", k)) => {
                    who.push(format!("this = culture:{k}"));
                    cultures.push(format!("culture:{k}"));
                }
                Some((_, k)) => also.push(format!("faith ?= faith:{k}")),
                None => {}
            }
        }
        let own = self.crown_title.is_empty();
        let word = self.word(0);
        // a set built before keeps its place; a new one takes the first free pair
        let sort = s.built.get(&self.key).and_then(|b| b["sort"].as_i64()).unwrap_or_else(|| (2272..).step_by(2).find(|n| !s.sorts.contains(n) && !s.sorts.contains(&(n + 1))).unwrap());
        let mut words = serde_json::Map::new();
        if !self.words[0].is_empty() {
            words.insert("kingdom".into(), json!(self.words[0]));
        }
        if !self.words[1].is_empty() {
            words.insert("king".into(), json!([self.words[1], self.words[2]]));
        }
        if !self.words[3].is_empty() {
            words.insert("empire".into(), json!(self.words[3]));
        }
        if !self.words[4].is_empty() {
            words.insert("emperor".into(), json!([self.words[4], self.words[5]]));
        }
        let need: Vec<String> = self.need.iter().filter_map(|n| self.kingdoms.iter().find(|k| k.key == *n)).map(|k| k.name.clone()).collect();
        let with = match need.len() {
            0 => String::new(),
            1 => format!(", with {} among them", need[0]),
            _ => format!(", with {} or {} among them", need[..need.len() - 1].join(", "), need[need.len() - 1]),
        };
        let what = word.to_lowercase();
        let kings: serde_json::Map<String, Value> = self
            .kingdoms
            .iter()
            .map(|k| {
                let d: Vec<&str> = k.duchies.iter().map(|d| d.strip_prefix(pre.as_str()).unwrap_or(d)).collect();
                (k.key.clone(), json!([k.name, k.adjective, k.color, k.seat.trim_start_matches("c_"), d.join(" "), k.charge, k.lore, k.text]))
            })
            .collect();
        let mut r = json!({
            "name": self.name, "group": [self.group, self.group_name], "era": self.era, "date": self.date, "folder": self.folder, "pic": self.picture, "sort": sort,
            "who": who, "speed": heritages.into_iter().chain(cultures).collect::<Vec<_>>().join(" "), "may": self.may(Some(w)), "desc": self.about,
            "crowns": if own { json!(format!("The crown over {}.", if self.name.to_lowercase().starts_with("the ") { self.name.clone() } else { format!("the lands of {}", self.name) })) } else { Value::Null },
            "crown": if own { json!([self.crown_key(), self.crown, self.crown_adjective, self.crown_seat.trim_start_matches("c_"), self.crown_color]) } else { json!([self.crown_title]) },
            "throne": self.throne, "need": if self.need.is_empty() { Value::Null } else { json!(self.need) }, "words": words, "what": [word, format!("the {what} of")], "kings": kings,
            "lands": format!("Three of the {} are in your [realm|E]{with}", plural(&what)), "throne_name": self.crown_decision, "throne_desc": self.crown_text, "confirm": self.crown_confirm,
            "gift": [self.gift.icon, self.gift.most, self.gift.modifiers, self.gift.name, self.gift.short, self.gift.text], "done": self.done,
            "join": [the(&self.name), self.peoples, self.join_text], "arms": [self.arms.band, self.arms.sign, self.arms.second, self.arms.emblem, self.arms.count], "made_with": "lr_toolkit",
        });
        let o = r.as_object_mut().unwrap();
        if !also.is_empty() {
            o.insert("also".into(), json!(also));
        }
        if !own {
            o.insert("crown_name".into(), json!(w.name(&self.crown_title)));
            o.insert("far".into(), json!(true));
        }
        r
    }
}

fn plural(w: &str) -> String {
    match w {
        w if w.ends_with('y') && !w.ends_with("ey") && !w.ends_with("ay") => format!("{}ies", &w[..w.len() - 1]),
        w if w.ends_with('s') || w.ends_with("ch") || w.ends_with("sh") => format!("{w}es"),
        w => format!("{w}s"),
    }
}

/// The arms of a kingdom as tools/coa/set_kingdom_coas.py makes them: the sign of the set on a band, its own emblem below.
pub fn arms_picture(s: &Stock, a: &Arms, k: &Kingdom, n: usize) -> crate::paint::Rgba {
    use crate::paint::{Grid, Rgba, read_dds, resize};
    let hsv = |h: f32, s: f32, v: f32| {
        let i = (h * 6.).floor();
        let f = h * 6. - i;
        let (p, q, t) = (v * (1. - s), v * (1. - s * f), v * (1. - s * (1. - f)));
        match i as i32 % 6 { 0 => [v, t, p], 1 => [q, v, p], 2 => [p, v, t], 3 => [p, q, v], 4 => [t, p, v], _ => [v, p, q] }.map(|x| x * 255.)
    };
    let named = |c: &str| match c {
        "red" => hsv(0.02, 0.8, 0.45), "blue" => hsv(0.58, 0.8, 0.4), "yellow" => hsv(0.1, 0.75, 0.75), "green" => hsv(0.35, 0.6, 0.3), "black" => hsv(0.1, 0.25, 0.1),
        "purple" => hsv(0.9, 0.7, 0.35), "orange" => hsv(0.064, 1., 0.6), "brown" => hsv(0.0583, 0.74, 0.45), _ => hsv(0.08, 0.02, 0.8),
    };
    let [r, g, b] = k.color.map(|x| x as f32 / 255.);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let d = hi - lo;
    let h = if d == 0. { 0. } else if hi == r { ((g - b) / d).rem_euclid(6.) / 6. } else if hi == g { ((b - r) / d + 2.) / 6. } else { ((r - g) / d + 4.) / 6. };
    let sat = if hi == 0. { 0. } else { d / hi };
    let field = hsv(h, sat.max(if sat < 0.08 { 0. } else { 0.45 }).min(0.85), (hi * 0.75).clamp(0.2, 0.5));
    let mut o: Rgba = Grid { w: n, h: n, v: vec![[field[0] as u8, field[1] as u8, field[2] as u8, 255]; n * n] };
    let put = |o: &mut Rgba, e: &str, c: [[f32; 3]; 3], x: f32, y: f32, size: f32| {
        let Some(g) = s.emblems.get(e).and_then(|p| read_dds(p).ok()) else { return };
        let m = ((size * n as f32).round() as usize).max(1);
        let (rgb, al) = (resize(&g.map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]), m, m), resize(&g.map(|p| [p[3] as f32; 3]), m, m));
        let v = rgb.v.iter().zip(&al.v).map(|(p, a)| {
            let [r, g, b] = p.map(|x| (x / 255.).clamp(0., 1.));
            let v: [u8; 3] = std::array::from_fn(|i| (((c[0][i] * (1. - g) + c[1][i] * g) * (1. - r) + c[2][i] * r) * (0.45 + 1.1 * b)).clamp(0., 255.) as u8);
            [v[0], v[1], v[2], a[0].clamp(0., 255.) as u8]
        });
        let pic: Rgba = Grid { w: m, h: m, v: v.collect() };
        crate::paint::lay(o, &pic, (x * n as f32 - m as f32 / 2.).round() as i64, (y * n as f32 - m as f32 / 2.).round() as i64);
    };
    let (lead, sec) = if h > 0.05 && h < 0.19 { ("white", "yellow") } else { ("yellow", "white") };
    let third = if !(0.04..=0.93).contains(&h) { "black" } else { "red" };
    put(&mut o, &k.charge, [named(lead), named(sec), named(third)], 0.5, 0.66, 0.58);
    let (band, sign) = (named(&a.band), named(&a.sign));
    for y in 0..n * 35 / 100 {
        let c = if y < n * 32 / 100 { band } else { sign };
        o.v[y * n..(y + 1) * n].fill([c[0] as u8, c[1] as u8, c[2] as u8, 255]);
    }
    let c = [sign, named(&a.second), named(if a.band == "red" { "black" } else { "red" })];
    let at: &[(f32, f32, f32)] = if a.count == 3 { &[(0.25, 0.17, 0.2), (0.5, 0.17, 0.2), (0.75, 0.17, 0.2)] } else { &[(0.5, 0.165, 0.29)] };
    at.iter().for_each(|(x, y, z)| put(&mut o, &a.emblem, c, *x, *y, *z));
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words() {
        assert_eq!(slug("the Tölis' Land"), "tolis_land");
        assert_eq!(slug("Ötüken"), "otuken");
        assert!(is_key("a_b1") && !is_key("1a") && !is_key("a__b") && !is_key("A") && !is_key("a_") && !is_key(""));
        assert_eq!(join(&["a".into(), "b".into(), "c".into()]), "a, b and c");
        assert_eq!((plural("county"), plural("march"), plural("valley")), ("counties".into(), "marches".into(), "valleys".into()));
    }
    #[test]
    fn shared_files() {
        let f = br#"{"format":"lux-renata-title-set","version":1,"name":"My [set]","kingdoms":[{"name":"A $x$ b","seat":"c_a","duchies":["d_1","x",7]}]}"#;
        let d = read_shared(f).unwrap();
        assert_eq!((d.name.as_str(), d.key.as_str()), ("My set", "my_set"));
        assert_eq!((d.kingdoms[0].name.as_str(), &d.kingdoms[0].duchies), ("A x b", &vec!["d_1".to_string()]));
        let back = read_shared(serde_json::to_string(&d.shared()).unwrap().as_bytes()).unwrap();
        assert_eq!(back.kingdoms, d.kingdoms);
        assert!(read_shared(b"{}").is_err() && read_shared(b"[[[").is_err());
    }
    #[test]
    fn moves_land() {
        let mut d = Draft { kingdoms: vec![Kingdom::default(), Kingdom::default()], ..Default::default() };
        d.give("d_x", Some(0));
        d.give("d_x", Some(1));
        assert_eq!((d.kingdoms[0].duchies.len(), d.holds("d_x")), (0, Some(1)));
        d.give("d_x", None);
        assert_eq!(d.holds("d_x"), None);
    }
}
