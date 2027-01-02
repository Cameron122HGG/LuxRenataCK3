//! Bookmarks, characters and border changes made in the toolkit. A draft is a JSON file; `write` turns it into mod files in
//! the drafts folder, laid out as in the mod, for the person to look at and copy over.
use crate::{Date, World, history::{Shift, State}, project::{safe_name, save}, world};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const BOM: &str = "\u{feff}";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Person {
    pub name: String,
    pub dynasty: String,
    pub house: String,
    pub culture: String,
    pub faith: String,
    pub female: bool,
    pub father: String,
    pub mother: String,
    pub birth: String,
    pub death: String,
    pub traits: Vec<String>,
    /// diplomacy, martial, stewardship, intrigue, learning, prowess; 0 leaves it to the game
    pub skills: [u8; 6],
    pub spouse: String,
    pub married: String,
    /// Title and date: "k_warlord_dumnonia 6060.1.1"
    pub holds: Vec<String>,
    pub note: String,
}
pub const SKILLS: [&str; 6] = ["diplomacy", "martial", "stewardship", "intrigue", "learning", "prowess"];

fn ascii(s: &str) -> String {
    let fold = |c: char| match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'è'..='ë' | 'ē' | 'ę' | 'ě' => 'e',
        'ì'..='ï' | 'ī' => 'i',
        'ñ' | 'ń' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ő' => 'o',
        'ù'..='ü' | 'ū' | 'ů' => 'u',
        'ý' | 'ÿ' | 'ȳ' => 'y',
        'ś' | 'š' => 's',
        'ź' | 'ż' | 'ž' => 'z',
        'ł' => 'l',
        c => c,
    };
    let t: String = s.to_lowercase().chars().map(fold).map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    t.split('_').filter(|x| !x.is_empty()).collect::<Vec<_>>().join("_")
}

impl Person {
    /// The mod's own pattern: LR_<culture>_<name>_<dynasty>_<birth year>
    pub fn key(&self) -> String {
        let fam = if self.house.is_empty() { &self.dynasty } else { &self.house };
        let fam = ascii(fam);
        let fam = ["dynasty_lr_", "dynasty_", "house_lr_", "house_"].iter().find_map(|p| fam.strip_prefix(p)).unwrap_or(&fam);
        // the culture is often part of the dynasty key already
        let fam = fam.strip_prefix(&format!("{}_", self.culture)).unwrap_or(fam);
        let y = Date::parse(&self.birth).map(|d| d.0.to_string()).unwrap_or_default();
        ["LR", &self.culture, &ascii(&self.name), fam, &y].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("_")
    }
    /// (stops the draft, sentence)
    pub fn check(&self, w: &World) -> Vec<(bool, String)> {
        let mut v = Vec::new();
        let mut say = |stop, s: String| v.push((stop, s));
        if self.name.is_empty() {
            say(true, "A name is missing.".into());
        }
        let b = Date::parse(&self.birth);
        let d = Date::parse(&self.death);
        if b.is_none() {
            say(true, "The birth date is missing or not written as year.month.day.".into());
        }
        if !self.death.is_empty() && d.is_none() {
            say(true, "The death date is not written as year.month.day.".into());
        }
        if let (Some(b), Some(d)) = (b, d) {
            if d <= b {
                say(true, "Death comes before birth.".into());
            } else if d.years_since(b) > 95 {
                say(false, format!("A life of {} years.", d.years_since(b)));
            }
        }
        if w.person(&self.key()).is_some() {
            say(true, format!("{} exists already.", self.key()));
        }
        if self.culture.is_empty() || self.faith.is_empty() {
            say(true, "Culture and rite are both needed.".into());
        } else {
            if !w.people.iter().any(|p| p.culture == self.culture) {
                say(false, format!("No character in the mod has the culture {}.", self.culture));
            }
            if !w.people.iter().any(|p| p.faith == self.faith) {
                say(false, format!("No character in the mod has the rite {}.", self.faith));
            }
        }
        let fam = if self.house.is_empty() { &self.dynasty } else { &self.house };
        if fam.is_empty() {
            say(false, "No dynasty: a lowborn character.".into());
        } else if !w.people.iter().any(|p| &p.dynasty == fam || &p.house == fam) {
            say(false, format!("Nobody belongs to {fam} yet. Check that it is defined."));
        }
        for (k, dad) in [(&self.father, true), (&self.mother, false)] {
            if k.is_empty() {
                continue;
            }
            let word = if dad { "father" } else { "mother" };
            let Some(p) = w.person(k) else {
                say(true, format!("The {word} {k} does not exist."));
                continue;
            };
            if p.female == dad {
                say(true, format!("The {word} {k} has the wrong sex."));
            }
            if let (Some(b), Some(pb)) = (b, p.birth) {
                let a = b.years_since(pb);
                if a < 14 || a > if dad { 75 } else { 48 } {
                    say(a < 12, format!("The {word} is {a} years old at the birth."));
                }
                if p.death.is_some_and(|x| if dad { b.years_since(x) >= 1 } else { x < b }) {
                    say(true, format!("The {word} died before the birth."));
                }
            }
        }
        if !self.spouse.is_empty() {
            match w.person(&self.spouse) {
                None => say(true, format!("The spouse {} does not exist.", self.spouse)),
                Some(p) => match Date::parse(&self.married) {
                    None => say(true, "A wedding needs a date.".into()),
                    Some(m) => {
                        if [b, p.birth].into_iter().flatten().any(|x| m.years_since(x) < 16) {
                            say(true, "One of them is under 16 at the wedding.".into());
                        }
                    }
                },
            }
        }
        for h in &self.holds {
            let mut it = h.split_whitespace();
            let (t, at) = (it.next().unwrap_or(""), it.next().and_then(Date::parse));
            if w.title(t).is_none() {
                say(true, format!("No title {t}."));
            }
            match at {
                None => say(true, format!("{t} needs a date: title year.month.day.")),
                Some(x) if b.is_some_and(|b| x < b) || d.is_some_and(|d| x > d) => say(true, format!("{t} is gained outside this lifetime.")),
                _ => {}
            }
        }
        v
    }
    pub fn script(&self) -> String {
        let mut s = String::new();
        if !self.note.is_empty() {
            s += &self.note.lines().map(|l| format!("# {l}\n")).collect::<String>();
        }
        s += &format!("{} = {{\n\tname = \"{}\"\n", self.key(), self.name);
        let mut f = |k: &str, v: &str| {
            if !v.is_empty() {
                s += &format!("\t{k} = {v}\n")
            }
        };
        f("female", if self.female { "yes" } else { "" });
        if self.house.is_empty() { f("dynasty", &self.dynasty) } else { f("dynasty_house", &self.house) }
        for (k, v) in SKILLS.iter().zip(self.skills) {
            f(k, &if v == 0 { String::new() } else { v.to_string() });
        }
        f("rite", &self.faith);
        f("culture", &self.culture);
        self.traits.iter().for_each(|t| f("trait", t));
        f("father", &self.father);
        f("mother", &self.mother);
        let mut ev: Vec<(Option<Date>, String)> = vec![(Date::parse(&self.birth), "birth = yes".into())];
        if !self.spouse.is_empty() {
            ev.push((Date::parse(&self.married), format!("add_spouse = {}", self.spouse)));
        }
        if !self.death.is_empty() {
            ev.push((Date::parse(&self.death), "death = yes".into()));
        }
        ev.sort();
        for (d, x) in ev {
            s += &format!("\n\t{} = {{\n\t\t{x}\n\t}}", d.unwrap_or_default());
        }
        s + "\n}\n"
    }
    pub fn write(&self, w: &World) -> Result<PathBuf, String> {
        if let Some(x) = self.check(w).into_iter().find(|x| x.0) {
            return Err(x.1);
        }
        let dir = w.project().home.join("drafts/characters").join(safe_name(&self.key()));
        save(&dir.join("draft.json"), &serde_json::to_string_pretty(self).map_err(|e| e.to_string())?)?;
        save(&dir.join(format!("history/characters/{}.txt", self.key())), &(BOM.to_string() + &self.script()))?;
        if !self.holds.is_empty() {
            let mut t = String::from("# Put each entry into the title's one history block.\n");
            for h in &self.holds {
                let mut it = h.split_whitespace();
                t += &format!("{} = {{\n\t{} = {{ holder = {} }}\n}}\n", it.next().unwrap_or(""), it.next().unwrap_or(""), self.key());
            }
            save(&dir.join("title_lines_to_merge.txt"), &t)?;
        }
        Ok(dir)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Ruler {
    pub title: String,
    pub person: String,
    pub government: String,
    pub difficulty: String,
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Bookmark {
    pub key: String,
    pub group: String,
    pub date: String,
    pub name: String,
    pub text: String,
    pub weight: i32,
    pub rulers: Vec<Ruler>,
}

pub const DIFFICULTY: [&str; 4] = ["EASY", "MEDIUM", "HARD", "VERY_HARD"];

impl Bookmark {
    /// Takes a title's holder at the bookmark's date, with what history says of them.
    pub fn ruler(w: &World, s: &State, title: &str) -> Result<Ruler, String> {
        let i = *w.title_ix.get(title).ok_or_else(|| format!("No title {title}."))?;
        let h = s.holder[i as usize].ok_or_else(|| format!("Nobody holds {title} on {}.", s.date))?;
        let p = s.primary(h).unwrap_or(i);
        // the government may be written on any title the ruler holds
        let gov = s.held[h as usize].iter().find_map(|t| s.government[*t as usize].clone()).unwrap_or_default();
        Ok(Ruler { title: w.titles[p as usize].key.clone(), person: s.who[h as usize].clone(), government: gov, difficulty: "MEDIUM".into(), text: String::new() })
    }
    pub fn check(&self, w: &World) -> Vec<(bool, String)> {
        let mut v = Vec::new();
        let mut say = |stop, s: String| v.push((stop, s));
        if !self.key.starts_with("bm_") || safe_name(&self.key) != self.key {
            say(true, "The key has to start with bm_ and hold only letters, digits and _.".into());
        }
        if w.bookmarks.iter().any(|b| b.key == self.key) {
            say(true, format!("{} exists already.", self.key));
        }
        if self.group.is_empty() {
            say(true, "A group is missing.".into());
        } else if !w.bookmarks.iter().any(|b| b.group == self.group) {
            say(false, format!("No bookmark uses the group {} yet: it has to be defined too.", self.group));
        }
        if self.name.is_empty() {
            say(false, "No name.".into());
        }
        if self.rulers.is_empty() {
            say(true, "No rulers.".into());
        }
        let Some(d) = Date::parse(&self.date) else {
            say(true, "The date is not written as year.month.day.".into());
            return v;
        };
        let s = State::at(w, d);
        for r in &self.rulers {
            let Some(p) = w.person(&r.person) else {
                say(true, format!("{} is not a character.", r.person));
                continue;
            };
            let n = w.person_name(&r.person);
            if p.birth.is_none_or(|b| b > d) || p.death.is_some_and(|x| x <= d) {
                say(true, format!("{n} is not alive on {d}."));
            } else if p.birth.is_some_and(|b| d.years_since(b) < 16) {
                say(false, format!("{n} is a child of {}.", d.years_since(p.birth.unwrap())));
            }
            match s.who_ix.get(&r.person) {
                None => say(false, format!("{n} holds nothing on {d}.")),
                Some(h) => {
                    if !s.held[*h as usize].iter().any(|t| w.titles[*t as usize].key == r.title) {
                        say(true, format!("{n} does not hold {} on {d}.", r.title));
                    }
                    if !s.held[*h as usize].iter().any(|t| w.titles[*t as usize].key.starts_with("c_")) {
                        say(false, format!("{n} holds no county: playable only with a landless form of rule."));
                    }
                }
            }
            if r.government.is_empty() {
                say(false, format!("History names no government for {n}; fill it in."));
            }
            if r.text.is_empty() {
                say(false, format!("No text for {n}."));
            }
        }
        v
    }
    pub fn ruler_key(&self, r: &Ruler) -> String {
        format!("bookmark_{}_{}", self.key.trim_start_matches("bm_"), r.title)
    }
    pub fn script(&self, w: &World) -> String {
        let mut s = format!("{} = {{\n\tstart_date = {}\n\tis_playable = yes\n\tgroup = {}\n\n\tweight = {{ value = {} }}\n", self.key, self.date, self.group, self.weight);
        for (i, r) in self.rulers.iter().enumerate() {
            let p = w.person(&r.person).cloned().unwrap_or_default();
            let fam = if p.house.is_empty() { format!("dynasty = {}", p.dynasty) } else { format!("dynasty_house = {}", p.house) };
            s += &format!(
                "\n\tcharacter = {{\n\t\tname = \"{}\"\n\t\t{fam}\n\t\tdynasty_splendor_level = 1\n\t\ttype = {}\n\t\thistory_id = {}\n\t\tbirth = {}\n\t\ttitle = {}\n\t\tgovernment = {}\n\t\tculture = {}\n\t\treligion = {}\n\t\tdifficulty = \"BOOKMARK_CHARACTER_DIFFICULTY_{}\"\n\t\tposition = {{ {} {} }}\n\t\tanimation = personality_rational\n\t}}\n",
                self.ruler_key(r), if p.female { "female" } else { "male" }, r.person, p.birth.unwrap_or_default(), r.title, r.government, p.culture, p.faith, r.difficulty, 300 + 260 * (i % 6), 400 + 200 * (i / 6)
            );
        }
        s + "}\n"
    }
    pub fn loc(&self, w: &World) -> String {
        let q = |s: &str| s.replace('"', "'").replace('\n', "\\n");
        let mut s = format!("l_english:\n {}:0 \"{}\"\n {}_desc:0 \"{}\"\n", self.key, q(&self.name), self.key, q(&self.text));
        for r in &self.rulers {
            let k = self.ruler_key(r);
            s += &format!(" {k}:0 \"{}\"\n {k}_desc:0 \"{}\"\n", q(&w.person(&r.person).map_or(String::new(), |p| w.name(&p.name))), q(&r.text));
        }
        s
    }
    pub fn write(&self, w: &World) -> Result<PathBuf, String> {
        if let Some(x) = self.check(w).into_iter().find(|x| x.0) {
            return Err(x.1);
        }
        let dir = w.project().home.join("drafts/bookmarks").join(safe_name(&self.key));
        save(&dir.join("draft.json"), &serde_json::to_string_pretty(self).map_err(|e| e.to_string())?)?;
        save(&dir.join(format!("common/bookmarks/bookmarks/{}.txt", self.key)), &(BOM.to_string() + &self.script(w)))?;
        save(&dir.join(format!("localization/english/bookmark/{}_l_english.yml", self.key)), &(BOM.to_string() + &self.loc(w)))?;
        Ok(dir)
    }
}

impl Shift {
    /// History lines for the moved borders, and the JSON others can open.
    pub fn write(&self, w: &World) -> Result<PathBuf, String> {
        if self.de_jure.is_empty() && self.holders.is_empty() {
            return Err("Nothing has been moved.".into());
        }
        let d = Date::parse(&self.date).ok_or("The date is not written as year.month.day.")?;
        let dir = w.project().home.join("drafts/borders").join(safe_name(&self.name));
        save(&dir.join("draft.json"), &serde_json::to_string_pretty(self).map_err(|e| e.to_string())?)?;
        let mut s = format!("# {}: {} border changes, {} holders. Put each line into the title's one history block.\n", self.name, self.de_jure.len(), self.holders.len());
        for (k, v) in &self.de_jure {
            s += &format!("{k} = {{ {d} = {{ de_jure_liege = {} }} }} # {}\n", if v.is_empty() { "0" } else { v }, w.name(k));
        }
        for (k, v) in &self.holders {
            s += &format!("{k} = {{ {d} = {{ holder = {v} }} }} # {}\n", w.name(k));
        }
        save(&dir.join("title_lines_to_merge.txt"), &s)?;
        Ok(dir)
    }
}

/// Every draft of a kind in the drafts folder: (folder name, draft).
pub fn load<T: serde::de::DeserializeOwned>(home: &std::path::Path, kind: &str) -> Vec<(String, T)> {
    let root = home.join("drafts").join(kind);
    crate::parse::files(&root, "", "json")
        .into_iter()
        .filter(|f| f.0.ends_with("draft.json"))
        .filter_map(|(r, p)| Some((r.split('/').next()?.to_string(), serde_json::from_slice(&std::fs::read(p).ok()?).ok()?)))
        .collect()
}

/// Cultures, rites and traits in use, for pick lists.
pub fn in_use(w: &World) -> [Vec<String>; 4] {
    let mut s: [std::collections::BTreeSet<&str>; 4] = Default::default();
    for p in &w.people {
        s[0].insert(&p.culture);
        s[1].insert(&p.faith);
        s[2].extend(p.traits.iter().map(|t| t.as_str()));
        s[3].insert(if p.house.is_empty() { &p.dynasty } else { &p.house });
    }
    s.map(|x| x.into_iter().filter(|x| !x.is_empty()).map(String::from).collect())
}
pub use world::cap;
