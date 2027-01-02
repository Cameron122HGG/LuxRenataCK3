//! Portraits of the bookmark rulers. The game alone can draw a face, so the toolkit looks after the files: whose picture each
//! card has, taking in what dump_bookmark_portraits wrote, stand-ins until then, and the same faces in play.
use crate::{
    Map, Project, World,
    cards::{self, Ruler},
    drafts::BOM,
    parse::{self, get},
    write::{self, Bytes},
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const FOLDER: &str = "common/bookmark_portraits";

/// Where faces for play are kept. Without a file this part is switched off.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Look {
    pub faces_file: String,
    pub faces_prefix: String,
    /// Where the game's console command leaves its pictures; empty: beside the logs.
    pub dump_path: PathBuf,
}

pub fn dump_folder(p: &Project) -> PathBuf {
    if p.portraits.dump_path.as_os_str().is_empty() { p.logs_path.parent().unwrap_or(&p.logs_path).join(FOLDER) } else { p.portraits.dump_path.clone() }
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Picture {
    /// No file: the card stays empty.
    Missing,
    /// The file is broken, or a man's for a woman.
    Broken,
    /// Dumped from somebody else.
    Other,
    /// Borrowed on purpose.
    StandIn,
    Own,
}
impl Picture {
    pub fn say(self) -> &'static str {
        match self {
            Picture::Missing => "no picture",
            Picture::Broken => "picture does not fit",
            Picture::Other => "somebody else's picture",
            Picture::StandIn => "stand-in",
            Picture::Own => "their own",
        }
    }
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    /// The game rolls one.
    Random,
    /// That of the bookmark picture.
    Picture,
    /// Somebody gave them a face of their own.
    Designed,
}
impl Face {
    pub fn say(self) -> &'static str {
        match self {
            Face::Random => "random in play",
            Face::Picture => "as on the card",
            Face::Designed => "designed",
        }
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct Row {
    pub name: String,
    pub person: String,
    pub bookmarks: Vec<String>,
    /// Only in bookmarks that are closed.
    pub off: bool,
    pub female: bool,
    pub picture: Picture,
    /// Why, or whose picture it is.
    pub why: String,
    /// A dump of this ruler that is newer or better than the picture in the mod.
    pub waiting: bool,
    pub face: Face,
}

struct File {
    person: String,
    female: Option<bool>,
    temp: bool,
    sound: bool,
    text: String,
}

fn file(t: String, name: &str) -> File {
    let person = t.lines().find_map(|l| l.split_once("History database id:")).map(|x| x.1.trim().to_string()).unwrap_or_default();
    let head: String = t.chars().take(300).collect();
    let (n, e) = parse::parse(&t);
    let b = n.iter().find(|n| n.key == Some(name)).and_then(|n| n.block());
    let female = b.and_then(|b| get(b, "type")).map(|t| matches!(t, "female" | "girl"));
    let sound = e.is_empty() && b.is_some_and(|b| b.iter().any(|x| x.key == Some("genes")));
    File { person, female, temp: head.contains("TEMP"), sound, text: t }
}
/// What of a picture matters: everything but notes, the throw of the dice and the running number.
fn body(t: &str) -> String {
    let mut o = String::new();
    for l in t.trim_start_matches('\u{feff}').lines().filter(|l| !l.trim_start().starts_with('#')) {
        let l = l.trim();
        if !l.starts_with("random_seed=") && !l.starts_with("id=") {
            o.extend(l.chars().filter(|c| !c.is_whitespace()));
        }
    }
    o
}
fn read(p: PathBuf, name: &str) -> Option<File> {
    p.is_file().then(|| file(parse::read(&p), name))
}
fn judge(f: Option<&File>, r: &Row) -> (Picture, String) {
    let Some(f) = f else { return (Picture::Missing, String::new()) };
    if !f.sound {
        return (Picture::Broken, "the file cannot be read, or has another name inside".into());
    }
    if f.female.is_some_and(|x| x != r.female) {
        return (Picture::Broken, if r.female { "a man's face for a woman" } else { "a woman's face for a man" }.into());
    }
    if f.temp {
        return (Picture::StandIn, String::new());
    }
    if f.person != r.person {
        return (Picture::Other, if f.person.is_empty() { "the file does not say whose".into() } else { f.person.clone() });
    }
    (Picture::Own, String::new())
}

/// The dna key each of these people has in history.
fn dna(w: &World, who: &[&str]) -> Map<String, String> {
    let mut by: Map<u32, Vec<&str>> = Map::default();
    who.iter().filter_map(|k| Some((w.person(k)?.file, *k))).for_each(|(f, k)| by.entry(f).or_default().push(k));
    let mut m = Map::default();
    for (f, v) in by {
        let t = parse::read(&w.project().mod_path.join(&w.files[f as usize]));
        for n in parse::parse(&t).0 {
            if let (Some(k), Some(d)) = (n.key.filter(|k| v.contains(k)), n.block().and_then(|b| get(b, "dna"))) {
                m.insert(k.to_string(), d.to_string());
            }
        }
    }
    m
}

/// Every ruler on a card once, live bookmarks first.
pub fn status(w: &World, v: &[cards::Card]) -> Vec<Row> {
    let p = w.project();
    let mut o: Vec<Row> = Vec::new();
    for c in cards::kept(w, v).into_iter().filter(|c| !c.off).chain(cards::kept(w, v).into_iter().filter(|c| c.off)) {
        for Ruler { name, person, kind, .. } in &c.rulers {
            match o.iter_mut().find(|r| r.name == *name) {
                Some(r) => r.bookmarks.push(c.key.clone()),
                None => o.push(Row {
                    name: name.clone(),
                    person: person.clone(),
                    bookmarks: vec![c.key.clone()],
                    off: c.off,
                    female: w.person(person).map_or(matches!(kind.as_str(), "female" | "girl"), |p| p.female),
                    picture: Picture::Missing,
                    why: String::new(),
                    waiting: false,
                    face: Face::Random,
                }),
            }
        }
    }
    let d = dna(w, &o.iter().map(|r| r.person.as_str()).collect::<Vec<_>>());
    let dump = dump_folder(p);
    for r in &mut o {
        let f = format!("{}.txt", r.name);
        let (here, new) = (p.mod_path.join(FOLDER).join(&f), dump.join(&f));
        let time = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let (a, b) = (read(here.clone(), &r.name), read(new.clone(), &r.name));
        (r.picture, r.why) = judge(a.as_ref(), r);
        r.waiting = b.is_some_and(|b| judge(Some(&b), r).0 == Picture::Own && a.is_none_or(|a| body(&a.text) != body(&b.text)) && (r.picture != Picture::Own || time(&new) > time(&here)));
        r.face = match d.get(&r.person) {
            None => Face::Random,
            Some(k) if !p.portraits.faces_prefix.is_empty() && k.starts_with(&p.portraits.faces_prefix) => Face::Picture,
            Some(_) => Face::Designed,
        };
    }
    o
}

/// Copies what the game dumped into the mod, for every ruler it fits.
pub fn take_in(w: &World, rows: &[Row]) -> Result<write::Record, String> {
    let p = w.project();
    let mut v = Vec::new();
    for r in rows.iter().filter(|r| r.waiting) {
        let f = format!("{}.txt", r.name);
        let b = std::fs::read(dump_folder(p).join(&f)).map_err(|e| format!("{f}: {e}"))?;
        v.push(Bytes::new(p, format!("{FOLDER}/{f}"), b)?);
    }
    if v.is_empty() {
        return Err("No dumped picture is waiting. In the game's console: dump_bookmark_portraits, with the start open whose rulers you want.".into());
    }
    write::put(p, v, "portraits taken in from the game")
}

/// Pictures that could stand in for this one, all of the same sex: rulers on cards first (the same culture, then the nearest
/// age), then pictures no card uses, in the mod and in the base game.
pub fn lenders(w: &World, rows: &[Row], r: &Row) -> Vec<String> {
    let who = |k: &str| w.person(k).map(|p| (p.culture.clone(), p.birth.map_or(0, |b| b.0)));
    let me = who(&r.person).unwrap_or_default();
    let mut v: Vec<(bool, i32, &String)> = rows
        .iter()
        .filter(|x| x.picture == Picture::Own && x.female == r.female && x.name != r.name)
        .map(|x| {
            let o = who(&x.person).unwrap_or_default();
            (o.0 != me.0, (o.1 - me.1).abs(), &x.name)
        })
        .collect();
    v.sort();
    let mut o: Vec<String> = v.into_iter().map(|x| x.2.clone()).collect();
    for root in [&w.project().mod_path, &w.project().game_path] {
        for (f, p) in parse::files(root, FOLDER, "txt") {
            let n = f.rsplit('/').next().unwrap_or("").trim_end_matches(".txt").to_string();
            if !n.contains("_test_") && !o.contains(&n) && !rows.iter().any(|x| x.name == n) && read(p, &n).is_some_and(|f| f.sound && !f.temp && f.female == Some(r.female)) {
                o.push(n);
            }
        }
    }
    o
}

/// A borrowed face under this ruler's name, marked as such, until the game has dumped their own.
pub fn stand_in(w: &World, r: &Row, from: &str) -> Result<write::Record, String> {
    let p = w.project();
    if r.picture == Picture::Own {
        return Err(format!("{} has a picture of their own.", r.name));
    }
    let f = format!("{FOLDER}/{from}.txt");
    let src = read(p.mod_path.join(&f), from).or_else(|| read(p.game_path.join(&f), from)).filter(|f| f.sound).ok_or_else(|| format!("There is no sound picture {from}."))?;
    if src.female.is_some_and(|x| x != r.female) {
        return Err(format!("{from} and {} are not of the same sex.", r.name));
    }
    let n = parse::parse(&src.text).0;
    let n = n.iter().find(|n| n.key == Some(from)).unwrap();
    let day = chrono::Local::now().format("%Y-%m-%d");
    let t = format!("{BOM}# LR {day}: TEMP face, made from {from}: replace it with dump_bookmark_portraits\n# History database id:{}\n{}={}\n", r.person, r.name, &src.text[n.val_at.0..n.val_at.1]);
    write::put(p, vec![Bytes::new(p, format!("{FOLDER}/{}.txt", r.name), t.into_bytes())?], &format!("stand-in portrait for {}", r.name))
}

// ---------- the same faces in play

/// Clothes, hair pieces and shapes that come from them: the game dresses a character by itself.
const DROP: &[&str] = &[
    "clothes", "clothes_hoods", "headgear", "secondary_headgears", "additive_headgear", "cloaks", "legwear", "props", "props_2", "props_left", "special_headgear", "special_headgear_spectacles",
    "special_accessories_misc", "special_legwear", "gene_shrink_body", "gene_ear_stretch", "gene_bs_additive_headgears", "gene_bs_cloak_offset", "gene_bs_long_beard", "gene_enclosed_helmet", "gene_cloak", "gene_balding_hair_effect",
];

fn genes(f: &File, name: &str) -> Option<String> {
    let n = parse::parse(&f.text).0;
    let g = n.iter().find(|n| n.key == Some(name))?.block()?.iter().find(|n| n.key == Some("genes"))?.block()?;
    let mut o = String::new();
    for x in g {
        if let Some(k) = x.key.filter(|k| !DROP.contains(k)) {
            x.block()?;
            o += &format!("\t\t\t{k} = {{ {} }}\n", f.text[x.val_at.0 + 1..x.val_at.1 - 1].trim());
        }
    }
    Some(o).filter(|o| !o.is_empty())
}

/// Files that would give rulers with a picture of their own that face in play too. Designed rulers are left alone.
pub fn faces(w: &World, rows: &[Row]) -> Result<Vec<Bytes>, String> {
    let p = w.project();
    let (path, prefix) = (&p.portraits.faces_file, &p.portraits.faces_prefix);
    if path.is_empty() || prefix.is_empty() {
        return Err("The project names no file for faces (portraits.faces_file).".into());
    }
    let old = Bytes::new(p, path.clone(), Vec::new())?;
    let was = String::from_utf8(old.before.clone().unwrap_or_default()).map_err(|_| format!("{path} is not UTF-8"))?;
    let mut blocks: Vec<(String, String)> = Vec::new();
    let mut new: Vec<&Row> = Vec::new();
    for r in rows.iter().filter(|r| r.picture == Picture::Own && r.face != Face::Designed && w.person(&r.person).is_some()) {
        let key = format!("{prefix}{}", r.person);
        if blocks.iter().any(|b| b.0 == key) {
            continue;
        }
        let f = read(p.mod_path.join(FOLDER).join(format!("{}.txt", r.name)), &r.name).ok_or_else(|| format!("{}: the picture is gone", r.name))?;
        let Some(g) = genes(&f, &r.name) else { continue };
        blocks.push((key.clone(), format!("{key} = {{ # {}\n\tportrait_info = {{\n\t\tgenes = {{\n{g}\t\t}}\n\t}}\n\tenabled = yes\n}}\n", r.name)));
        if r.face == Face::Random {
            new.push(r);
        }
    }
    // the file keeps its order, and a face that no live bookmark shows stays: somebody in history may still have it
    let lf = was.replace("\r\n", "\n");
    let mut sorted = Vec::new();
    for n in parse::parse(&lf).0 {
        let Some(k) = n.key else { continue };
        sorted.push(match blocks.iter().position(|b| b.0 == k) {
            Some(i) => blocks.remove(i),
            None => (k.to_string(), format!("{}\n", &lf[n.at.0..n.at.1])),
        });
    }
    sorted.append(&mut blocks);
    let blocks = sorted;
    let day = chrono::Local::now().format("%Y-%m-%d");
    let head = if was.is_empty() {
        format!("{BOM}# LR {day}: GENERATED by the toolkit (lrt portraits --faces) from {FOLDER}. A stopgap until the characters are designed\n# To design a ruler, give them a dna key of their own in history: the tool then leaves them alone\n")
    } else {
        // the notes at the top stay as somebody wrote them
        lf.lines().take_while(|l| l.trim_start_matches('\u{feff}').starts_with('#')).map(|l| format!("{l}\n")).collect()
    };
    let mut t = head;
    blocks.iter().for_each(|b| t += &format!("\n{}", b.1));
    let mut out = vec![Bytes { after: t.replace('\n', "\r\n").into_bytes(), ..old }];
    for r in new {
        let f = &w.files[w.person(&r.person).unwrap().file as usize];
        if !out.iter().any(|b| b.path == *f) {
            let b = Bytes::new(p, f.clone(), Vec::new())?;
            out.push(Bytes { after: b.before.clone().unwrap_or_default(), ..b });
        }
        let b = out.iter_mut().find(|b| b.path == *f).unwrap();
        let t = String::from_utf8(std::mem::take(&mut b.after)).map_err(|_| format!("{f} is not UTF-8"))?;
        b.after = give(&t, &r.person, &format!("{prefix}{}", r.person), &format!("LR {day}: the face of the bookmark, until designed"))?.into_bytes();
    }
    out.retain(|b| b.before.as_deref() != Some(&b.after));
    Ok(out)
}

/// A dna line as the first line of a character.
fn give(t: &str, who: &str, key: &str, note: &str) -> Result<String, String> {
    let n = parse::parse(t).0;
    let n = n.iter().find(|n| n.key == Some(who) && n.block().is_some()).ok_or_else(|| format!("{who} is not in their file any more"))?;
    let (a, z) = n.val_at;
    let mut o = t.to_string();
    match t[a..z].find('\n') {
        Some(i) => {
            let e = if t[..a + i].ends_with('\r') { "\r\n" } else { "\n" };
            o.insert_str(a + i + 1, &format!("\tdna = {key} # {note}{e}"));
        }
        None => o.insert_str(a + 1, &format!(" dna = {key}")),
    }
    let (x, y) = (parse::parse(t), parse::parse(&o));
    if x.1.len() != y.1.len() || x.0.len() != y.0.len() {
        return Err(format!("{who}: the result would not be sound script. Nothing was written; please report this."));
    }
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    const P: &str = "\u{feff}# made\n# History database id:LR_a\nbookmark_a={\n\ttype=male\n\tid=5\n\trandom_seed=9\n\tgenes={ \t\thair_color={ 1 2 3 4 }\n \t\tclothes={ \"c\" 1 }\n\t}\n}\n";
    #[test]
    fn files() {
        let f = file(P.into(), "bookmark_a");
        assert!(f.sound && !f.temp && f.person == "LR_a" && f.female == Some(false));
        assert!(!file(P.into(), "bookmark_b").sound);
        assert_eq!(genes(&f, "bookmark_a").unwrap(), "\t\t\thair_color = { 1 2 3 4 }\n");
        assert_eq!(body(P), body(&P.replace("id=5", "id=77").replace("# made", "# other").replace("=9", "=10")));
        assert_ne!(body(P), body(&P.replace("1 2 3", "1 2 4")));
    }
    #[test]
    fn gives() {
        let t = "x = { name = a }\r\nLR_a = { # A {\r\n\tname = b\r\n}\r\n";
        assert_eq!(give(t, "LR_a", "k", "n").unwrap(), t.replace("# A {\r\n", "# A {\r\n\tdna = k # n\r\n"));
        assert_eq!(give(t, "x", "k", "n").unwrap(), t.replace("{ name = a", "{ dna = k name = a"));
        assert!(give(t, "y", "k", "n").is_err());
    }
}
