//! Painting provinces: the province picture in memory, the tools that change it, what is wrong with the result, and every
//! file a repaint or a new barony touches.
use crate::{
    Map, Project, Set, World, checks,
    paint::{self, Grid, Mask},
    parse::{self, Node, Overlay},
    write::{self, Bytes},
};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

/// A point whose colour no row of definition.csv names.
pub const NONE: u16 = u16::MAX;
/// Below this a province is hard to click in the game.
pub const SMALL: u32 = 40;
/// A loose bit this small that came off while painting is a slip of the hand.
const CRUMB: u32 = 30;
const LOCATORS: &str = "gfx/map/map_object_data";
const TERRAIN: &str = "common/province_terrain/00_province_terrain.txt";
const PROPERTIES: &str = "common/province_terrain/01_province_properties.txt";
const ROWS: &str = "map_data/definition.csv";
const PICTURE: &str = "map_data/provinces.png";
pub const HOLDINGS: [&str; 5] = ["none", "castle_holding", "city_holding", "church_holding", "tribal_holding"];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Kind {
    #[default]
    Land,
    Waste,
    Sea,
    Lake,
    River,
    DeadSea,
}
impl Kind {
    pub fn water(self) -> bool {
        !matches!(self, Kind::Land | Kind::Waste)
    }
    pub fn name(self) -> &'static str {
        match self {
            Kind::Land => "land",
            Kind::Waste => "wasteland",
            Kind::Sea => "sea",
            Kind::Lake => "lake",
            Kind::River => "river",
            Kind::DeadSea => "sea nobody sails",
        }
    }
}

#[derive(Clone, Default, Debug)]
pub struct Prov {
    pub used: bool,
    pub color: [u8; 3],
    /// Name in definition.csv.
    pub row: String,
    pub kind: Kind,
    pub barony: Option<u32>,
    pub county: Option<u32>,
    pub terrain: String,
}

/// A barony that is made here.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Made {
    /// b_...
    pub key: String,
    pub name: String,
    pub county: String,
    /// The province it was cut out of: gives colour, terrain and place in the files.
    pub from: u16,
    pub color: [u8; 3],
    pub terrain: String,
    pub holding: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stat {
    pub n: u32,
    sx: u64,
    sy: u64,
    /// Left, top, right, bottom; grows while painting, never shrinks.
    pub area: [u32; 4],
}
impl Default for Stat {
    fn default() -> Self {
        Stat { n: 0, sx: 0, sy: 0, area: [u32::MAX, u32::MAX, 0, 0] }
    }
}
impl Stat {
    fn add(&mut self, x: u32, y: u32) {
        self.n += 1;
        self.sx += x as u64;
        self.sy += y as u64;
        let a = &mut self.area;
        *a = [a[0].min(x), a[1].min(y), a[2].max(x), a[3].max(y)];
    }
    fn take(&mut self, x: u32, y: u32) {
        self.n -= 1;
        self.sx -= x as u64;
        self.sy -= y as u64;
    }
    pub fn centre(&self) -> (f32, f32) {
        let n = self.n.max(1) as f64;
        ((self.sx as f64 / n) as f32, (self.sy as f64 / n) as f32)
    }
}

/// What a tool may paint over.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Over {
    Land,
    Province(u16),
    County(u32),
    /// Water and wasteland as well.
    All,
}

#[derive(Clone, Default, Debug)]
struct Edit {
    label: String,
    px: Vec<(u32, u16, u16)>,
    /// Baronies that came with it.
    made: Vec<(u16, Made)>,
}

pub type Area = [u32; 4];

pub struct Land {
    pub w: usize,
    pub h: usize,
    pub base: Vec<u16>,
    pub px: Vec<u16>,
    /// By number, with room for new ones.
    pub provs: Vec<Prov>,
    pub stat: Vec<Stat>,
    pub stat0: Vec<Stat>,
    pub made: BTreeMap<u16, Made>,
    /// The first number that is free.
    pub first: u16,
    spare: Map<u16, [u8; 3]>,
    colors: Set<[u8; 3]>,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    open: Option<Edit>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Note {
    pub stop: bool,
    pub text: String,
    /// Where to look.
    pub at: Option<(u32, u32)>,
}

/// What is painted, as it is kept: runs of points with what they were and what they are.
#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Draft {
    pub name: String,
    #[serde(default)]
    pub made: BTreeMap<u16, Made>,
    #[serde(default)]
    pub drop_roads: bool,
    pub size: [u32; 2],
    /// First point, how many, number before, number now.
    pub runs: Vec<[u32; 4]>,
}

fn rows(text: &str, mut f: impl FnMut(bool, u32, [u8; 3], &str)) {
    for l in text.trim_start_matches('\u{feff}').lines() {
        let (live, l) = l.strip_prefix('#').map_or((true, l), |x| (false, x));
        let mut p = l.split(';');
        let mut n = || p.next()?.trim().parse::<u32>().ok();
        if let (Some(i), Some(r), Some(g), Some(b)) = (n(), n(), n(), n()) {
            if i < 60000 && r < 256 && g < 256 && b < 256 {
                f(live, i, [r as u8, g as u8, b as u8], p.next().unwrap_or("").trim());
            }
        }
    }
}
fn points(n: u32) -> String {
    format!("{n} point{}", if n == 1 { "" } else { "s" })
}
fn code(c: [u8; 3]) -> usize {
    (c[0] as usize) << 16 | (c[1] as usize) << 8 | c[2] as usize
}

/// Number of every kind but land, from default.map.
fn kinds(root: &Path) -> Map<u32, Kind> {
    let t = parse::read(&root.join("map_data/default.map"));
    let mut out = Map::default();
    for n in &parse::parse(&t).0 {
        let k = match n.key {
            Some("sea_zones") => Kind::Sea,
            Some("lakes") => Kind::Lake,
            Some("river_provinces") => Kind::River,
            Some("impassable_seas") => Kind::DeadSea,
            Some("impassable_mountains") => Kind::Waste,
            _ => continue,
        };
        let v: Vec<u32> = n.block().into_iter().flatten().filter_map(|x| x.str()?.parse().ok()).collect();
        let range = n.tag.is_some_and(|t| t.eq_ignore_ascii_case("range")) && v.len() == 2;
        let all: Vec<u32> = if range { (v[0]..=v[1]).collect() } else { v };
        for i in all {
            // a sea may stand in two lists; the one nobody sails decides
            if k == Kind::DeadSea || !out.contains_key(&i) {
                out.insert(i, k);
            }
        }
    }
    out
}

fn stats(w: usize, px: &[u16], n: usize) -> Vec<Stat> {
    px.par_chunks(w * 64)
        .enumerate()
        .fold(
            || vec![Stat::default(); n],
            |mut a, (c, rows)| {
                for (i, v) in rows.iter().enumerate() {
                    if let Some(s) = a.get_mut(*v as usize) {
                        s.add((i % w) as u32, (c * 64 + i / w) as u32);
                    }
                }
                a
            },
        )
        .reduce(
            || vec![Stat::default(); n],
            |mut a, b| {
                for (p, q) in a.iter_mut().zip(b) {
                    let (x, y) = (p.area, q.area);
                    *p = Stat { n: p.n + q.n, sx: p.sx + q.sx, sy: p.sy + q.sy, area: [x[0].min(y[0]), x[1].min(y[1]), x[2].max(y[2]), x[3].max(y[3])] };
                }
                a
            },
        )
}

fn join(a: Option<Area>, b: Option<Area>) -> Option<Area> {
    match (a, b) {
        (Some(a), Some(b)) => Some([a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]),
        (a, b) => a.or(b),
    }
}

impl Land {
    /// How many numbers there is room for.
    pub const ROOM: usize = 1024;

    pub fn load(w: &World) -> Result<Land, String> {
        let root = &w.project().mod_path;
        let (wd, ht, ch, buf) = paint::read_png(&root.join(PICTURE))?;
        let text = parse::read(&root.join(ROWS));
        let mut first = 0u32;
        rows(&text, |live, i, _, _| if live { first = first.max(i + 1) });
        if first == 0 || first as usize + Self::ROOM >= NONE as usize {
            return Err(format!("{ROWS} names {first} provinces"));
        }
        let mut provs = vec![Prov::default(); first as usize + Self::ROOM];
        let (mut spare, mut colors) = (Map::default(), Set::default());
        let mut table = vec![NONE; 1 << 24];
        rows(&text, |live, i, c, name| {
            if live {
                provs[i as usize] = Prov { used: true, color: c, row: name.into(), ..Default::default() };
                table[code(c)] = i as u16;
                colors.insert(c);
            } else if i >= first {
                spare.insert(i as u16, c);
            }
        });
        for (i, k) in kinds(root) {
            if let Some(p) = provs.get_mut(i as usize) {
                p.kind = k;
            }
        }
        for (i, t) in w.titles.iter().enumerate() {
            if let Some(p) = t.province.and_then(|p| provs.get_mut(p as usize)) {
                p.barony = Some(i as u32);
                p.county = t.parent.filter(|c| w.titles[*c as usize].key.starts_with("c_"));
            }
        }
        let t = parse::read(&root.join(TERRAIN));
        let mut plain = "plains".to_string();
        for n in &parse::parse(&t).0 {
            match (n.key, n.str()) {
                (Some("default_land"), Some(v)) => plain = v.into(),
                (Some(k), Some(v)) => {
                    if let Some(p) = k.parse().ok().and_then(|k: usize| provs.get_mut(k)) {
                        p.terrain = v.into();
                    }
                }
                _ => {}
            }
        }
        provs.iter_mut().filter(|p| p.used && p.terrain.is_empty() && p.kind == Kind::Land).for_each(|p| p.terrain = plain.clone());
        let base: Vec<u16> = buf.par_chunks_exact(ch).with_min_len(1 << 16).map(|p| table[code([p[0], p[1], p[2]])]).collect();
        let stat = stats(wd, &base, provs.len());
        Ok(Land { w: wd, h: ht, px: base.clone(), base, stat0: stat.clone(), stat, provs, made: BTreeMap::new(), first: first as u16, spare, colors, undo: vec![], redo: vec![], open: None })
    }

    pub fn at(&self, x: i64, y: i64) -> Option<u16> {
        (x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h).then(|| self.px[y as usize * self.w + x as usize]).filter(|v| *v != NONE)
    }
    pub fn name(&self, w: &World, i: u16) -> String {
        if let Some(m) = self.made.get(&i) {
            return if m.name.is_empty() { "New barony".into() } else { m.name.clone() };
        }
        let p = &self.provs[i as usize];
        match p.barony {
            Some(b) => w.name(&w.titles[b as usize].key),
            None if p.row.is_empty() => format!("Province {i}"),
            None => p.row.clone(),
        }
    }
    pub fn county(&self, w: &World, i: u16) -> Option<u32> {
        self.made.get(&i).map_or(self.provs[i as usize].county, |m| w.title_ix.get(&m.county).copied())
    }
    pub fn terrain(&self, i: u16) -> &str {
        self.made.get(&i).map_or(&self.provs[i as usize].terrain, |m| &m.terrain)
    }
    fn free(&self, v: u16, o: Over) -> bool {
        let p = match self.provs.get(v as usize) {
            Some(p) if v != NONE => p,
            _ => return o == Over::All,
        };
        match o {
            Over::All => true,
            Over::Land => p.kind == Kind::Land,
            Over::Province(i) => v == i,
            Over::County(c) => p.kind == Kind::Land && p.county == Some(c),
        }
    }
    fn set(&mut self, i: u32, to: u16) -> bool {
        let old = self.px[i as usize];
        if old == to {
            return false;
        }
        let (x, y) = (i % self.w as u32, i / self.w as u32);
        self.px[i as usize] = to;
        if let Some(s) = self.stat.get_mut(old as usize) {
            s.take(x, y);
        }
        if let Some(s) = self.stat.get_mut(to as usize) {
            s.add(x, y);
        }
        self.open.get_or_insert_default().px.push((i, old, to));
        true
    }
    fn set_all(&mut self, v: impl IntoIterator<Item = (u32, u16)>) -> Option<Area> {
        let mut a = None;
        for (i, to) in v {
            if self.set(i, to) {
                let (x, y) = (i % self.w as u32, i / self.w as u32);
                a = join(a, Some([x, y, x, y]));
            }
        }
        a
    }

    // ---------- tools

    /// One stretch of a brush stroke, from `a` to `b`. Call `done` when the hand lifts.
    pub fn dab(&mut self, a: (f32, f32), b: (f32, f32), r: f32, to: u16, over: Over) -> Option<Area> {
        let r = r.max(0.5);
        let (x0, x1) = ((a.0.min(b.0) - r).floor().max(0.) as usize, ((a.0.max(b.0) + r).ceil().max(0.) as usize).min(self.w));
        let (y0, y1) = ((a.1.min(b.1) - r).floor().max(0.) as usize, ((a.1.max(b.1) + r).ceil().max(0.) as usize).min(self.h));
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = (dx * dx + dy * dy).max(1e-6);
        let mut v = Vec::new();
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f32 + 0.5 - a.0, y as f32 + 0.5 - a.1);
                let t = ((px * dx + py * dy) / l).clamp(0., 1.);
                let i = y * self.w + x;
                if (px - t * dx).powi(2) + (py - t * dy).powi(2) <= r * r && self.free(self.px[i], over) {
                    v.push((i as u32, to));
                }
            }
        }
        self.set_all(v)
    }
    /// Closes the step that is open; undo takes it back as one.
    pub fn done(&mut self, label: &str) {
        if let Some(mut e) = self.open.take() {
            if e.px.is_empty() && e.made.is_empty() {
                return;
            }
            e.label = label.into();
            self.undo.push(e);
            self.redo.clear();
        }
    }
    /// The whole connected piece under a point.
    pub fn piece(&self, x: u32, y: u32) -> Vec<u32> {
        let (w, h) = (self.w, self.h);
        let s = y as usize * w + x as usize;
        let v = self.px[s];
        let mut seen = Set::default();
        let (mut out, mut todo) = (Vec::new(), vec![s as u32]);
        seen.insert(s as u32);
        while let Some(i) = todo.pop() {
            out.push(i);
            let (x, y) = (i as usize % w, i as usize / w);
            for j in [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w as u32), (y + 1 < h).then(|| i + w as u32)].into_iter().flatten() {
                if self.px[j as usize] == v && seen.insert(j) {
                    todo.push(j);
                }
            }
        }
        out
    }
    pub fn fill(&mut self, x: u32, y: u32, to: u16, over: Over) -> Result<Option<Area>, String> {
        let v = self.px[y as usize * self.w + x as usize];
        if !self.free(v, over) {
            return Err("This lies outside what may be painted over.".into());
        }
        let p = self.piece(x, y);
        let a = self.set_all(p.into_iter().map(|i| (i, to)));
        self.done("Fill");
        Ok(a)
    }
    /// Points of a province on the smaller side of a line.
    pub fn side(&self, id: u16, a: (f32, f32), b: (f32, f32)) -> Result<Vec<u32>, String> {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        if dx.hypot(dy) < 2. {
            return Err("Draw a line across the province.".into());
        }
        let (mut l, mut r) = (Vec::new(), Vec::new());
        self.each(id, |i, x, y| {
            let s = dx * (y as f32 + 0.5 - a.1) - dy * (x as f32 + 0.5 - a.0);
            if s > 0. { l.push(i) } else { r.push(i) }
        });
        let v = if l.len() < r.len() { l } else { r };
        if v.is_empty() { Err("The line does not divide the province.".into()) } else { Ok(v) }
    }
    /// Points inside a drawn outline that may be painted over.
    pub fn inside(&self, line: &[(f32, f32)], over: Over) -> Vec<u32> {
        let (y0, y1) = line.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
        let mut out = Vec::new();
        for y in y0.max(0.) as usize..(y1.max(0.).ceil() as usize).min(self.h) {
            let c = y as f32 + 0.5;
            let mut xs: Vec<f32> = (0..line.len())
                .filter_map(|i| {
                    let (p, q) = (line[i], line[(i + 1) % line.len()]);
                    ((p.1 <= c) != (q.1 <= c)).then(|| p.0 + (c - p.1) / (q.1 - p.1) * (q.0 - p.0))
                })
                .collect();
            xs.sort_by(f32::total_cmp);
            for s in xs.chunks_exact(2) {
                for x in (s[0] - 0.5).ceil().max(0.) as usize..((s[1] - 0.5).ceil().max(0.) as usize).min(self.w) {
                    let i = y * self.w + x;
                    if self.free(self.px[i], over) {
                        out.push(i as u32);
                    }
                }
            }
        }
        out
    }
    pub fn give(&mut self, v: Vec<u32>, to: u16, label: &str) -> Option<Area> {
        let a = self.set_all(v.into_iter().map(|i| (i, to)));
        self.done(label);
        a
    }
    /// A new barony out of these points. It lies in the county most of them come from.
    pub fn make(&mut self, w: &World, v: Vec<u32>, label: &str) -> Result<(u16, Option<Area>), String> {
        let mut n: Map<u16, u32> = Map::default();
        v.iter().for_each(|i| *n.entry(self.px[*i as usize]).or_default() += 1);
        let from = n.iter().filter(|(k, _)| self.county(w, **k.min(&&(self.provs.len() as u16 - 1))).is_some()).max_by_key(|x| (*x.1, std::cmp::Reverse(*x.0))).map(|x| *x.0);
        let from = from.ok_or("A new barony has to be cut out of land that lies in a county.")?;
        let id = (self.first..self.provs.len() as u16).find(|i| !self.made.contains_key(i)).ok_or("There is no number left.")?;
        let c = self.county(w, from).unwrap();
        let src = self.made.get(&from).map_or(from, |m| m.from);
        let m = Made { county: w.titles[c as usize].key.clone(), from: src, color: self.new_color(id), terrain: self.terrain(from).to_string(), holding: "none".into(), ..Default::default() };
        self.put_made(id, m.clone());
        self.open.get_or_insert_default().made.push((id, m));
        let a = self.set_all(v.into_iter().map(|i| (i, id)));
        self.done(label);
        Ok((id, a))
    }
    fn new_color(&self, id: u16) -> [u8; 3] {
        let taken: Set<[u8; 3]> = self.made.values().map(|m| m.color).collect();
        let ok = |c: &[u8; 3]| !self.colors.contains(c) && !taken.contains(c) && *c != [0; 3] && *c != [255; 3];
        let mut d = paint::Dice(id as u64 + 77);
        self.spare.get(&id).copied().filter(ok).unwrap_or_else(|| std::iter::repeat_with(|| [0; 3].map(|_: u8| d.below(256) as u8)).find(ok).unwrap())
    }
    fn put_made(&mut self, id: u16, m: Made) {
        self.provs[id as usize] = Prov { used: true, color: m.color, kind: Kind::Land, terrain: m.terrain.clone(), ..Default::default() };
        self.made.insert(id, m);
    }
    /// Gives a new barony's land back to what it was and forgets it.
    pub fn unmake(&mut self, id: u16) -> Option<Area> {
        let mut v = Vec::new();
        self.each(id, |i, _, _| v.push(i));
        let from = self.made.get(&id)?.from;
        let b: Vec<(u32, u16)> = v.into_iter().map(|i| (i, Some(self.base[i as usize]).filter(|b| *b != id).unwrap_or(from))).collect();
        let a = self.set_all(b);
        // what came before belongs to a barony that is gone
        self.open = None;
        self.undo.clear();
        self.redo.clear();
        self.made.remove(&id);
        self.provs[id as usize] = Prov::default();
        a
    }

    pub fn can_undo(&self) -> Option<&str> {
        self.undo.last().map(|e| e.label.as_str())
    }
    pub fn can_redo(&self) -> Option<&str> {
        self.redo.last().map(|e| e.label.as_str())
    }
    pub fn undo(&mut self) -> Option<Area> {
        let mut e = self.undo.pop()?;
        let a = self.set_all(e.px.iter().rev().map(|(i, o, _)| (*i, *o)).collect::<Vec<_>>());
        self.open = None;
        for (id, m) in &mut e.made {
            // the name given since is kept for a redo
            if let Some(x) = self.made.remove(id) {
                *m = x;
            }
            self.provs[*id as usize] = Prov::default();
        }
        self.redo.push(e);
        a
    }
    pub fn redo(&mut self) -> Option<Area> {
        let e = self.redo.pop()?;
        for (id, m) in &e.made {
            self.put_made(*id, m.clone());
        }
        let a = self.set_all(e.px.iter().map(|(i, _, n)| (*i, *n)).collect::<Vec<_>>());
        self.open = None;
        self.undo.push(e);
        a
    }
    /// Everything as the mod has it.
    pub fn reset(&mut self) -> Option<Area> {
        let a = self.changed();
        self.px.copy_from_slice(&self.base);
        self.stat.clone_from(&self.stat0);
        for id in std::mem::take(&mut self.made).into_keys() {
            self.provs[id as usize] = Prov::default();
        }
        self.undo.clear();
        self.redo.clear();
        self.open = None;
        a
    }

    fn each(&self, id: u16, mut f: impl FnMut(u32, u32, u32)) {
        let s = self.stat[id as usize];
        if s.n == 0 {
            return;
        }
        for y in s.area[1]..=s.area[3] {
            for x in s.area[0]..=s.area[2] {
                let i = y * self.w as u32 + x;
                if self.px[i as usize] == id {
                    f(i, x, y);
                }
            }
        }
    }
    /// Provinces that share an edge with this one.
    pub fn neighbours(&self, id: u16) -> Vec<u16> {
        let mut out = Set::default();
        self.each(id, |_, x, y| out.extend([(-1, 0), (1, 0), (0, -1), (0, 1)].iter().filter_map(|(a, b)| self.at(x as i64 + a, y as i64 + b)).filter(|o| *o != id)));
        out.into_iter().collect()
    }
    /// The smallest box with all that differs from the mod.
    pub fn changed(&self) -> Option<Area> {
        let w = self.w;
        self.px
            .par_chunks(w)
            .zip(self.base.par_chunks(w))
            .enumerate()
            .filter_map(|(y, (a, b))| {
                let x0 = a.iter().zip(b).position(|(a, b)| a != b)?;
                let x1 = a.iter().zip(b).rposition(|(a, b)| a != b)?;
                Some([x0 as u32, y as u32, x1 as u32, y as u32])
            })
            .reduce_with(|a, b| join(Some(a), Some(b)).unwrap())
    }
    /// Provinces that have gained or lost land, with how many points.
    pub fn touched(&self) -> BTreeMap<u16, (u32, u32)> {
        let Some(a) = self.changed() else { return BTreeMap::new() };
        let mut out: BTreeMap<u16, (u32, u32)> = BTreeMap::new();
        for y in a[1] as usize..=a[3] as usize {
            for i in y * self.w + a[0] as usize..=y * self.w + a[2] as usize {
                let (o, n) = (self.base[i], self.px[i]);
                if o != n {
                    out.entry(o).or_default().1 += 1;
                    out.entry(n).or_default().0 += 1;
                }
            }
        }
        out.remove(&NONE);
        out
    }
    fn mask(&self, of: &[u16], id: u16, a: Area, pad: u32) -> (Mask, u32, u32) {
        let (x0, y0) = (a[0].saturating_sub(pad), a[1].saturating_sub(pad));
        let (x1, y1) = ((a[2] + pad).min(self.w as u32 - 1), (a[3] + pad).min(self.h as u32 - 1));
        let (w, h) = ((x1 - x0 + 1) as usize, (y1 - y0 + 1) as usize);
        let mut v = Vec::with_capacity(w * h);
        for y in y0..=y1 {
            let s = y as usize * self.w + x0 as usize;
            v.extend(of[s..s + w].iter().map(|p| *p == id));
        }
        (Grid { w, h, v }, x0, y0)
    }
    /// Pieces of a province that came off since: each with its points. The largest piece is the province itself.
    fn loose(&self, id: u16) -> Vec<Vec<u32>> {
        let s = self.stat[id as usize];
        if s.n == 0 {
            return vec![];
        }
        let (m, x0, y0) = self.mask(&self.px, id, s.area, 0);
        let (lab, size) = paint::pieces(&m);
        if size.len() < 3 {
            return vec![];
        }
        let main = (1..size.len()).max_by_key(|i| size[*i]).unwrap();
        let mut out = vec![Vec::new(); size.len()];
        let mut new = vec![false; size.len()];
        for (k, l) in lab.iter().enumerate().filter(|(_, l)| **l != 0 && **l as usize != main) {
            let (x, y) = (x0 as usize + k % m.w, y0 as usize + k / m.w);
            let i = y * self.w + x;
            out[*l as usize].push(i as u32);
            // an island that always was one has the same shore as before
            let near = [(x > 0).then(|| i - 1), (x + 1 < self.w).then(|| i + 1), (y > 0).then(|| i - self.w), (y + 1 < self.h).then(|| i + self.w)];
            new[*l as usize] |= self.base[i] != id || near.into_iter().flatten().any(|j| self.base[j] == id && self.px[j] != id);
        }
        out.into_iter().zip(new).filter(|(v, n)| *n && !v.is_empty()).map(|x| x.0).collect()
    }
    /// Gives loose crumbs to the neighbour they touch most. Returns how many there were.
    pub fn tidy(&mut self) -> (usize, Option<Area>) {
        let (mut n, mut a) = (0, None);
        for _ in 0..3 {
            let all: Vec<Vec<u32>> = self.touched().keys().flat_map(|id| self.loose(*id)).filter(|v| v.len() as u32 <= CRUMB).collect();
            if all.is_empty() {
                break;
            }
            for v in all {
                let me = self.px[v[0] as usize];
                let water = self.provs[me as usize].kind.water();
                let mut near: Map<u16, u32> = Map::default();
                for i in &v {
                    let (x, y) = (*i as usize % self.w, *i as usize / self.w);
                    for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                        if let Some(o) = self.at(x as i64 + dx, y as i64 + dy).filter(|o| *o != me && self.provs[*o as usize].kind.water() == water) {
                            *near.entry(o).or_default() += 1;
                        }
                    }
                }
                if let Some((to, _)) = near.into_iter().max_by_key(|x| (x.1, x.0)) {
                    a = join(a, self.set_all(v.into_iter().map(|i| (i, to))));
                    n += 1;
                }
            }
        }
        self.done("Tidy up");
        (n, a)
    }
    /// Do two provinces touch, corners included?
    fn touch(&self, of: &[u16], st: &[Stat], a: u16, b: u16) -> bool {
        let s = st[a as usize];
        s.n > 0
            && (s.area[1]..=s.area[3]).any(|y| {
                (s.area[0]..=s.area[2]).any(|x| {
                    of[y as usize * self.w + x as usize] == a
                        && (-1i64..=1).any(|dy| {
                            (-1i64..=1).any(|dx| {
                                let (p, q) = (x as i64 + dx, y as i64 + dy);
                                p >= 0 && q >= 0 && p < self.w as i64 && q < self.h as i64 && of[q as usize * self.w + p as usize] == b
                            })
                        })
                })
            })
    }

    // ---------- pictures from elsewhere, and drafts

    /// Takes in a province picture painted in another program. Land in a colour no row knows becomes new baronies.
    pub fn take(&mut self, w: &World, file: &Path) -> Result<(Option<Area>, Vec<String>), String> {
        let (wd, ht, ch, buf) = paint::read_png(file)?;
        if (wd, ht) != (self.w, self.h) {
            return Err(format!("The picture is {wd} x {ht}; the map is {} x {}.", self.w, self.h));
        }
        let mut table = vec![NONE; 1 << 24];
        self.provs.iter().enumerate().filter(|p| p.1.used).for_each(|(i, p)| table[code(p.color)] = i as u16);
        let (mut v, mut new, mut soft) = (Vec::new(), BTreeMap::<[u8; 3], Vec<u32>>::new(), 0usize);
        for (i, p) in buf.chunks_exact(ch).enumerate() {
            // where a layer is empty the map stays as it is
            if ch == 4 && p[3] < 255 {
                soft += (p[3] > 0) as usize;
                continue;
            }
            let c = [p[0], p[1], p[2]];
            match table[code(c)] {
                NONE if self.px[i] != NONE => new.entry(c).or_default().push(i as u32),
                x if x != NONE && x != self.px[i] => v.push((i as u32, x)),
                _ => {}
            }
        }
        let mut said = Vec::new();
        if soft > 0 {
            said.push(format!("{soft} half see-through points were left out. Paint with a hard pencil."));
        }
        let mut a = self.set_all(v);
        self.done("Picture");
        let (big, few): (Vec<_>, Vec<_>) = new.into_iter().partition(|x| x.1.len() as u32 >= SMALL);
        if big.len() > 200 {
            self.undo();
            return Err(format!("{} colours in the picture belong to no province. Is this the province map, saved without smoothing?", big.len()));
        }
        for (c, v) in big {
            let (x, y) = (v[0] as usize % wd, v[0] as usize / wd);
            match self.make(w, v, "New barony") {
                Ok((id, b)) => {
                    a = join(a, b);
                    // the painter's colour is kept, so the next picture from there fits
                    self.made.get_mut(&id).unwrap().color = c;
                    self.provs[id as usize].color = c;
                    said.push(format!("The colour {c:?} at {x}, {y} became a new barony, number {id}."));
                }
                Err(e) => said.push(format!("The colour {c:?} at {x}, {y}: {e}")),
            }
        }
        if !few.is_empty() {
            said.push(format!("{} points in {} unknown colours were left out.", few.iter().map(|x| x.1.len()).sum::<usize>(), few.len()));
        }
        Ok((a, said))
    }
    /// Only what has changed, on an empty ground of the map's size: a layer for the Photoshop file.
    pub fn layer(&self, to: &Path) -> Result<(), String> {
        let v = self.px.par_iter().zip(&self.base).map(|(n, o)| if n == o || *n == NONE { [0; 4] } else { let c = self.provs[*n as usize].color; [c[0], c[1], c[2], 255] }).collect();
        paint::write_png(to, &Grid { w: self.w, h: self.h, v })
    }
    pub fn draft(&self, name: &str) -> Draft {
        let mut runs: Vec<[u32; 4]> = Vec::new();
        if let Some(a) = self.changed() {
            for y in a[1] as usize..=a[3] as usize {
                for i in y * self.w + a[0] as usize..=y * self.w + a[2] as usize {
                    let (o, n) = (self.base[i] as u32, self.px[i] as u32);
                    if o != n {
                        match runs.last_mut() {
                            Some(r) if r[0] + r[1] == i as u32 && r[2] == o && r[3] == n => r[1] += 1,
                            _ => runs.push([i as u32, 1, o, n]),
                        }
                    }
                }
            }
        }
        Draft { name: name.into(), made: self.made.clone(), drop_roads: false, size: [self.w as u32, self.h as u32], runs }
    }
    /// Lays a draft on the map as it is now. Returns what no longer fitted.
    pub fn open(&mut self, d: &Draft) -> Result<Vec<String>, String> {
        if d.size != [self.w as u32, self.h as u32] {
            return Err("The draft was painted on a map of another size.".into());
        }
        let bad = |r: &&[u32; 4]| r[0] as usize + r[1] as usize > self.px.len() || r[3] > NONE as u32;
        if d.runs.iter().any(|r| bad(&r)) {
            return Err("The draft is damaged.".into());
        }
        self.reset();
        let mut said = Vec::new();
        // numbers given out since then are somebody else's now
        let mut now: Map<u32, u16> = Map::default();
        for (k, (old, m)) in d.made.iter().enumerate() {
            let id = self.first + k as u16;
            if id as usize >= self.provs.len() {
                return Err("The draft has more new baronies than there is room for.".into());
            }
            let mut m = m.clone();
            if self.colors.contains(&m.color) || self.made.values().any(|x| x.color == m.color) {
                m.color = self.new_color(id);
            }
            now.insert(*old as u32, id);
            self.put_made(id, m);
        }
        let mut lost = 0;
        let mut v = Vec::new();
        for r in &d.runs {
            let to = now.get(&r[3]).copied().unwrap_or(r[3] as u16);
            let known = self.provs.get(to as usize).is_some_and(|p| p.used);
            for i in r[0]..r[0] + r[1] {
                let b = self.base[i as usize];
                if b == to {
                } else if b as u32 == r[2] && known {
                    v.push((i, to));
                } else {
                    lost += 1;
                }
            }
        }
        if lost > 0 {
            said.push(format!("The map has changed since this draft was saved: {lost} points were left as the mod has them."));
        }
        self.set_all(v);
        self.open = None;
        Ok(said)
    }

    // ---------- checks

    pub fn check(&self, w: &World, drop_roads: bool) -> Vec<Note> {
        let t = self.touched();
        let mut out = Vec::new();
        let mut say = |stop: bool, text: String, at: Option<(u32, u32)>| out.push(Note { stop, text, at });
        let mid = |i: u16| { let s = if self.stat[i as usize].n > 0 { self.stat[i as usize] } else { self.stat0[i as usize] }; let c = s.centre(); Some((c.0 as u32, c.1 as u32)) };
        let mut keys: Set<&str> = Set::default();
        for (id, m) in &self.made {
            let n = self.name(w, *id);
            if m.name.trim().is_empty() {
                say(true, format!("The new barony {id} has no name."), mid(*id));
            } else if m.name.contains(['"', '\n', '$', '[', '#']) {
                say(true, format!("{n}: a name cannot have quotes, $, [ or #."), mid(*id));
            }
            let k = m.key.strip_prefix("b_").unwrap_or("");
            if k.is_empty() || !k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-".contains(c)) {
                say(true, format!("{n}: its key has to be b_ and plain small letters."), mid(*id));
            } else if w.title_ix.contains_key(&m.key) || !keys.insert(&m.key) {
                say(true, format!("{n}: there is a title {} already.", m.key), mid(*id));
            }
            if !m.county.starts_with("c_") || !w.title_ix.contains_key(&m.county) {
                say(true, format!("{n}: there is no county {}.", m.county), mid(*id));
            }
            if !m.terrain.chars().all(|c| c.is_ascii_lowercase() || c == '_') || m.terrain.is_empty() || !HOLDINGS.contains(&m.holding.as_str()) {
                say(true, format!("{n} needs a terrain and a holding."), mid(*id));
            }
            if self.stat[*id as usize].n == 0 {
                say(true, format!("{n} has no land. Paint some, or take it back."), None);
            }
        }
        let mut water = 0;
        for id in t.keys() {
            let (s, s0, p) = (&self.stat[*id as usize], &self.stat0[*id as usize], &self.provs[*id as usize]);
            let n = self.name(w, *id);
            if p.kind != Kind::Land {
                water += 1;
            }
            if s.n == 0 && s0.n > 0 {
                let c = p.county.filter(|c| w.titles[*c as usize].children.first() == p.barony.as_ref());
                say(true, format!("{n} has no land left{}. The game needs every province it knows.", c.map_or(String::new(), |c| format!(", and it is the capital of {}", w.name(&w.titles[c as usize].key)))), mid(*id));
            } else if s.n > 0 && s.n < SMALL && (s0.n == 0 || s.n < s0.n) {
                say(false, format!("{n} has only {} and will be hard to click.", points(s.n)), mid(*id));
            }
            for v in self.loose(*id) {
                let at = (v[0] % self.w as u32, v[0] / self.w as u32);
                say(false, format!("{n} has a loose piece of {}.", points(v.len() as u32)), Some(at));
            }
        }
        if water > 0 {
            say(false, format!("Water or wasteland changes too ({water} of the provinces). Coast, rivers and heights in the picture of the land stay as they are."), None);
        }
        for (road, a, b) in self.cut_roads(w, &t) {
            let n = format!("The road {road} runs from {} to {}, which no longer touch", self.name(w, a), self.name(w, b));
            say(!drop_roads, if drop_roads { format!("{n}; it will be taken out.") } else { format!("{n}. Let them touch again, or have such roads taken out.") }, mid(a));
        }
        for (a, b, p) in self.straits(&w.project().mod_path) {
            let i = p.1 as usize * self.w + p.0 as usize;
            if self.base[i] != self.px[i] {
                say(false, format!("The crossing from {} to {} is drawn to a point that changed hands (adjacencies.csv).", self.name(w, a), self.name(w, b)), Some(p));
            }
        }
        out.sort_by_key(|n| !n.stop);
        out
    }
    /// Crossings with the points they are drawn between.
    fn straits(&self, root: &Path) -> Vec<(u16, u16, (u32, u32))> {
        let t = parse::read(&root.join("map_data/adjacencies.csv"));
        let mut out = Vec::new();
        for l in t.lines() {
            let f: Vec<i64> = l.split(';').map(|x| x.trim().parse().unwrap_or(-1)).collect();
            if f.len() < 8 || f[0] <= 0 || f[1] <= 0 || f[0].max(f[1]) >= self.provs.len() as i64 {
                continue;
            }
            for (x, y) in [(f[4], f[5]), (f[6], f[7])] {
                let y = self.h as i64 - y;
                if x >= 0 && x < self.w as i64 && y >= 0 && y < self.h as i64 {
                    out.push((f[0] as u16, f[1] as u16, (x as u32, y as u32)));
                }
            }
        }
        out
    }
    /// Provinces that a strait or a river crossing joins.
    fn joined(&self, root: &Path) -> Set<(u16, u16)> {
        let t = parse::read(&root.join("map_data/adjacencies.csv"));
        t.lines().filter_map(|l| { let mut f = l.split(';').map(|x| x.trim().parse::<u16>().ok()); let (a, b) = (f.next()??, f.next()??); Some((a.min(b), a.max(b))) }).collect()
    }
    fn cut_roads(&self, w: &World, t: &BTreeMap<u16, (u32, u32)>) -> Vec<(String, u16, u16)> {
        if t.is_empty() {
            return vec![];
        }
        let steps: Vec<(String, u16, u16)> = crate::world::each(&w.project().mod_path, "common/roads/road_types", |ns| {
            let mut v = Vec::new();
            for (k, p) in ns.iter().filter_map(|n| Some((n.key?, road(n)?))) {
                v.extend(p.windows(2).filter(|x| t.contains_key(&x[0]) || t.contains_key(&x[1])).map(|x| (k.to_string(), x[0], x[1])));
            }
            v
        })
        .into_iter()
        .flat_map(|x| x.2)
        .collect();
        let ok = |i: u16| (i as usize) < self.provs.len();
        let joined = self.joined(&w.project().mod_path);
        steps.into_par_iter().filter(|(_, a, b)| ok(*a) && ok(*b) && !joined.contains(&(*a.min(b), *a.max(b))) && self.touch(&self.base, &self.stat0, *a, *b) && !self.touch(&self.px, &self.stat, *a, *b)).collect()
    }

    /// Steps of roads on land whose provinces do not touch on the map as the mod has it.
    pub fn cut_steps(&self, w: &World) -> Vec<(String, u16, u16)> {
        let joined = self.joined(&w.project().mod_path);
        crate::world::each(&w.project().mod_path, "common/roads/road_types", |ns| {
            ns.iter().filter_map(|n| Some((n.key?, road(n)?))).flat_map(|(k, p)| p.windows(2).map(|x| (k.to_string(), x[0], x[1])).collect::<Vec<_>>()).collect::<Vec<_>>()
        })
        .into_iter()
        .flat_map(|x| x.2)
        .collect::<Vec<_>>()
        .into_par_iter()
        .filter(|(_, a, b)| a.max(b) < &(self.provs.len() as u16) && !joined.contains(&(*a.min(b), *a.max(b))) && !self.touch(&self.base, &self.stat0, *a, *b))
        .collect()
    }

    /// What is wrong with the map as the mod has it.
    pub fn faults(&self, w: &World) -> Vec<Note> {
        let mut out = Vec::new();
        let none = self.base.iter().filter(|v| **v == NONE).count();
        if none > 0 {
            let i = self.base.iter().position(|v| *v == NONE).unwrap();
            out.push(Note { stop: true, text: format!("{none} points have a colour {ROWS} does not name."), at: Some(((i % self.w) as u32, (i / self.w) as u32)) });
        }
        let live = |i: &usize| self.provs[*i].used && *i > 0;
        for i in (0..self.provs.len()).filter(live).filter(|i| self.stat0[*i].n == 0 && self.provs[*i].barony.is_some()) {
            out.push(Note { stop: true, text: format!("{} (province {i}) has no land on the map.", self.name(w, i as u16)), at: None });
        }
        let gone = (0..self.provs.len()).filter(live).filter(|i| self.stat0[*i].n == 0 && self.provs[*i].barony.is_none()).count();
        if gone > 0 {
            out.push(Note { stop: false, text: format!("{gone} numbers have neither land nor a barony. The game leaves them alone."), at: None });
        }
        for (r, a, b) in self.cut_steps(w) {
            let c = self.stat0[a as usize].centre();
            out.push(Note { stop: true, text: format!("The road {r} runs from {} ({a}) to {} ({b}), which do not touch.", self.name(w, a), self.name(w, b)), at: Some((c.0 as u32, c.1 as u32)) });
        }
        for f in locator_files(&w.project().mod_path) {
            let t = parse::read(&w.project().mod_path.join(&f));
            let have: Set<u32> = instances(&t).1.iter().map(|x| x.id).collect();
            for i in (0..self.provs.len()).filter(live).filter(|i| self.stat0[*i].n > 0 && self.provs[*i].barony.is_some() && !have.contains(&(*i as u32))) {
                let c = self.stat0[i].centre();
                out.push(Note { stop: true, text: format!("{} (province {i}) has no place in {f}.", self.name(w, i as u16)), at: Some((c.0 as u32, c.1 as u32)) });
            }
        }
        for i in (0..self.provs.len()).filter(live).filter(|i| self.provs[*i].barony.is_some() && self.stat0[*i].n > 0 && self.stat0[*i].n < SMALL) {
            let c = self.stat0[i].centre();
            out.push(Note { stop: false, text: format!("{} has only {} points.", self.name(w, i as u16), self.stat0[i].n), at: Some((c.0 as u32, c.1 as u32)) });
        }
        out
    }
}

fn road(n: &Node) -> Option<Vec<u16>> {
    Some(n.block()?.iter().find(|x| x.key == Some("provinces"))?.block()?.iter().filter_map(|x| x.str()?.parse().ok()).collect())
}

// ---------- locators

#[derive(Debug, Clone)]
struct Place {
    id: u32,
    x: f32,
    z: f32,
    /// The whole block, and its position with braces.
    at: (usize, usize),
    pos: (usize, usize),
    height: String,
}
/// Where new ones go (before the closing brace of the list), and all there are.
fn instances(t: &str) -> (Option<usize>, Vec<Place>) {
    let (n, _) = parse::parse(t);
    let Some(l) = n.iter().filter(|n| n.key == Some("game_object_locator")).find_map(|n| n.block()?.iter().find(|x| x.key == Some("instances"))) else { return (None, vec![]) };
    let v = l.block().unwrap_or_default().iter().filter_map(|n| {
        let b = n.block()?;
        let p = b.iter().find(|x| x.key == Some("position"))?;
        let c: Vec<&str> = p.block()?.iter().filter_map(|x| x.str()).collect();
        Some(Place { id: parse::get(b, "id")?.parse().ok()?, x: c.first()?.parse().ok()?, z: c.get(2)?.parse().ok()?, at: n.val_at, pos: p.val_at, height: c[1].into() })
    });
    (Some(l.val_at.1 - 1), v.collect())
}
fn locator_files(root: &Path) -> Vec<String> {
    parse::files(root, LOCATORS, "txt").into_iter().filter(|(_, p)| parse::read(p).contains("game_object_locator")).map(|x| x.0).collect()
}

/// Good places inside a province: how deep in its land each point lies.
struct Inside {
    d: Grid<f32>,
    x0: u32,
    y0: u32,
    most: f32,
    /// Places given out already.
    given: Vec<(f32, f32)>,
}
impl Inside {
    fn new(l: &Land, id: u16) -> Inside {
        let (m, x0, y0) = l.mask(&l.px, id, l.stat[id as usize].area, 1);
        let d = paint::distance(&m);
        let most = d.v.iter().copied().fold(0., f32::max);
        Inside { d, x0, y0, most, given: vec![] }
    }
    fn best(&mut self, score: impl Fn(f32, f32, f32, &[(f32, f32)]) -> f32) -> (f32, f32) {
        let deep = (self.most * 0.5).min(3.);
        let (mut top, mut at) = (f32::MIN, (0., 0.));
        for (i, d) in self.d.v.iter().enumerate().filter(|(_, d)| **d > 0. && **d >= deep) {
            let (x, y) = ((self.x0 as usize + i % self.d.w) as f32 + 0.5, (self.y0 as usize + i / self.d.w) as f32 + 0.5);
            let s = score(x, y, *d, &self.given);
            if s > top {
                (top, at) = (s, (x, y));
            }
        }
        self.given.push(at);
        at
    }
    /// As near to where it stood as the land allows, a little apart from the others.
    fn near(&mut self, p: (f32, f32)) -> (f32, f32) {
        self.best(|x, y, _, g| {
            let close = g.iter().map(|q| (x - q.0).hypot(y - q.1)).fold(f32::MAX, f32::min);
            -(x - p.0).hypot(y - p.1) - (5. - close).max(0.) * 3.
        })
    }
    fn middle(&mut self) -> (f32, f32) {
        self.best(|_, _, d, _| d)
    }
    /// Apart from the others, but round the middle.
    fn apart(&mut self) -> (f32, f32) {
        let m = self.given[0];
        self.best(|x, y, _, g| g.iter().map(|q| (x - q.0).hypot(y - q.1)).fold(f32::MAX, f32::min) - ((x - m.0).hypot(y - m.1) - 12.).max(0.) * 2.)
    }
}

// ---------- writing

#[derive(Default)]
pub struct Plan {
    pub files: Vec<Bytes>,
    pub stops: Vec<String>,
    pub notes: Vec<String>,
    pub new_faults: Vec<checks::Issue>,
}

/// A text being changed: pieces to put in place of others, by position.
struct Text {
    path: String,
    s: String,
    cuts: Vec<(usize, usize, String)>,
}
impl Text {
    fn open(p: &Project, path: &str) -> Result<Text, String> {
        let b = std::fs::read(p.mod_path.join(path)).map_err(|e| format!("{path}: {e}"))?;
        Ok(Text { path: path.into(), s: String::from_utf8(b).map_err(|_| format!("{path} is not UTF-8"))?, cuts: vec![] })
    }
    fn nl(&self) -> &'static str {
        if self.s.contains("\r\n") { "\r\n" } else { "\n" }
    }
    /// Start of the line after the one this stands in. A line without an end gets one.
    fn after_line(&mut self, i: usize) -> (usize, &'static str) {
        match self.s[i..].find('\n') {
            Some(n) => (i + n + 1, ""),
            None => (self.s.len(), self.nl()),
        }
    }
    fn insert(&mut self, i: usize, t: String) {
        let t = if self.nl() == "\r\n" { t.replace("\r\n", "\n").replace('\n', "\r\n") } else { t };
        self.cuts.push((i, i, t));
    }
    fn insert_after(&mut self, i: usize, t: String) {
        let (at, lead) = self.after_line(i);
        self.insert(at, format!("{lead}{t}"));
    }
    fn finish(mut self) -> (String, String) {
        // stable: what is put in at one place keeps its order
        self.cuts.sort_by_key(|c| c.0);
        let (mut o, mut i) = (String::with_capacity(self.s.len() + 4096), 0);
        for (a, b, t) in &self.cuts {
            o += &self.s[i..*a];
            o += t;
            i = *b;
        }
        o += &self.s[i..];
        (self.path, o)
    }
    fn indent(&self, at: usize) -> String {
        let l = self.s[..at].rfind('\n').map_or(0, |i| i + 1);
        self.s[l..at].chars().take_while(|c| *c == ' ' || *c == '\t').collect()
    }
}
fn find<'a, 'b>(n: &'b [Node<'a>], key: &str) -> Option<&'b Node<'a>> {
    n.iter().find_map(|x| if x.key == Some(key) && x.block().is_some() { Some(x) } else { x.block().and_then(|b| find(b, key)) })
}

impl Land {
    /// Everything that would be written. Nothing is.
    pub fn plan(&self, w: &World, drop_roads: bool) -> Result<Plan, String> {
        let p = w.project();
        let mut o = Plan::default();
        let t = self.touched();
        if t.is_empty() {
            return Err("Nothing has been painted.".into());
        }
        o.stops = self.check(w, drop_roads).into_iter().filter(|n| n.stop).map(|n| n.text).collect();
        if !o.stops.is_empty() {
            return Ok(o);
        }
        // numbers run on without a gap, whatever was taken back on the way
        let num: BTreeMap<u16, u32> = self.made.keys().enumerate().map(|(k, i)| (*i, self.first as u32 + k as u32)).collect();
        let day = chrono::Local::now().format("%Y-%m-%d").to_string();

        o.files.push(self.picture(p)?);
        let mut texts: Vec<Text> = Vec::new();
        if !self.made.is_empty() {
            texts.push(self.rows(p, &num)?);
            texts.extend(self.titles(w, &num, &day)?);
            texts.extend(self.histories(p, &num)?);
            texts.extend(self.grounds(p, &num, &day)?);
            texts.extend(self.regions(p, &num)?);
            self.names(p, &mut o)?;
        }
        if drop_roads {
            texts.extend(self.roads(w, &t, &day)?);
        }
        let (l, moved) = self.locators(p, &t, &num)?;
        texts.extend(l);
        for x in texts.into_iter().filter(|x| !x.cuts.is_empty()) {
            let (path, s) = x.finish();
            o.files.push(Bytes::new(p, path, s.into_bytes())?);
        }
        o.files.retain(|f| f.before.as_deref() != Some(&f.after));
        o.files.sort_by(|a, b| a.path.cmp(&b.path));
        let pts: u32 = t.values().map(|x| x.0).sum();
        o.notes.push(format!("{pts} points change hands between {} provinces; {} new {}; {moved} places of buildings and armies move with the land.", t.len(), self.made.len(), if self.made.len() == 1 { "barony" } else { "baronies" }));
        if p.mod_path.join("map_data/provinces.psd").is_file() {
            o.notes.push("provinces.psd is not changed. Lay the layer with the changes over it, or the next picture saved from it undoes this.".into());
        }
        self.judge(w, &num, &mut o);
        Ok(o)
    }

    /// The picture with only the painted points changed, so that everything else in it stays to the last point.
    fn picture(&self, p: &Project) -> Result<Bytes, String> {
        let f = p.mod_path.join(PICTURE);
        let (w, h, ch, mut buf) = paint::read_png(&f)?;
        let fresh = || format!("{PICTURE} has changed since it was read. Read the mod again; a saved draft is laid on the new map.");
        if (w, h) != (self.w, self.h) {
            return Err(fresh());
        }
        let known: Set<[u8; 3]> = self.provs.iter().take(self.first as usize).filter(|p| p.used).map(|p| p.color).collect();
        let same = buf.par_chunks_exact(ch).with_min_len(1 << 16).zip(&self.base).all(|(c, b)| {
            let c = [c[0], c[1], c[2]];
            if *b == NONE { !known.contains(&c) } else { self.provs[*b as usize].color == c }
        });
        if !same {
            return Err(fresh());
        }
        buf.par_chunks_exact_mut(ch).with_min_len(1 << 16).zip(&self.base).zip(&self.px).for_each(|((c, b), n)| {
            if b != n {
                c[..3].copy_from_slice(&self.provs[*n as usize].color);
            }
        });
        let mut out = Vec::new();
        let e = |x: png::EncodingError| x.to_string();
        let mut k = png::Encoder::new(&mut out, w as u32, h as u32);
        k.set_color(if ch == 4 { png::ColorType::Rgba } else { png::ColorType::Rgb });
        k.set_compression(png::Compression::High);
        let mut k = k.write_header().map_err(e)?;
        k.write_image_data(&buf).map_err(e)?;
        k.finish().map_err(e)?;
        if paint::decode_png(std::io::Cursor::new(&out))?.3 != buf {
            return Err("The new picture could not be read back.".into());
        }
        Bytes::new(p, PICTURE.into(), out)
    }

    fn rows(&self, p: &Project, num: &BTreeMap<u16, u32>) -> Result<Text, String> {
        let mut t = Text::open(p, ROWS)?;
        let mut spare: Map<u32, (usize, usize)> = Map::default();
        let (mut i, mut last) = (0, 0);
        for l in t.s.split_inclusive('\n') {
            let body = l.trim_end();
            if let Some(n) = body.strip_prefix('#').and_then(|x| x.split(';').next()?.parse().ok()) {
                spare.entry(n).or_insert((i, i + body.len()));
            }
            i += l.len();
            if !body.is_empty() {
                last = i - l.len();
            }
        }
        for (id, n) in num {
            let m = &self.made[id];
            let name: String = m.key[2..].to_uppercase();
            let row = format!("{n};{};{};{};{name};x;", m.color[0], m.color[1], m.color[2]);
            match spare.get(n) {
                Some(at) => t.cuts.push((at.0, at.1, row)),
                None => t.insert_after(last, row + "\n"),
            }
        }
        Ok(t)
    }

    fn titles(&self, w: &World, num: &BTreeMap<u16, u32>, day: &str) -> Result<Vec<Text>, String> {
        let p = w.project();
        let mut out: BTreeMap<String, Text> = BTreeMap::new();
        for (id, n) in num {
            let m = &self.made[id];
            let c = w.title_ix[&m.county];
            let src = self.provs[m.from as usize].barony.filter(|b| w.titles[*b as usize].parent == Some(c));
            let by = src.or(w.titles[c as usize].children.last().copied()).ok_or_else(|| format!("{} has no barony to stand beside.", m.county))?;
            let (file, key) = (&w.files[w.titles[by as usize].file as usize], &w.titles[by as usize].key);
            let t = match out.entry(file.clone()) {
                std::collections::btree_map::Entry::Vacant(e) => e.insert(Text::open(p, file)?),
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            };
            let s = t.s.clone();
            let ns = parse::parse(&s).0;
            let b = find(&ns, key).ok_or_else(|| format!("{key} was not found in {file}"))?;
            let color = b.block().and_then(|x| x.iter().find(|x| x.key == Some("color"))).map_or(String::new(), |x| s[x.at.0..x.at.1].to_string());
            let d = t.indent(b.at.0);
            let from = w.titles.get(self.provs[m.from as usize].barony.unwrap_or(by) as usize).map_or("", |x| &x.key);
            let color = if color.is_empty() || color.contains('\n') { String::new() } else { format!("{d}\t{color}\n") };
            let text = format!("{d}{} = {{ # LR {day}: painted out of {from}\n{color}{d}\tprovince = {n}\n{d}}}\n", m.key);
            // a block written on one line with others is rare; the new one then starts a line of its own
            t.insert_after(b.at.1, text);
        }
        Ok(out.into_values().collect())
    }

    fn histories(&self, p: &Project, num: &BTreeMap<u16, u32>) -> Result<Vec<Text>, String> {
        let root = &p.mod_path;
        let want: BTreeMap<String, Vec<u16>> = num.keys().fold(BTreeMap::new(), |mut a, i| {
            a.entry(self.made[i].from.to_string()).or_insert_with(Vec::new).push(*i);
            a
        });
        let mut left: Set<u16> = num.keys().copied().collect();
        let mut out = Vec::new();
        let block = |i: u16, keep: &str| {
            let m = &self.made[&i];
            format!("\n{} = {{\t# {}\n{keep}\tholding = {}\n}}\n", num[&i], m.name, m.holding)
        };
        for (path, full) in parse::files(root, "history/provinces", "txt") {
            let s = parse::read(&full);
            let ns = parse::parse(&s).0;
            let mut t = None;
            for n in &ns {
                let (Some(b), Some(v)) = (n.block(), n.key.and_then(|k| want.get(k))) else { continue };
                let keep: String = b.iter().filter(|x| matches!(x.key, Some("culture" | "rite" | "faith" | "religion")) && x.str().is_some()).map(|x| format!("\t{}\n", &s[x.at.0..x.at.1])).collect();
                for i in v.iter().filter(|i| left.contains(i)).copied().collect::<Vec<_>>() {
                    left.remove(&i);
                    if t.is_none() {
                        t = Some(Text::open(p, &path)?);
                    }
                    t.as_mut().unwrap().insert_after(n.at.1, block(i, &keep));
                }
            }
            out.extend(t);
        }
        if !left.is_empty() {
            let path = parse::files(root, "history/provinces", "txt").pop().ok_or("history/provinces is empty")?.0;
            let mut t = Text::open(p, &path)?;
            let end = t.s.trim_end().len();
            for i in num.keys().filter(|i| left.contains(i)) {
                t.insert_after(end, block(*i, ""));
            }
            out.push(t);
        }
        Ok(out)
    }

    /// Terrain, and how hard the winters are.
    fn grounds(&self, p: &Project, num: &BTreeMap<u16, u32>, day: &str) -> Result<Vec<Text>, String> {
        let mut t = Text::open(p, TERRAIN)?;
        let end = t.s.trim_end().len();
        t.insert_after(end, format!("# LR {day}: baronies painted in the toolkit\n") + &num.iter().map(|(i, n)| format!("{n}={}\n", self.made[i].terrain)).collect::<String>());
        let mut out = vec![t];
        if p.mod_path.join(PROPERTIES).is_file() {
            let mut t = Text::open(p, PROPERTIES)?;
            let s = t.s.clone();
            for x in &parse::parse(&s).0 {
                for (i, n) in num.iter().filter(|(i, _)| x.key == Some(&self.made[*i].from.to_string())) {
                    t.insert_after(x.at.1, format!("# {}\n{n} = {}\n", self.made[i].key, s[x.val_at.0..x.val_at.1].replace("\r\n", "\n")));
                }
            }
            out.push(t);
        }
        Ok(out)
    }

    /// Regions that name provinces one by one take the new one beside the old.
    fn regions(&self, p: &Project, num: &BTreeMap<u16, u32>) -> Result<Vec<Text>, String> {
        fn walk(n: &[Node], f: &mut impl FnMut(&Node)) {
            for x in n {
                if let Some(b) = x.block() {
                    if x.key == Some("provinces") { b.iter().for_each(&mut *f) } else { walk(b, f) }
                }
            }
        }
        let mut out = Vec::new();
        let mut files = parse::files(&p.mod_path, "map_data/geographical_regions", "txt");
        files.extend(parse::files(&p.mod_path, "map_data", "txt").into_iter().filter(|f| f.0 == "map_data/island_region.txt"));
        for (path, full) in files {
            let s = parse::read(&full);
            let mut add = Vec::new();
            walk(&parse::parse(&s).0, &mut |x| {
                if let Some(v) = x.str() {
                    add.extend(num.iter().filter(|(i, _)| self.made[*i].from.to_string() == v).map(|(_, n)| (x.at.1, format!(" {n}"))));
                }
            });
            if !add.is_empty() {
                let mut t = Text::open(p, &path)?;
                add.into_iter().for_each(|(i, x)| t.insert(i, x));
                out.push(t);
            }
        }
        Ok(out)
    }

    fn names(&self, p: &Project, o: &mut Plan) -> Result<(), String> {
        let path = &p.new_baronies;
        let old = std::fs::read(p.mod_path.join(path)).ok();
        let mut s = match old {
            Some(b) => String::from_utf8(b).map_err(|_| format!("{path} is not UTF-8"))?,
            None => "\u{feff}l_english:\n # Baronies painted in the toolkit\n".into(),
        };
        let nl = if s.contains("\r\n") { "\r\n" } else { "\n" };
        if !s.ends_with('\n') {
            s += nl;
        }
        for m in self.made.values() {
            s += &format!(" {}: \"{}\"{nl}", m.key, m.name.trim());
        }
        o.files.push(Bytes::new(p, path.clone(), s.into_bytes())?);
        Ok(())
    }

    fn roads(&self, w: &World, t: &BTreeMap<u16, (u32, u32)>, day: &str) -> Result<Vec<Text>, String> {
        let p = w.project();
        let cut = self.cut_roads(w, t);
        let bad: Map<&str, &(String, u16, u16)> = cut.iter().map(|x| (x.0.as_str(), x)).collect();
        let mut out = Vec::new();
        if bad.is_empty() {
            return Ok(out);
        }
        for (path, full) in parse::files(&p.mod_path, "common/roads/road_types", "txt") {
            let s = parse::read(&full);
            let mut x = Text::open(p, &path)?;
            for n in &parse::parse(&s).0 {
                if let Some((_, a, b)) = n.key.and_then(|k| bad.get(k)) {
                    let body = s[n.at.0..n.at.1].replace('\n', "\n# ");
                    x.cuts.push((n.at.0, n.at.1, format!("# LR {day}: taken out, {a} and {b} no longer touch.{}# {body}", x.nl())));
                }
            }
            out.push(x);
        }
        Ok(out)
    }

    /// Every list of places: those whose ground was taken move back into their own land, new baronies get theirs.
    fn locators(&self, p: &Project, t: &BTreeMap<u16, (u32, u32)>, num: &BTreeMap<u16, u32>) -> Result<(Vec<Text>, usize), String> {
        let mut files: Vec<String> = locator_files(&p.mod_path);
        // the town itself has the first choice of ground
        files.sort_by_key(|f| (!f.ends_with("/building_locators.txt"), f.contains("entrepot"), f.clone()));
        let mut ins: Map<u16, Inside> = Map::default();
        let texts: Vec<Text> = files.iter().map(|f| Text::open(p, f)).collect::<Result<_, _>>()?;
        let places: Vec<(Option<usize>, Vec<Place>)> = texts.par_iter().map(|t| instances(&t.s)).collect();
        let point = |x: f32, z: f32| {
            let (x, y) = (x.floor() as i64, (self.h as f32 - z).floor() as i64);
            (x >= 0 && y >= 0 && x < self.w as i64 && y < self.h as i64).then(|| y as usize * self.w + x as usize)
        };
        let gone = |q: &Place| point(q.x, q.z).is_some_and(|i| self.base[i] as u32 == q.id && self.px[i] as u32 != q.id);
        // what stays where it is keeps the others at a distance
        for (_, v) in &places {
            for q in v.iter().filter(|q| q.id < self.first as u32 && t.contains_key(&(q.id as u16)) && self.stat[q.id as usize].n > 0 && !gone(q)) {
                ins.entry(q.id as u16).or_insert_with(|| Inside::new(self, q.id as u16)).given.push((q.x, self.h as f32 - q.z));
            }
        }
        let mut out = Vec::new();
        let mut moved = 0;
        for (mut x, (end, v)) in texts.into_iter().zip(places) {
            let Some(end) = end else { continue };
            for q in v.iter().filter(|q| t.contains_key(&(q.id as u16)) && gone(q)) {
                let at = ins.entry(q.id as u16).or_insert_with(|| Inside::new(self, q.id as u16)).near((q.x, self.h as f32 - q.z));
                x.cuts.push((q.pos.0, q.pos.1, format!("{{ {:.6} {} {:.6} }}", at.0, q.height, self.h as f32 - at.1)));
                moved += 1;
            }
            let model: Map<u32, &Place> = v.iter().map(|q| (q.id, q)).collect();
            // the closing brace stands on a line of its own; the new ones go before that line
            let line = x.s[..end].rfind('\n').map_or(end, |i| if x.s[i + 1..end].trim().is_empty() { i + 1 } else { end });
            for (id, n) in num {
                let Some(q) = model.get(&(self.made[id].from as u32)).copied().or(v.last()) else { continue };
                let i = ins.entry(*id).or_insert_with(|| Inside::new(self, *id));
                let special = x.path.contains("entrepot");
                let at = if i.given.is_empty() {
                    i.middle()
                } else if special {
                    // the base game lets the store stand where the special building does
                    i.given[i.given.len() - 1]
                } else {
                    i.apart()
                };
                let b = &x.s[q.at.0..q.at.1];
                let (a, z) = (q.pos.0 - q.at.0, q.pos.1 - q.at.0);
                let old = format!("{}{{ {:.6} 0.000000 {:.6} }}{}", &b[..a], at.0, self.h as f32 - at.1, &b[z..]);
                let k = old.find(&q.id.to_string()).unwrap_or(0);
                let new = format!("{}{n}{}", &old[..k], &old[k + q.id.to_string().len()..]);
                let d = x.indent(q.at.0);
                x.insert(line, format!("{d}{new}\n"));
            }
            out.push(x);
        }
        Ok((out, moved))
    }

    /// Reads the mod with the new files in place, and looks for what they break.
    fn judge(&self, w: &World, num: &BTreeMap<u16, u32>, o: &mut Plan) {
        let mut over = Overlay::default();
        for f in o.files.iter().filter(|f| !f.path.ends_with(".png")) {
            let (new, old) = (String::from_utf8_lossy(&f.after).into_owned(), f.before.as_ref().map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default());
            if f.path.ends_with(".txt") {
                let (a, b) = (parse::parse(&old).1, parse::parse(&new).1);
                if b.len() > a.len() {
                    o.stops.push(format!("{}: {} (line {})", f.path, b[0].1, b[0].0));
                }
            }
            if f.path.starts_with(LOCATORS) {
                let (a, b) = (instances(&old).1, instances(&new).1);
                let ids: Set<u32> = b.iter().map(|x| x.id).collect();
                if b.len() != a.len() + num.len() || num.values().any(|n| !ids.contains(n)) {
                    o.stops.push(format!("{}: {} places became {}", f.path, a.len(), b.len()));
                }
            }
            over.insert(f.path.clone(), new);
        }
        if let Some(t) = over.get(ROWS) {
            let (mut n, mut seen) = (0, Map::<[u8; 3], u32>::default());
            rows(t, |live, i, c, _| if live {
                n += 1;
                if let Some(x) = seen.insert(c, i) {
                    o.stops.push(format!("{ROWS}: provinces {x} and {i} have the same colour"));
                }
            });
            let want = self.provs.iter().take(self.first as usize).filter(|p| p.used).count() + num.len();
            if n != want {
                o.stops.push(format!("{ROWS}: {n} rows where there should be {want}"));
            }
        }
        if num.is_empty() {
            return;
        }
        let n = World::load_with(w.project().clone(), &over);
        for (i, id) in num {
            let m = &self.made[i];
            match n.title(&m.key) {
                None => o.stops.push(format!("The barony {} was not made.", m.key)),
                Some(t) => {
                    if t.province != Some(*id) || t.parent.is_none_or(|c| n.titles[c as usize].key != m.county) {
                        o.stops.push(format!("{} does not lie in {} with province {id}.", m.key, m.county));
                    }
                    if n.text(&m.key).as_deref() != Some(m.name.trim()) {
                        o.stops.push(format!("{} has no name in the texts.", m.key));
                    }
                }
            }
        }
        let key = |i: &checks::Issue| (i.kind, i.key.clone(), i.text.clone(), i.date.clone());
        let old: Set<_> = checks::run(w).iter().map(key).collect();
        o.new_faults = checks::run(&n).into_iter().filter(|i| !old.contains(&key(i))).collect();
    }
}

pub fn apply(p: &Project, d: &str, plan: &Plan) -> Result<write::Record, String> {
    if let Some(s) = plan.stops.first() {
        return Err(s.clone());
    }
    write::put(p, plan.files.clone(), &format!("provinces: {d}"))
}

// ---------- drafts

pub fn drafts(p: &Project) -> Vec<(String, std::path::PathBuf)> {
    parse::files(&p.home, "drafts/provinces", "json").into_iter().filter_map(|(_, f)| Some((f.file_stem()?.to_string_lossy().into_owned(), f))).collect()
}
pub fn load(f: &Path) -> Result<Draft, String> {
    serde_json::from_slice(&std::fs::read(f).map_err(|e| format!("{}: {e}", f.display()))?).map_err(|e| format!("{}: {e}", f.display()))
}
pub fn save(p: &Project, d: &Draft) -> Result<std::path::PathBuf, String> {
    let n = crate::project::safe_name(&d.name);
    if n.is_empty() {
        return Err("The draft needs a name.".into());
    }
    let f = p.home.join("drafts/provinces").join(n + ".json");
    crate::project::save(&f, &serde_json::to_string(d).map_err(|e| e.to_string())?)?;
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A small sheet: two provinces side by side in one county, a third beyond, water on the right.
    fn sheet() -> (World, Land) {
        let home = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
        let mut p = Project::load(&home.join("projects/lux_renata.json")).unwrap();
        p.mod_path = "no_such_folder".into();
        let mut w = World { project: Some(p), ..Default::default() };
        for (k, parent, province) in [("c_a", None, None), ("b_a", Some(0), Some(1)), ("b_b", Some(0), Some(2)), ("c_c", None, None), ("b_c", Some(3), Some(3))] {
            let i = w.titles.len() as u32;
            w.title_ix.insert(k.into(), i);
            w.titles.push(crate::world::Title { key: k.into(), parent, province, ..Default::default() });
            if let Some(p) = parent {
                w.titles[p as usize].children.push(i);
            }
        }
        let (wd, h) = (40usize, 20usize);
        let base: Vec<u16> = (0..wd * h).map(|i| (i % wd / 10) as u16 + 1).collect();
        let mut provs = vec![Prov::default(); 20];
        for (i, (b, c, k)) in [(Some(1), Some(0), Kind::Land), (Some(2), Some(0), Kind::Land), (Some(4), Some(3), Kind::Land), (None, None, Kind::Sea)].into_iter().enumerate() {
            provs[i + 1] = Prov { used: true, color: [i as u8 + 1, 0, 0], barony: b, county: c, kind: k, terrain: "hills".into(), ..Default::default() };
        }
        let stat = stats(wd, &base, 20);
        let colors = provs.iter().filter(|p| p.used).map(|p| p.color).collect();
        let l = Land { w: wd, h, px: base.clone(), base, stat0: stat.clone(), stat, provs, made: BTreeMap::new(), first: 5, spare: Map::default(), colors, undo: vec![], redo: vec![], open: None };
        (w, l)
    }
    fn whole(l: &Land) {
        let s = stats(l.w, &l.px, l.provs.len());
        for (a, b) in s.iter().zip(&l.stat) {
            assert_eq!((a.n, a.sx, a.sy), (b.n, b.sx, b.sy));
        }
    }
    #[test]
    fn brush_and_back() {
        let (w, mut l) = sheet();
        l.dab((12., 10.), (35., 10.), 3., 1, Over::Land);
        l.done("Brush");
        whole(&l);
        assert_eq!(l.at(20, 10), Some(1));
        assert_eq!(l.at(31, 10), Some(4), "water stays");
        assert!(l.stat[1].n > 300);
        // the stroke cuts both provinces in two
        let n = l.check(&w, true);
        assert_eq!(n.iter().filter(|n| n.text.contains("loose piece")).count(), 2, "{n:?}");
        l.undo();
        assert_eq!(l.px, l.base);
        whole(&l);
        l.redo();
        assert_eq!(l.at(20, 10), Some(1));
        l.reset();
        l.dab((12., 10.), (35., 10.), 3., 1, Over::Province(2));
        assert_eq!((l.at(15, 10), l.at(22, 10)), (Some(1), Some(3)));
        l.done("x");
        l.reset();
        l.dab((5., 10.), (25., 10.), 3., 3, Over::County(0));
        assert!(l.touched().keys().eq([1, 2, 3].iter()));
    }
    #[test]
    fn cut_makes_a_barony() {
        let (w, mut l) = sheet();
        let v = l.side(1, (0., 5.), (10., 5.)).unwrap();
        assert_eq!(v.len(), 50);
        let (id, _) = l.make(&w, v, "Cut").unwrap();
        assert_eq!((id, l.stat[5].n, l.stat[1].n), (5, 50, 150));
        assert_eq!((l.made[&5].county.as_str(), l.made[&5].from, l.made[&5].terrain.as_str()), ("c_a", 1, "hills"));
        assert!(l.check(&w, false).iter().any(|n| n.stop && n.text.contains("no name")));
        l.made.get_mut(&5).unwrap().name = "Ä".into();
        l.undo();
        assert!(l.made.is_empty() && l.px == l.base);
        l.redo();
        assert_eq!(l.made[&5].name, "Ä");
        // kept and opened again on the same map
        let d = l.draft("x");
        let px = l.px.clone();
        l.reset();
        assert!(l.open(&d).unwrap().is_empty());
        assert!(l.px == px && l.made.len() == 1);
        // the number is somebody else's by now, and one point of the ground too
        l.reset();
        l.provs[5] = Prov { used: true, color: d.made[&5].color, ..Default::default() };
        l.colors.insert(d.made[&5].color);
        (l.first, l.base[0], l.px[0]) = (6, 3, 3);
        let said = l.open(&d).unwrap();
        assert!(said[0].contains("1 points"), "{said:?}");
        assert_eq!((l.stat[6].n, l.made[&6].color != d.made[&5].color), (49, true));
        l.unmake(6);
        assert_eq!(l.px, l.base);
        assert!(l.side(1, (20., 0.), (20., 9.)).is_err());
    }
    #[test]
    fn outline_fill_tidy() {
        let (_, mut l) = sheet();
        let v = l.inside(&[(2., 2.), (18., 2.), (18., 8.), (2., 8.)], Over::Land);
        assert_eq!(v.len(), 96);
        l.give(v, 3, "Outline");
        assert_eq!(l.at(2, 2), Some(3));
        l.reset();
        l.fill(11, 1, 3, Over::Land).unwrap();
        assert_eq!((l.stat[2].n, l.stat[3].n), (0, 400));
        assert!(l.fill(35, 1, 3, Over::Land).is_err());
        l.reset();
        // a crumb of 3 in the middle of 1 goes back to it
        l.dab((5., 5.), (5., 5.), 1., 3, Over::Land);
        l.done("b");
        assert_eq!(l.tidy().0, 1);
        assert_eq!(l.px, l.base);
        assert_eq!(l.undo().is_some(), true);
        assert!(l.px != l.base);
    }
    #[test]
    fn touching() {
        let (_, mut l) = sheet();
        assert!(l.touch(&l.base, &l.stat0, 1, 2) && !l.touch(&l.base, &l.stat0, 1, 3));
        l.dab((10., -5.), (10., 30.), 3., 3, Over::Land);
        assert!(!l.touch(&l.px, &l.stat, 1, 2));
    }
    #[test]
    fn places() {
        let t = "game_object_locator={\r\n\tname=\"b\"\r\n\tinstances={\r\n\t\t{\r\n\t\t\tid=1\r\n\t\t\tposition={ 2.5 0.0 15.5 }\r\n\t\t}\r\n\t}\r\n}\r\n";
        let (e, v) = instances(t);
        assert_eq!((v.len(), v[0].id, v[0].x, v[0].z), (1, 1, 2.5, 15.5));
        assert_eq!(&t[v[0].pos.0..v[0].pos.1], "{ 2.5 0.0 15.5 }");
        assert_eq!(&t[e.unwrap()..e.unwrap() + 1], "}");
        let (_, mut l) = sheet();
        l.dab((0., 4.), (9., 4.), 6., 2, Over::Land);
        let mut i = Inside::new(&l, 1);
        let p = i.near((2.5, 4.5));
        assert_eq!(l.at(p.0 as i64, p.1 as i64), Some(1));
        let q = i.near((2.5, 4.5));
        assert!((p.0 - q.0).hypot(p.1 - q.1) > 2.);
    }
}
