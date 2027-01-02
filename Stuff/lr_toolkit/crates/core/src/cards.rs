//! The maps of the bookmark screen: drawn from the borders of the day in the style of the base game's. A realm is tinted in its
//! title's colour, the chosen ruler's overlay has a cream outline, the realm above is grey, a ruler without land has a mark.
//! Where portraits stand is worked out too, unless somebody has placed them by hand.
use crate::{
    Date, Map, Project, Set, World,
    history::State,
    paint::{self, *},
    parse::{self, Node, get},
    world::cap,
    write::{self, Bytes},
};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

pub const W: usize = 1920;
pub const H: usize = 1080;
const FOLDER: &str = "gfx/interface/bookmarks";

/// What the bookmark screen of this mod covers, and how its maps are drawn. Measured on the screen; kept in the project file.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Look {
    /// The painted flat map of the mod and of the base game. Where both are given, the base game's is used with the mod's coast.
    pub ground: String,
    pub ground_game: String,
    /// Columns and rows that panels and buttons cover.
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    /// No portrait stands lower than this above the foot.
    pub lowest: f64,
    /// How large portraits are drawn, and how far from its position the game draws one.
    pub scale: f64,
    pub shift: [i32; 2],
    /// Starts from this year on are drawn cold, with burnt edges.
    pub late: Option<i32>,
    /// Bookmark -> words written across a realm, and a title that realm's ruler holds.
    pub names: BTreeMap<String, [String; 2]>,
    /// Title, start of a title or government -> mark of a ruler without land: tent, temple, house, standard, crown.
    pub marks: BTreeMap<String, String>,
    /// Bookmarks that are commented out but kept up to date.
    pub also: Vec<String>,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            ground: String::new(),
            ground_game: "gfx/map/terrain/flat_maps/flatmap.dds".into(),
            left: 330.,
            top: 175.,
            right: 40.,
            bottom: 10.,
            lowest: 80.,
            scale: 1.,
            shift: [0, 0],
            late: None,
            names: BTreeMap::new(),
            marks: BTreeMap::new(),
            also: Vec::new(),
        }
    }
}

/// What somebody set by hand for one bookmark; it wins over what the toolkit works out.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Hand {
    /// Left, top, right and bottom of the piece of map, in points of provinces.png.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crop: Option<[f64; 4]>,
    /// Ruler -> upper left corner of the portrait on the screen.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub at: BTreeMap<String, [i32; 2]>,
}
pub type Hands = BTreeMap<String, Hand>;

fn hand_file(p: &Project) -> std::path::PathBuf {
    p.home.join(format!("projects/{}_bookmark_maps.json", p.stem))
}
pub fn load_hands(p: &Project) -> Result<Hands, String> {
    match std::fs::read(hand_file(p)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", hand_file(p).display())),
        Err(_) => Ok(Hands::new()),
    }
}
pub fn save_hands(p: &Project, h: &Hands) -> Result<(), String> {
    let h: Hands = h.iter().filter(|x| *x.1 != Hand::default()).map(|(k, v)| (k.clone(), v.clone())).collect();
    crate::project::save(&hand_file(p), &(serde_json::to_string_pretty(&h).map_err(|e| e.to_string())? + "\n"))
}

// ---------- bookmarks as the game reads them

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Ruler {
    /// Text key and name of the portrait: bookmark_...
    pub name: String,
    pub person: String,
    pub title: String,
    pub government: String,
    pub kind: String,
    pub position: Option<[i32; 2]>,
    /// The second person on a card has a portrait and no place of their own.
    pub beside: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Card {
    pub key: String,
    pub date: Date,
    pub group: String,
    pub file: String,
    /// Commented out in the mod.
    pub off: bool,
    pub rulers: Vec<Ruler>,
}

/// Takes the # from the lines of bookmarks that are commented out. Every other byte stays where it is.
fn open_closed(t: &str) -> (String, Set<String>) {
    let (mut o, mut off, mut depth) = (String::with_capacity(t.len()), Set::default(), 0i32);
    for l in t.split_inclusive('\n') {
        let b = l.strip_prefix('#');
        if depth == 0 {
            if let Some(k) = b.and_then(|b| b.split('=').next()).map(str::trim).filter(|k| k.starts_with("bm_") && !k.contains(' ') && l.contains('{')) {
                off.insert(k.to_string());
                depth = i32::MIN;
            }
        }
        if depth != 0 {
            let code = b.unwrap_or(l);
            let code = &code[..parse::code_end(code)];
            let d = code.matches('{').count() as i32 - code.matches('}').count() as i32;
            depth = if depth == i32::MIN { d } else { depth + d };
            if b.is_some() {
                o.push(' ');
                o += &l[1..];
                continue;
            }
        }
        o += l;
    }
    (o, off)
}

fn ruler(b: &[Node], beside: bool, out: &mut Vec<Ruler>) {
    let s = |k| get(b, k).unwrap_or("").to_string();
    let n: Vec<i32> = b.iter().find(|n| n.key == Some("position")).and_then(|n| n.block()).into_iter().flatten().filter_map(|x| x.str()?.parse::<f32>().ok()).map(|x| x as i32).collect();
    out.push(Ruler { name: s("name"), person: s("history_id"), title: s("title"), government: s("government"), kind: s("type"), position: n.first_chunk().copied(), beside });
    b.iter().filter(|n| n.key == Some("character")).filter_map(|n| n.block()).for_each(|c| ruler(c, true, out));
}

/// Every bookmark of the mod in the order of its files, the closed ones marked.
pub fn list(w: &World) -> Vec<Card> {
    let root = &w.project().mod_path;
    let mut v = Vec::new();
    for (rel, p) in parse::files(root, "common/bookmarks/bookmarks", "txt") {
        let (t, off) = open_closed(&parse::read(&p));
        for n in &parse::parse(&t).0 {
            let (Some(k), Some(b)) = (n.key, n.block()) else { continue };
            let Some(date) = get(b, "start_date").and_then(Date::key) else { continue };
            let mut rulers = Vec::new();
            b.iter().filter(|n| n.key == Some("character")).filter_map(|n| n.block()).for_each(|c| ruler(c, false, &mut rulers));
            v.push(Card { key: k.into(), date, group: get(b, "group").unwrap_or("").into(), file: rel.clone(), off: off.contains(k), rulers });
        }
    }
    v
}
/// The bookmarks whose maps are kept up to date.
pub fn kept<'a>(w: &World, v: &'a [Card]) -> Vec<&'a Card> {
    v.iter().filter(|c| !c.off || w.project().bookmark_maps.also.contains(&c.key)).collect()
}

/// A draft as a card, so that its map can be seen before the bookmark is in the mod.
pub fn of_draft(d: &crate::drafts::Bookmark) -> Option<Card> {
    let rulers = d.rulers.iter().map(|r| Ruler { name: d.ruler_key(r), person: r.person.clone(), title: r.title.clone(), government: r.government.clone(), ..Default::default() }).collect();
    Some(Card { key: d.key.clone(), date: Date::parse(&d.date)?, group: d.group.clone(), rulers, ..Default::default() })
}

// ---------- the map

pub struct Atlas {
    pub id: Grid<u16>,
    /// By province: middle, box (x0, y0, x1, y1) and points.
    centre: Vec<(f32, f32)>,
    frame: Vec<[u32; 4]>,
    near: Vec<Vec<(u16, u32)>>,
    /// Provinces that are not land of a barony, in the order of default.map; true for water.
    odd: Vec<(u16, bool)>,
    sea: Vec<bool>,
    /// County (title index) -> its provinces.
    of: Map<u32, Vec<u16>>,
    pub ground: Grid<[u8; 3]>,
}

/// Provinces of default.map by kind; true for water. A province named twice keeps its first kind.
fn kinds(root: &Path) -> Vec<(u16, bool)> {
    let t = parse::read(&root.join("map_data/default.map"));
    let (mut v, mut seen) = (Vec::new(), Set::default());
    for n in &parse::parse(&t).0 {
        let (Some(k), Some(b), Some(tag)) = (n.key, n.block(), n.tag) else { continue };
        let x: Vec<u16> = b.iter().filter_map(|x| x.str()?.parse().ok()).collect();
        let all: Vec<u16> = if tag.eq_ignore_ascii_case("range") && x.len() == 2 { (x[0]..=x[1]).collect() } else { x };
        v.extend(all.into_iter().filter(|p| seen.insert(*p)).map(|p| (p, matches!(k, "sea_zones" | "impassable_seas" | "lakes"))));
    }
    v
}

fn provinces(root: &Path) -> Result<Grid<u16>, String> {
    let (w, h, ch, buf) = read_png(&root.join("map_data/provinces.png"))?;
    let mut t = vec![0u16; 1 << 24];
    for l in parse::read(&root.join("map_data/definition.csv")).lines() {
        let f: Vec<u32> = l.split(';').take(4).filter_map(|x| x.trim().parse().ok()).collect();
        if let [id, r, g, b] = f[..] {
            if id > 0 && id < 65536 && r < 256 && g < 256 && b < 256 {
                t[(r << 16 | g << 8 | b) as usize] = id as u16;
            }
        }
    }
    Ok(Grid { w, h, v: buf.par_chunks_exact(ch).with_min_len(1 << 16).map(|p| t[(p[0] as usize) << 16 | (p[1] as usize) << 8 | p[2] as usize]).collect() })
}

fn floats(g: &Rgba) -> Rgb {
    g.map(|c| [c[0] as f32, c[1] as f32, c[2] as f32])
}

/// The painted ground: the base game's picture, and the mod's own where its coast or islands differ.
fn paint_ground(p: &Project, id: &Grid<u16>, sea: &[bool]) -> Result<Grid<[u8; 3]>, String> {
    let l = &p.bookmark_maps;
    let (w, h) = (id.w, id.h);
    let load = |root: &Path, f: &str| -> Result<Rgb, String> {
        let g = floats(&read_dds(&root.join(f))?);
        Ok(if (g.w, g.h) == (w, h) { g } else { resize(&g, w, h) })
    };
    let bytes = |g: &Rgb| g.map(|c| c.map(|x| x.clamp(0., 255.) as u8));
    if l.ground.is_empty() {
        return Ok(bytes(&load(&p.game_path, &l.ground_game)?));
    }
    let a = load(&p.mod_path, &l.ground)?;
    if l.ground_game.is_empty() {
        return Ok(bytes(&a));
    }
    let b = load(&p.game_path, &l.ground_game)?;
    let theirs = provinces(&p.game_path)?;
    if (theirs.w, theirs.h) != (w, h) {
        return Ok(bytes(&a));
    }
    let mut wet = vec![false; 65536];
    kinds(&p.game_path).into_iter().for_each(|(i, s)| wet[i as usize] = s);
    let wa: Mask = id.map(|i| sea[i as usize]);
    let wb: Mask = theirs.map(|i| wet[i as usize]);
    drop(theirs);
    let open = |m: &Mask| grow(&shrink(m, 1), 1);
    let new = grow(&open(&without(&wb, &wa)), 5);
    let gone = open(&without(&wa, &wb));
    let lum = |c: [f32; 3]| (c[0] + c[1] + c[2]) / 3.;
    let (sum, n) = a.v.par_iter().zip(&wa.v).filter(|x| *x.1).map(|x| (lum(*x.0) as f64, 1u64)).reduce(|| (0., 0), |x, y| (x.0 + y.0, x.1 + y.1));
    let mean = (sum / n.max(1) as f64) as f32;
    let f = blur_mask(&new, 1.5);
    let g = blur_mask(&grow(&without(&gone, &new), 2), 1.2);
    let v = (0..w * h)
        .into_par_iter()
        .map(|i| {
            let (c, f, g) = (a.v[i], f.v[i][0], g.v[i][0]);
            let ours = if c[2] - c[0] > 8. { [112., 126., 114.].map(|t| t * (lum(c) / mean).clamp(0.6, 1.4)) } else { c };
            std::array::from_fn(|k| {
                let o = b.v[i][k] * (1. - f) + ours[k] * f;
                (o * (1. - g) + ours[k] * g).clamp(0., 255.) as u8
            })
        })
        .collect();
    Ok(Grid { w, h, v })
}

/// The ground is kept between runs; it is painted again once one of the pictures behind it changes.
fn ground(p: &Project, id: &Grid<u16>, sea: &[bool]) -> Result<Grid<[u8; 3]>, String> {
    let l = &p.bookmark_maps;
    let mut key = String::from("1");
    for f in [p.mod_path.join(&l.ground), p.game_path.join(&l.ground_game), p.mod_path.join("map_data/provinces.png"), p.mod_path.join("map_data/default.map"), p.game_path.join("map_data/provinces.png")] {
        let m = std::fs::metadata(&f).ok();
        let t = m.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |t| t.as_secs());
        key += &format!("|{} {t} {}", f.display(), m.map_or(0, |m| m.len()));
    }
    let (f, k) = (p.home.join("cache/ground.bytes"), p.home.join("cache/ground.txt"));
    if std::fs::read_to_string(&k).is_ok_and(|x| x == key) {
        if let Ok(b) = std::fs::read(&f) {
            if b.len() == id.v.len() * 3 {
                return Ok(Grid { w: id.w, h: id.h, v: b.par_chunks_exact(3).with_min_len(1 << 16).map(|c| [c[0], c[1], c[2]]).collect() });
            }
        }
    }
    let g = paint_ground(p, id, sea)?;
    let _ = std::fs::create_dir_all(p.home.join("cache")).and_then(|_| std::fs::remove_file(&k).or(Ok(()))).and_then(|_| std::fs::write(&f, g.v.as_flattened())).and_then(|_| std::fs::write(&k, key));
    Ok(g)
}

impl Atlas {
    pub fn load(w: &World) -> Result<Atlas, String> {
        let p = w.project();
        let id = provinces(&p.mod_path)?;
        let odd = kinds(&p.mod_path);
        let n = id.v.iter().copied().max().unwrap_or(0).max(odd.iter().map(|x| x.0).max().unwrap_or(0)) as usize + 1;
        let mut sea = vec![false; 65536];
        odd.iter().for_each(|(i, s)| sea[*i as usize] = *s);
        type Acc = (Vec<(u64, u64, u64, [u32; 4])>, Map<(u16, u16), u32>);
        let none = || (vec![(0u64, 0u64, 0u64, [u32::MAX, u32::MAX, 0, 0]); n], Map::default());
        let join = |a: [u32; 4], b: [u32; 4]| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
        let (sum, pairs): Acc = (0..id.h)
            .into_par_iter()
            .fold(none, |mut a: Acc, y| {
                let row = &id.v[y * id.w..(y + 1) * id.w];
                let below = id.v.get((y + 1) * id.w..(y + 2) * id.w);
                for (x, &v) in row.iter().enumerate() {
                    let s = &mut a.0[v as usize];
                    *s = (s.0 + x as u64, s.1 + y as u64, s.2 + 1, join(s.3, [x as u32, y as u32, x as u32, y as u32]));
                    for o in [row.get(x + 1).copied(), below.map(|b| b[x])].into_iter().flatten() {
                        if o != v {
                            *a.1.entry((v.min(o), v.max(o))).or_default() += 1;
                        }
                    }
                }
                a
            })
            .reduce(none, |mut a, b| {
                a.0.iter_mut().zip(b.0).for_each(|(p, q)| *p = (p.0 + q.0, p.1 + q.1, p.2 + q.2, join(p.3, q.3)));
                b.1.into_iter().for_each(|(k, v)| *a.1.entry(k).or_default() += v);
                a
            });
        let mut near = vec![Vec::new(); n];
        for ((a, b), c) in pairs {
            near[a as usize].push((b, c));
            near[b as usize].push((a, c));
        }
        let of = w.counties().into_iter().map(|c| (c, w.titles[c as usize].children.iter().filter_map(|b| w.titles[*b as usize].province).filter(|p| (*p as usize) < n).map(|p| p as u16).collect())).collect();
        let ground = ground(p, &id, &sea)?;
        Ok(Atlas { centre: sum.iter().map(|s| (s.0 as f32 / s.2.max(1) as f32, s.1 as f32 / s.2.max(1) as f32)).collect(), frame: sum.iter().map(|s| s.3).collect(), near, odd, sea, of, ground, id })
    }
    /// The provinces of these counties, with the wastes and rivers they surround.
    fn provinces(&self, counties: &[u32]) -> Vec<bool> {
        let mut o = vec![false; self.near.len()];
        counties.iter().filter_map(|c| self.of.get(c)).flatten().for_each(|p| o[*p as usize] = true);
        for _ in 0..2 {
            for &(p, wet) in &self.odd {
                if wet || o[p as usize] {
                    continue;
                }
                let (mut all, mut ours) = (0, 0);
                for (q, n) in self.near[p as usize].iter().filter(|x| !self.sea[x.0 as usize]) {
                    all += n;
                    ours += if o[*q as usize] { *n } else { 0 };
                }
                o[p as usize] = all > 0 && ours as f32 > 0.6 * all as f32;
            }
        }
        o
    }
    fn middle(&self, w: &World, county: &str) -> Option<(f64, f64)> {
        let p = *self.of.get(w.title_ix.get(county)?)?.first()?;
        let c = self.centre[p as usize];
        Some((c.0 as f64, c.1 as f64))
    }
    fn bounds(&self, p: &[bool]) -> Option<[f64; 4]> {
        p.iter().zip(&self.frame).filter(|x| *x.0 && x.1[0] != u32::MAX).map(|x| x.1.map(|v| v as f64)).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
    }
}

// ---------- colours

fn hls(c: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = c.map(|x| x / 255.);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let (s, d) = (hi + lo, hi - lo);
    if d == 0. {
        return [0., s / 2., 0.];
    }
    let sat = if s <= 1. { d / s } else { d / (2. - s) };
    let (rc, gc, bc) = ((hi - r) / d, (hi - g) / d, (hi - b) / d);
    let h = if r == hi { bc - gc } else if g == hi { 2. + rc - bc } else { 4. + gc - rc };
    [(h / 6.).rem_euclid(1.), s / 2., sat]
}
fn rgb(h: f32, l: f32, s: f32) -> [f32; 3] {
    if s == 0. {
        return [l * 255.; 3];
    }
    let b = if l <= 0.5 { l * (1. + s) } else { l + s - l * s };
    let a = 2. * l - b;
    [h + 1. / 3., h, h - 1. / 3.].map(|h| {
        let h = h.rem_euclid(1.);
        255. * if h < 1. / 6. { a + (b - a) * h * 6. } else if h < 0.5 { b } else if h < 2. / 3. { a + (b - a) * (2. / 3. - h) * 6. } else { a }
    })
}
/// A title's colour as these maps use it: never near black or white, a little calmer.
fn tidy(c: [f32; 3]) -> [f32; 3] {
    let [h, l, s] = hls(c);
    rgb(h, l.clamp(0.34, 0.62), s.min(0.6))
}
/// For a small mark: without its glare.
fn quiet(c: [f32; 3]) -> [f32; 3] {
    let [h, l, s] = hls(c.map(|v| v.clamp(0., 255.)));
    rgb(h, l.clamp(0.34, 0.52), s.min(0.5))
}
/// Keeps two rulers of one map apart.
fn apart(c: [f32; 3], others: &[[f32; 3]]) -> [f32; 3] {
    let [h, l, s] = hls(c);
    let mut best = (-1., c);
    for (dh, dl) in [(0., 0.), (0., 0.14), (0., -0.1), (0.08, 0.), (-0.08, 0.), (0.08, 0.12), (-0.08, 0.12), (0.16, 0.), (-0.16, 0.), (0.25, 0.05), (-0.25, 0.05), (0.4, 0.)] {
        let x = rgb((h + dh).rem_euclid(1.), (l + dl).clamp(0.3, 0.66), if dh != 0. { s.max(0.35) } else { s });
        let m = others.iter().map(|o| (0..3).map(|k| (x[k] - o[k]).abs()).sum::<f32>()).fold(999., f32::min);
        if m > 130. {
            return x;
        }
        if m > best.0 {
            best = (m, x);
        }
    }
    best.1
}

// ---------- marks of rulers without land

fn mark(kind: &str, col: [f32; 3], chosen: bool) -> Rgba {
    if kind == "crown" {
        let b: &[u8] = if chosen { include_bytes!("../assets/crown.png") } else { include_bytes!("../assets/crown_map.png") };
        if let Ok((w, h, 4, v)) = decode_png(std::io::Cursor::new(b)) {
            return Grid { w, h, v: v.as_chunks().0.to_vec() };
        }
    }
    let z = 66. / 92.;
    let mut g: Rgba = Grid::new(66, 60);
    let c = quiet(col);
    let full = |c: [f32; 3]| [c[0], c[1], c[2], 255.];
    let (base, lt, dk) = (full(c), full(c.map(|v| (v * 1.22 + 14.).min(255.))), full(c.map(|v| v * 0.62)));
    let (ink, stone, dark) = ([58., 40., 28., 255.], [236., 224., 198., 255.], [66., 48., 36., 255.]);
    let mut d = |s: Shape, c: [f32; 4]| s.draw(&mut g, c, z);
    let edge = |p: &[(f32, f32)]| [p, &p[..1]].concat();
    if chosen {
        d(Shape::Oval(4., 57., 88., 82.), [248., 242., 224., 255.]);
        d(Shape::Oval(8., 61., 84., 78.), [214., 196., 160., 205.]);
    } else {
        d(Shape::Oval(4., 57., 88., 82.), [120., 96., 66., 150.]);
        d(Shape::Oval(5., 58., 87., 81.), [214., 196., 160., 205.]);
    }
    let boxed = |d: &mut dyn FnMut(Shape, [f32; 4]), a: f32, b: f32, x: f32, y: f32, c: [f32; 4], w: f32| {
        d(Shape::Rect(a, b, x, y), ink);
        d(Shape::Rect(a + w, b + w, x - w, y - w), c);
    };
    match kind {
        "temple" => {
            let roof = [(46., 12.), (16., 32.), (76., 32.)];
            d(Shape::Poly(&roof), base);
            d(Shape::Line(&edge(&roof), 2.), ink);
            boxed(&mut d, 19., 33., 73., 38., lt, 1.);
            d(Shape::Rect(22., 38., 70., 66.), dark);
            for x in [22., 34., 46., 58.] {
                boxed(&mut d, x + 3., 38., x + 10., 66., stone, 1.);
            }
            boxed(&mut d, 17., 66., 75., 70., lt, 1.);
            boxed(&mut d, 13., 70., 79., 75., [226., 210., 180., 255.], 1.);
        }
        "house" => {
            boxed(&mut d, 24., 36., 68., 73., stone, 2.);
            let roof = [(46., 14.), (16., 38.), (76., 38.)];
            d(Shape::Poly(&roof), base);
            d(Shape::Line(&edge(&roof), 2.), ink);
            d(Shape::Rect(39., 50., 53., 73.), dark);
            boxed(&mut d, 28., 46., 34., 53., dk, 1.);
            boxed(&mut d, 58., 46., 64., 53., dk, 1.);
        }
        "standard" => {
            d(Shape::Rect(44., 6., 48., 74.), ink);
            d(Shape::Rect(24., 17., 68., 20.), ink);
            boxed(&mut d, 27., 20., 65., 52., base, 2.);
            boxed(&mut d, 27., 46., 65., 52., lt, 1.);
            d(Shape::Oval(40., 3., 52., 13.), ink);
            d(Shape::Oval(41., 4., 51., 12.), [214., 176., 84., 255.]);
        }
        _ => {
            d(Shape::Poly(&[(46., 10.), (18., 70.), (46., 75.), (74., 70.)]), base);
            d(Shape::Poly(&[(46., 10.), (18., 70.), (36., 73.)]), lt);
            d(Shape::Poly(&[(46., 10.), (56., 74.), (74., 70.)]), dk);
            d(Shape::Poly(&[(46., 30.), (37., 74.), (55., 74.)]), ink);
            d(Shape::Line(&[(46., 10.), (18., 70.), (46., 75.), (74., 70.), (46., 10.)], 2.), ink);
            d(Shape::Line(&[(46., 11.), (46., 3.)], 2.), ink);
        }
    }
    g
}

// ---------- drawing

/// The provinces as a shape on the screen, its edge smoothed.
fn smooth(a: &Atlas, prov: &[bool], b: [f64; 4]) -> Mask {
    let (pad, k) = (24., W as f64 / (b[2] - b[0]));
    let Some(f) = a.bounds(prov) else { return Grid::new(W, H) };
    // only the part of the crop the realm lies in
    let (x0, y0) = ((b[0] - pad).max(f[0] - 8.).max(0.) as i64, (b[1] - pad).max(f[1] - 8.).max(0.) as i64);
    let (x1, y1) = ((b[2] + pad).min(f[2] + 9.).min(a.id.w as f64) as i64, (b[3] + pad).min(f[3] + 9.).min(a.id.h as f64) as i64);
    if x1 <= x0 || y1 <= y0 {
        return Grid::new(W, H);
    }
    let (w, h) = ((x1 - x0).max(1) as usize, (y1 - y0).max(1) as usize);
    let c: Mask = a.id.cut(x0, y0, w, h).map(|i| prov[i as usize]);
    let shut = shrink(&grow(&c.cut(-6, -6, w + 12, h + 12), 3), 3).cut(6, 6, w, h);
    let m = either(&c, &shut).map(|v| [v as u8 as f32]);
    let s = view(&m, b[0] - x0 as f64, b[1] - y0 as f64, 1. / k, W, H).map(|v| [v[0].clamp(0., 1.)]);
    let mut m = blur(&s, (0.75 * k as f32).max(1.1)).map(|v| v[0] > 0.5);
    let (id, size) = pieces(&m);
    m.v.iter_mut().zip(&id).for_each(|(v, i)| *v &= size[*i as usize] >= 14);
    // small holes are closed; one that touches the edge of the picture is not a hole
    let (id, size) = pieces(&m.map(|v| !v));
    let mut rim = vec![false; size.len()];
    (0..W).flat_map(|x| [x, (H - 1) * W + x]).chain((0..H).flat_map(|y| [y * W, y * W + W - 1])).for_each(|i| rim[id[i] as usize] = true);
    m.v.iter_mut().zip(&id).for_each(|(v, i)| *v |= *i > 0 && !rim[*i as usize] && size[*i as usize] < 160);
    m
}
/// A realm too small to be seen on a wide map is drawn a little larger than it is.
fn visible(mut m: Mask) -> Mask {
    for i in 0..6 {
        let n = m.v.iter().filter(|x| **x).count();
        if n == 0 || n >= 420 {
            break;
        }
        m = if i % 2 == 1 { grow_round(&m) } else { grow(&m, 1) };
    }
    m
}
fn grey(c: [f32; 3]) -> f32 {
    (c[0] + c[1] + c[2]) / 3.
}
fn tint(base: &mut Rgb, m: &Mask, col: [f32; 3]) {
    let (d, aa) = (distance(m), blur_mask(m, 0.7));
    base.v.par_iter_mut().enumerate().filter(|(i, _)| m.v[*i]).for_each(|(i, p)| {
        let (l, k) = (grey(*p) / 152., ramp(d.v[i] - 0.5, &[0., 1.5, 3., 5., 9., 16.], &[0.42, 0.46, 0.66, 0.84, 0.95, 1.]));
        let w = (aa.v[i][0] * 1.6).clamp(0., 1.);
        *p = std::array::from_fn(|n| p[n] * (1. - w) + (p[n] * 0.5 + col[n] * l * 0.52) * k * w);
    });
}
/// The realm above the rulers: grey, with a soft dark edge.
fn shade(base: &mut Rgb, m: &Mask) {
    let (d, g) = (distance(m), Dice::grain(7, W, H));
    base.v.par_iter_mut().enumerate().filter(|(i, _)| m.v[*i]).for_each(|(i, p)| {
        let d = d.v[i] - 0.5;
        let a = (ramp(d, &[0., 2., 3., 14., 45., 90.], &[0.95, 0.9, 0.6, 0.42, 0.25, 0.17]) + if d < 60. { g.v[i][0] * 0.05 } else { 0. }).clamp(0., 1.);
        let k = ramp(d, &[0., 2., 4., 20.], &[0.45, 0.5, 1., 1.25]);
        *p = std::array::from_fn(|n| p[n] * (1. - a) + [82., 86., 102.][n] * k * a);
    });
}
fn overlay(m: &Mask, col: [f32; 3]) -> Rgba {
    let (d, o) = (distance(m), distance(&m.map(|x| !x)));
    let v = (0..m.v.len())
        .into_par_iter()
        .map(|i| {
            let (d, o) = (d.v[i] - 0.5, o.v[i] - 0.5);
            let (a, w) = if m.v[i] {
                (ramp(d, &[0., 1., 2., 3.2, 5., 9., 16., 24.], &[243., 243., 225., 133., 111., 101., 90., 84.]), ramp(d, &[0., 1.6, 3.2, 5., 9., 16.], &[1., 1., 0.55, 0.36, 0.18, 0.]))
            } else {
                (ramp(o, &[0., 1., 2.], &[200., 60., 0.]), 1.)
            };
            let c = |n: usize| ([240., 240., 230.][n] * w + col[n] * (1. - w)) as u8;
            [c(0), c(1), c(2), a as u8]
        })
        .collect();
    Grid { w: m.w, h: m.h, v }
}
fn vignette(base: &mut Rgb) {
    base.v.par_chunks_mut(W).enumerate().for_each(|(y, row)| {
        for (x, p) in row.iter_mut().enumerate() {
            let r = (((x as f32 - 960.) / (1920. * 0.62)).powi(2) + ((y as f32 - 540.) / (1080. * 0.66)).powi(2)).sqrt();
            let k = ramp(r, &[0., 0.45, 0.8, 1.13], &[1., 0.97, 0.76, 0.46]);
            *p = [p[0] * k * 1.01, p[1] * k, p[2] * k * 0.965];
        }
    });
}
/// Less colour and a colder light; the realms are tinted afterwards and keep their colours.
fn cold(base: &mut Rgb) {
    base.v.par_iter_mut().for_each(|p| {
        let l = grey(*p);
        *p = std::array::from_fn(|n| (l + (p[n] - l) * 0.42) * [0.84, 0.88, 0.92][n] * 0.92);
    });
}
/// Burnt edges of the free part of the map: char, a line of embers, brown, then paper. The rulers' lands stay whole.
fn scorch(base: &mut Rgb, land: &Mask) {
    let rough: Vec<_> = [(4f32, 16f32), (16., 60.), (60., 190.)].into_iter().enumerate().map(|(i, (s, k))| (blur(&Dice::grain(11 + i as u64, W, H), s), s * k)).collect();
    let near = blur_mask(land, 22.);
    base.v.par_iter_mut().enumerate().for_each(|(i, p)| {
        let (x, y) = ((i % W) as f32, (i / W) as f32);
        let d = (x - 310.).min(W as f32 - x).min((y - 36.).min(H as f32 - 64. - y)) + rough.iter().map(|(g, k)| g.v[i][0] * k).sum::<f32>() + (near.v[i][0] * 3.).clamp(0., 1.) * 170.;
        let k = ramp(d, &[10., 34., 70., 130.], &[0.1, 0.42, 0.78, 1.]);
        let t = [ramp(d, &[10., 40., 80.], &[1., 1.25, 1.]), 1., ramp(d, &[10., 40., 80.], &[1., 0.72, 1.])];
        let (w, glow) = (((14. - d) / 8.).clamp(0., 1.), (-((d - 15.) / 3.).powi(2)).exp());
        *p = std::array::from_fn(|n| p[n] * k * t[n] * (1. - w) + [17., 14., 13.][n] * w + glow * [70., 28., 8.][n]);
    });
}

/// The piece of the map: every realm inside the free part of the screen, with room for the portraits.
fn crop(l: &Look, n: usize, b: [f64; 4], mw: f64, mh: f64) -> [f64; 4] {
    let (sw, sh) = (W as f64, H as f64);
    let (fx, fy) = (sw - l.left - 40. - l.right, sh - l.top - 70. - l.bottom);
    let room = if n > 4 { 0.9 } else { 0.76 };
    let k = (fx * room / (b[2] - b[0]).max(1.)).min(fy * room / (b[3] - b[1]).max(1.));
    let mut w = (sw / k).max(1500.).min(mw);
    let mut h = w * sh / sw;
    // the foot of a very high piece lies under the bar
    if h > mh * 1.12 {
        h = mh * 1.12;
        w = h * sw / sh;
    }
    let k = sw / w;
    let x = ((b[0] + b[2]) / 2. - (l.left + fx / 2.) / k).max(-300. / k).min(mw - w);
    let y = ((b[1] + b[3]) / 2. - (l.top + fy / 2.) / k).max(0.).min(mh - h + (l.bottom + 60.) / k);
    [x, y, x + w, y + h]
}

/// Position in a row that is mirrored at its ends without doubling them.
fn mirror(i: i64, n: usize) -> usize {
    let m = (2 * n as i64 - 2).max(1);
    let i = i.rem_euclid(m);
    (if i < n as i64 { i } else { m - i }) as usize
}

/// The ground under the crop. West and south of the map the sea goes on, without ships or land.
fn ground_under(a: &Atlas, b: [f64; 4]) -> Rgb {
    let (gw, gh) = (a.ground.w, a.ground.h);
    let west = (-b[0]).max(0.) as usize;
    let south = (b[3] - gh as f64).max(0.) as usize;
    let (pad, low) = (if west > 0 { west + 8 } else { 0 }, if south > 0 { south + 8 } else { 0 });
    let (x0, y0) = (if pad > 0 { 0 } else { (b[0] - 8.).max(0.) as usize }, (b[1] - 8.).max(0.) as usize);
    let (x1, y1) = (((b[2] + 8.) as usize).min(gw), ((b[3] + 8.) as usize).min(gh));
    let (iw, ih) = (x1 - x0, y1 - y0);
    let mut q: Rgb = Grid::new(iw + pad, ih + low);
    let qw = q.w;
    q.v.par_chunks_mut(qw).enumerate().for_each(|(y, row)| {
        let s = (y0 + mirror(y as i64, ih)) * gw + x0;
        for (o, c) in row[pad..].iter_mut().zip(&a.ground.v[s..s + iw]) {
            *o = c.map(|x| x as f32);
        }
    });
    const E: usize = 110;
    if pad > 0 && iw > E {
        let mut e: Rgb = Grid::new(pad + E, q.h);
        e.v.par_chunks_mut(pad + E).enumerate().for_each(|(y, row)| (0..pad + E).for_each(|x| row[x] = q.v[y * qw + pad + mirror(x as i64 - pad as i64, E)]));
        let mid: [f32; 3] = std::array::from_fn(|n| {
            let mut v: Vec<u8> = (0..q.h).flat_map(|y| (0..E).map(move |x| y * qw + pad + x)).map(|i| q.v[i][n] as u8).collect();
            let m = v.len() / 2;
            *v.select_nth_unstable(m).1 as f32
        });
        let (soft, g) = (blur(&e, 45.), Dice::grain(5, pad + E, q.h));
        let (fine, wide) = (blur(&g, 1.), blur(&g, 9.));
        q.v.par_chunks_mut(qw).enumerate().for_each(|(y, row)| {
            for x in 0..pad + E {
                let i = y * (pad + E) + x;
                let k = ((x as f32 - pad as f32) / E as f32).clamp(0., 1.);
                row[x] = std::array::from_fn(|n| ((soft.v[i][n] * 0.55 + mid[n] * 0.45 + fine.v[i][0] * 9. + wide.v[i][0] * 55.) * (1. - k) + e.v[i][n] * k).clamp(0., 255.));
            }
        });
    }
    if low > 0 && ih > 300 {
        let s = ih - 300;
        let part = Grid { w: qw, h: q.h - s, v: q.v[s * qw..].to_vec() };
        let soft = blur(&part, 30.);
        q.v[s * qw..].par_chunks_mut(qw).enumerate().for_each(|(y, row)| {
            let k = ((y as f32 - 240.) / 60.).clamp(0., 1.);
            row.iter_mut().zip(&soft.v[y * qw..]).for_each(|(p, c)| *p = std::array::from_fn(|n| p[n] * (1. - k) + c[n] * k));
        });
    }
    let sc = W as f64 / (b[2] - b[0]);
    if 1. / sc > 1.3 {
        q = blur(&q, (0.38 / sc) as f32);
    }
    let x = b[0] - (x0 as f64 - pad as f64);
    let mut o = view(&q, x, b[1] - y0 as f64, 1. / sc, W, H);
    if sc > 1. {
        // the piece is enlarged: bring back the ink and the grain of the paper
        let (s, g) = (blur(&o, (1.6 * sc) as f32), Dice::grain(3, W, H));
        let (fine, wide) = (blur(&g, 0.8), blur(&g, 2.5));
        o.v.par_iter_mut().enumerate().for_each(|(i, p)| *p = std::array::from_fn(|n| (p[n] + (p[n] - s.v[i][n]) * 0.25 + fine.v[i][0] * 5. + wide.v[i][0] * 9.).clamp(0., 255.)));
    }
    o
}

/// Each portrait at its ruler's seat, or as near as the others allow, and the rulers in the order of the map: who sits further
/// west or north stands further west or north. A wide realm may lie under a portrait; a small one, a mark and another's seat not.
fn place(l: &Look, seat: &[(f64, f64)], land: &Grid<f64>, wide: &[f64], fixed: &[Option<[i32; 2]>]) -> Vec<[i32; 2]> {
    let n = seat.len();
    let (ph, cx, cy) = ((275. * l.scale) as i64, 130. * l.scale, 120. * l.scale);
    let mut sum = vec![0f64; (W + 1) * (H + 1)];
    for y in 0..H {
        let mut r = 0.;
        for x in 0..W {
            r += land.v[y * W + x];
            sum[(y + 1) * (W + 1) + x + 1] = sum[y * (W + 1) + x + 1] + r;
        }
    }
    let at = |x: i64, y: i64| sum[y.clamp(0, H as i64) as usize * (W + 1) + x.clamp(0, W as i64) as usize];
    let spots: Vec<Vec<(f64, f64, f64)>> = (0..n)
        .map(|i| {
            if let Some(p) = fixed[i] {
                return vec![(0., p[0] as f64, p[1] as f64)];
            }
            let ((ax, ay), w) = (seat[i], wide[i]);
            let mut v = Vec::new();
            let mut x = l.left;
            while x < W as f64 - w - l.right - 15. {
                let mut y = l.top;
                while y < (H as i64 - ph) as f64 - l.lowest {
                    let (xi, yi, wi) = (x as i64, y as i64, w as i64);
                    let a = (at(xi + wi - 20, yi + ph) - at(xi + wi - 20, yi) - at(xi + 20, yi + ph) + at(xi + 20, yi)) / (w * ph as f64);
                    let r = (x + cx - ax).hypot((y + cy - ay) * 1.1);
                    let on = seat.iter().enumerate().filter(|(j, s)| *j != i && x - 10. < s.0 && s.0 < x + w - 20. && y < s.1 && s.1 < y + ph as f64).count();
                    v.push((r + (r / 160.).powf(2.2) * 22. + 800. * a + 260. * on as f64, x, y));
                    y += 20.;
                }
                x += 20.;
            }
            v.sort_by(|a, b| a.0.total_cmp(&b.0));
            v.truncate(1400);
            if v.is_empty() { vec![(0., l.left, l.top)] } else { v }
        })
        .collect();
    let pair = |i: usize, p: (f64, f64, f64), j: usize, q: (f64, f64, f64)| {
        let ox = (p.1 + wide[i]).min(q.1 + wide[j]) - p.1.max(q.1);
        let oy = ph as f64 - (p.2 - q.2).abs();
        let mut c = if ox > 0. && oy > 0. { 900. + ox * oy / 30. } else { 0. };
        for (e, d) in [(p.1 - q.1, seat[i].0 - seat[j].0), (p.2 - q.2, seat[i].1 - seat[j].1)] {
            if d.abs() > 45. && d * e < 0. {
                c += (d.abs() / 60.).min(3.) * (60. + 0.9 * e.abs());
            }
        }
        c
    };
    let best = (0..64u64)
        .into_par_iter()
        .map(|run| {
            let mut r = Dice(run * 7919 + 4);
            let mut s: Vec<usize> = spots.iter().map(|v| r.below(v.len().min(260))).collect();
            for _ in 0..12 {
                let last = s.clone();
                let mut order: Vec<usize> = (0..n).collect();
                (1..n).rev().for_each(|i| order.swap(i, r.below(i + 1)));
                for i in order {
                    let cost = |p: (f64, f64, f64)| p.0 + (0..n).filter(|j| *j != i).map(|j| pair(i, p, j, spots[j][s[j]])).sum::<f64>();
                    s[i] = (0..spots[i].len()).map(|k| (cost(spots[i][k]), k)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap().1;
                }
                if s == last {
                    break;
                }
            }
            let c = (0..n).map(|i| spots[i][s[i]].0 + (0..i).map(|j| pair(i, spots[i][s[i]], j, spots[j][s[j]])).sum::<f64>()).sum::<f64>();
            (c, run, s)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        .map(|x| x.2)
        .unwrap_or_default();
    best.iter().zip(&spots).map(|(k, v)| [v[*k].1 as i32, v[*k].2 as i32]).collect()
}

#[derive(Clone, Debug, Serialize)]
pub struct Spot {
    pub name: String,
    pub person: String,
    pub counties: usize,
    pub colour: [u8; 3],
    /// The seat on the screen, where the portrait stands, and the width of its ribbon.
    pub seat: [f32; 2],
    pub at: [i32; 2],
    pub wide: f32,
    pub by_hand: bool,
}

pub struct Drawn {
    pub key: String,
    pub base: Rgba,
    pub over: Vec<Rgba>,
    pub spots: Vec<Spot>,
    pub scale: f64,
    pub crop: [f64; 4],
    /// What could not be drawn as meant.
    pub notes: Vec<String>,
}

pub(crate) fn font() -> &'static fontdue::Font {
    static F: std::sync::LazyLock<fontdue::Font> = std::sync::LazyLock::new(|| fontdue::Font::from_bytes(include_bytes!("../assets/IMFellEnglish_SC.ttf") as &[u8], Default::default()).expect("the font is part of the program"));
    &F
}

/// Words along the length of a realm.
fn inscribe(g: &mut Rgba, m: &Mask, text: &str) {
    let p: Vec<(f64, f64)> = m.v.iter().enumerate().filter(|x| *x.1).map(|(i, _)| ((i % W) as f64, (i / W) as f64)).collect();
    if p.is_empty() {
        return;
    }
    let n = p.len() as f64;
    let c = (p.iter().map(|q| q.0).sum::<f64>() / n, p.iter().map(|q| q.1).sum::<f64>() / n);
    let (mut a, mut b, mut d) = (0., 0., 0.);
    for q in &p {
        let (x, y) = (q.0 - c.0, q.1 - c.1);
        (a, b, d) = (a + x * x, b + x * y, d + y * y);
    }
    let turn = 0.5 * (2. * b).atan2(a - d);
    let v = (turn.cos(), turn.sin());
    let mut t: Vec<f64> = p.iter().map(|q| (q.0 - c.0) * v.0 + (q.1 - c.1) * v.1).collect();
    t.sort_by(f64::total_cmp);
    let len = t[(t.len() - 1) * 95 / 100] - t[(t.len() - 1) * 5 / 100];
    let count = text.chars().count() as f64;
    let px = (len / count * 1.45).min(46.).floor() as f32;
    let at = |i: usize, _: f32| {
        let s = ((i as f64 + 0.5) / count - 0.5) * len;
        ((c.0 + v.0 * s) as f32, (c.1 + v.1 * s) as f32)
    };
    letters(g, font(), text, px, at, turn as f32, [88., 22., 26., 225.]);
}

/// State and realms of a date, shared by the bookmarks that start on it.
pub struct Day {
    pub s: State,
    pub realms: Vec<Vec<u32>>,
}
impl Day {
    pub fn at(w: &World, d: Date) -> Day {
        let s = State::at(w, d);
        Day { realms: s.realms(w), s }
    }
}

struct Part {
    prov: Option<Vec<bool>>,
    shape: Option<Mask>,
    at: Option<(f64, f64)>,
    counties: Vec<u32>,
    colour: [f32; 3],
    main: Option<u32>,
    top: Option<u32>,
    id: Option<u32>,
}

pub fn draw(w: &World, a: &Atlas, day: &Day, card: &Card, hand: &Hand) -> Result<Drawn, String> {
    let l = &w.project().bookmark_maps;
    let s = &day.s;
    let (mw, mh) = (a.id.w as f64, a.id.h as f64);
    let who: Vec<&Ruler> = card.rulers.iter().filter(|r| !r.beside).collect();
    if who.is_empty() {
        return Err(format!("{}: the bookmark has no rulers", card.key));
    }
    let mut notes = Vec::new();
    let colour = |t: Option<u32>| t.and_then(|t| w.titles[t as usize].color).map(|c| c.map(|x| x as f32));
    let seat_of = |t: Option<u32>| t.and_then(|t| w.titles[t as usize].capital.as_deref());
    let mut parts: Vec<Part> = who
        .iter()
        .map(|r| {
            let id = s.who_ix.get(&r.person).copied();
            let title = w.title_ix.get(&r.title).copied();
            let counties = id.map(|i| day.realms[i as usize].clone()).unwrap_or_default();
            let main = id.and_then(|i| s.primary(i)).or(title);
            let (prov, mut at) = (if counties.is_empty() { None } else { Some(a.provinces(&counties)) }, None);
            if prov.is_none() {
                at = seat_of(title).or(seat_of(main)).and_then(|c| a.middle(w, c));
                if at.is_none() {
                    notes.push(format!("{}: no land, and no capital to show a mark at", r.name));
                }
            }
            let c = colour(main).or(colour(title)).unwrap_or([120., 80., 80.]);
            Part { prov, shape: None, at, counties, colour: tidy(c), main, top: id.map(|i| s.top(i)), id }
        })
        .collect();
    // two rulers of one map must not share a colour; the widest realm keeps its own
    let mut size: Vec<usize> = (0..parts.len()).collect();
    size.sort_by_key(|i| std::cmp::Reverse(parts[*i].counties.len()));
    let mut used = Vec::new();
    for &i in &size {
        parts[i].colour = apart(parts[i].colour, &used);
        used.push(parts[i].colour);
    }
    let all = parts.iter().filter_map(|p| p.prov.as_ref().and_then(|v| a.bounds(v)).or(p.at.map(|(x, y)| [x, y, x, y]))).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
    let all = all.ok_or_else(|| format!("{}: none of its rulers has a place on the map", card.key))?;
    let b = hand.crop.filter(|c| c[2] - c[0] >= 200. && c[2] - c[0] <= mw * 1.5).map(|c| [c[0], c[1], c[2], c[1] + (c[2] - c[0]) * H as f64 / W as f64]).unwrap_or_else(|| crop(l, parts.len(), all, mw, mh));
    let sc = W as f64 / (b[2] - b[0]);
    let mut base = ground_under(a, b);
    let late = l.late.is_some_and(|y| card.date.0 >= y);
    if late {
        cold(&mut base);
    }
    let ids: Set<u32> = parts.iter().filter_map(|p| p.id).collect();
    let mut tops: Vec<u32> = parts.iter().filter_map(|p| p.top).filter(|t| !ids.contains(t)).collect();
    tops.sort();
    tops.dedup();
    let name = l.names.get(&card.key);
    let holds = |i: u32| name.and_then(|n| w.title_ix.get(&n[1])).is_some_and(|t| s.held[i as usize].contains(t));
    let mut named = None;
    for t in tops {
        let m = smooth(a, &a.provinces(&day.realms[t as usize]), b);
        shade(&mut base, &m);
        if holds(t) {
            named = Some(m);
        }
    }
    parts.par_iter_mut().for_each(|p| p.shape = p.prov.as_ref().map(|v| visible(smooth(a, v, b))));
    if named.is_none() {
        named = parts.iter().find(|p| p.id.is_some_and(holds)).and_then(|p| p.shape.clone());
    }
    for &i in &size {
        if let Some(m) = &parts[i].shape {
            tint(&mut base, m, parts[i].colour);
        }
    }
    vignette(&mut base);
    if late {
        let land = parts.iter().filter_map(|p| p.shape.as_ref()).fold(Grid::new(W, H), |a, b| either(&a, b));
        scorch(&mut base, &land);
    }
    let mut pic: Rgba = base.map(|c| {
        let [r, g, b] = c.map(|x| x.clamp(0., 255.) as u8);
        [r, g, b, 255]
    });
    if let (Some(m), Some(n)) = (&named, name) {
        inscribe(&mut pic, m, &n[0]);
    }

    let mut land: Grid<f64> = Grid::new(W, H);
    let (mut seats, mut over) = (Vec::<(f64, f64)>::new(), Vec::new());
    let screen = |p: (f64, f64)| ((p.0 - b[0]) * sc, (p.1 - b[1]) * sc);
    for (i, p) in parts.iter().enumerate() {
        let n = p.shape.as_ref().map_or(0, |m| m.v.iter().filter(|x| **x).count());
        let first = p.counties.iter().map(|c| w.titles[*c as usize].key.as_str()).min();
        if n < 60 {
            let at = p.at.or_else(|| seat_of(p.main).or(first).and_then(|c| a.middle(w, c)).or(first.and_then(|c| a.middle(w, c))));
            let (mut x, y) = screen(at.unwrap_or(((b[0] + b[2]) / 2., (b[1] + b[3]) / 2.)));
            // two camps in one city stand side by side
            while seats.iter().any(|s| (x - s.0).abs() < 46. && (y - s.1).abs() < 40.) {
                x += 46.;
            }
            let t = &who[i].title;
            let kind = l.marks.iter().filter(|(k, _)| *k == t || **k == who[i].government || (k.ends_with('_') && t.starts_with(*k))).max_by_key(|(k, _)| (*k == t, k.ends_with('_'))).map_or("tent", |x| x.1);
            let (m, c) = (mark(kind, p.colour, false), mark(kind, p.colour, true));
            let (px, py) = (((x - c.w as f64 / 2.) as i64).max(0), ((y - c.h as f64 * 0.7) as i64).max(0));
            paint::lay(&mut pic, &m, px, py);
            let mut o: Rgba = Grid::new(W, H);
            paint::lay(&mut o, &c, px, py);
            over.push(o);
            for yy in py as usize..(py as usize + c.h).min(H) {
                for xx in px as usize..(px as usize + c.w).min(W) {
                    land.v[yy * W + xx] += 50000. / (c.w * c.h) as f64;
                }
            }
            seats.push((x, y));
            continue;
        }
        let m = p.shape.as_ref().unwrap();
        over.push(overlay(m, p.colour));
        // a vassal shown beside his liege has the liege's seat outside his land
        let mut own = m.clone();
        let mine: Set<u32> = p.counties.iter().copied().collect();
        for q in parts.iter().filter(|q| q.counties.len() < p.counties.len() && !q.counties.is_empty() && q.counties.iter().all(|c| mine.contains(c))) {
            if let Some(o) = &q.shape {
                own = without(&own, o);
            }
        }
        if own.v.iter().filter(|x| **x).count() <= 50 {
            own = m.clone();
        }
        let weight = (if n > 30000 { 30000. * 30000. / n as f64 } else { 50000. }).min(50000.) / n as f64;
        land.v.iter_mut().zip(&m.v).filter(|x| *x.1).for_each(|(v, _)| *v += weight.max(0.1));
        let pts = || own.v.iter().enumerate().filter(|x| *x.1).map(|(i, _)| ((i % W) as f64, (i / W) as f64));
        // the seat, not the middle of the land
        let home = seat_of(p.main).filter(|c| w.title_ix.get(*c).is_some_and(|c| mine.contains(c))).and_then(|c| a.middle(w, c)).map(screen);
        let aim = home.unwrap_or_else(|| {
            let (x, y, n) = pts().fold((0., 0., 0.), |t, q| (t.0 + q.0, t.1 + q.1, t.2 + 1.));
            (x / n, y / n)
        });
        seats.push(pts().min_by(|p, q| (p.0 - aim.0).hypot(p.1 - aim.1).total_cmp(&(q.0 - aim.0).hypot(q.1 - aim.1))).unwrap_or(aim));
    }
    let wide: Vec<f64> = who.iter().map(|r| ribbon(w, l, &r.name)).collect();
    let fixed: Vec<_> = who.iter().map(|r| hand.at.get(&r.name).copied()).collect();
    let pos = place(l, &seats, &land, &wide, &fixed);
    let spots = (0..who.len())
        .map(|i| Spot {
            name: who[i].name.clone(),
            person: who[i].person.clone(),
            counties: parts[i].counties.len(),
            colour: parts[i].colour.map(|x| x as u8),
            seat: [seats[i].0 as f32, seats[i].1 as f32],
            at: pos[i],
            wide: wide[i] as f32,
            by_hand: fixed[i].is_some(),
        })
        .collect();
    Ok(Drawn { key: card.key.clone(), base: pic, over, spots, scale: sc, crop: b, notes })
}

/// Width of the ribbon under a portrait, from the length of the name as measured on the screen.
fn ribbon(w: &World, l: &Look, name: &str) -> f64 {
    let n = w.loc.get(name).map_or(14, |t| t.chars().count()) as f64;
    ((150. + 9.8 * n).clamp(270., 400.).floor() * l.scale).floor()
}

/// The map with frames where the portraits stand, to be looked at.
pub fn preview(w: &World, d: &Drawn) -> Rgba {
    let l = &w.project().bookmark_maps;
    let mut g = d.base.clone();
    let (sw, sh) = (W as f32, H as f32);
    let (left, right) = (l.left as f32, l.right as f32);
    for (a, b, c, e) in [(0., 0., left - 20., sh), (left - 20., 0., sw, l.top as f32 - 75.), (sw - right, l.top as f32 - 60., sw, sh - 70.)] {
        Shape::Rect(a, b, c, e).draw(&mut g, [40., 36., 32., 150.], 1.);
    }
    for s in &d.spots {
        let q = l.scale as f32;
        let (x, y, c) = (s.at[0] as f32, s.at[1] as f32, [s.colour[0] as f32, s.colour[1] as f32, s.colour[2] as f32, 255.]);
        Shape::Line(&[(x + 130. * q, y + 110. * q), (s.seat[0], s.seat[1])], 3.).draw(&mut g, c, 1.);
        Shape::Oval(x + 45. * q, y + 15. * q, x + 225. * q, y + 195. * q).draw(&mut g, c, 1.);
        Shape::Oval(x + 50. * q, y + 20. * q, x + 220. * q, y + 190. * q).draw(&mut g, [52., 45., 40., 255.], 1.);
        Shape::Rect(x, y + 190. * q, x + s.wide - 10., y + 262. * q).draw(&mut g, [30., 26., 22., 215.], 1.);
        let n = w.name(&s.name);
        let mid = (x + (s.wide - 10.) / 2., y + 226. * q);
        letters(&mut g, font(), &n, 21., |_, run| (mid.0 + run, mid.1), 0., [255.; 4]);
    }
    g
}

// ---------- into the mod

#[derive(Serialize, Clone, Debug, Default)]
pub struct Diff {
    /// Ruler -> share of the realm that is drawn differently from the picture in the mod; None where there is no picture.
    pub shapes: Vec<(String, Option<f32>)>,
    /// Whether the map itself looks different, 0 to 255 on average; None where there is none.
    pub ground: Option<f32>,
    /// Ruler, place in the mod, place now.
    pub moved: Vec<(String, Option<[i32; 2]>, [i32; 2])>,
    /// Pictures of rulers the bookmark no longer has.
    pub left_over: Vec<String>,
}
impl Diff {
    /// The borders, or the rulers shown, are no longer those of the picture in the mod.
    pub fn old(&self) -> bool {
        self.ground.is_none() || self.shapes.iter().any(|x| x.1.is_none_or(|d| d > 0.01))
    }
}

/// Portraits that stand elsewhere than in the mod: ruler, there, here.
pub fn places(p: &Project, card: &Card, d: &Drawn) -> Vec<(String, Option<[i32; 2]>, [i32; 2])> {
    let sh = p.bookmark_maps.shift;
    d.spots
        .iter()
        .filter_map(|s| {
            let old = card.rulers.iter().find(|r| r.name == s.name).and_then(|r| r.position).map(|q| [q[0] - sh[0], q[1] - sh[1]]);
            (old != Some(s.at)).then(|| (s.name.clone(), old, s.at))
        })
        .collect()
}

/// What writing this map would change.
pub fn compare(p: &Project, card: &Card, d: &Drawn) -> Diff {
    let root = p.mod_path.join(FOLDER);
    let pic = |n: &str| read_dds(&root.join(format!("{n}.dds"))).ok().filter(|g| (g.w, g.h) == (W, H));
    let shapes = d
        .spots
        .par_iter()
        .zip(&d.over)
        .map(|(s, o)| {
            let old = pic(&format!("{}_{}", card.key, s.name)).map(|g| {
                // a line that only moved by a few points is the same border
                let (a, b) = (g.map(|c| c[3] > 70), o.map(|c| c[3] > 70));
                let (to_a, to_b) = (distance(&a.map(|x| !x)), distance(&b.map(|x| !x)));
                let (mut all, mut off) = (0u32, 0u32);
                for i in 0..a.v.len() {
                    all += (a.v[i] || b.v[i]) as u32;
                    off += (a.v[i] && to_b.v[i] > 8. || b.v[i] && to_a.v[i] > 8.) as u32;
                }
                off as f32 / all.max(1) as f32
            });
            (s.name.clone(), old)
        })
        .collect();
    let ground = pic(&card.key).map(|g| (g.v.par_iter().zip(&d.base.v).map(|(a, b)| (0..3).map(|i| a[i].abs_diff(b[i]) as u64).sum::<u64>()).sum::<u64>() as f64 / (3 * W * H) as f64) as f32);
    let moved = places(p, card, d);
    let keep: Set<String> = card.rulers.iter().map(|r| format!("{}_{}.dds", card.key, r.name)).collect();
    let left_over = std::fs::read_dir(&root).into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).filter(|f| f.starts_with(&format!("{}_bookmark_", card.key)) && !keep.contains(f)).collect();
    Diff { shapes, ground, moved, left_over }
}

/// Puts the places into the text of a bookmark file.
fn set_places(t: &str, key: &str, at: &[(String, [i32; 2])]) -> Result<String, String> {
    let (open, _) = open_closed(t);
    let (nodes, _) = parse::parse(&open);
    let b = nodes.iter().find(|n| n.key == Some(key)).and_then(|n| n.block()).ok_or_else(|| format!("{key} is not in its file any more"))?;
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for (n, p) in at {
        let c = b.iter().filter(|x| x.key == Some("character")).filter_map(|x| x.block()).find(|c| get(c, "name") == Some(n)).ok_or_else(|| format!("{n} is not in {key} any more"))?;
        let new = format!("{{ {} {} }}", p[0], p[1]);
        match c.iter().find(|x| x.key == Some("position")) {
            Some(x) => edits.push((x.val_at.0, x.val_at.1, new)),
            None => {
                let e = c.iter().find(|x| x.key == Some("name")).unwrap().at.1;
                edits.push((e, e, format!(" position = {new}")));
            }
        }
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut o = t.to_string();
    edits.into_iter().for_each(|(a, b, s)| o.replace_range(a..b, &s));
    Ok(o)
}

/// Writes maps, overlays and places into the mod, with a backup that 'undo' takes back.
pub fn write(w: &World, v: &[(&Card, &Drawn)]) -> Result<write::Record, String> {
    let p = w.project();
    let sh = p.bookmark_maps.shift;
    let mut texts: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut files: Vec<Bytes> = Vec::new();
    for (c, d) in v {
        if c.file.is_empty() {
            return Err(format!("{} is only a draft. Write the bookmark into the mod first.", c.key));
        }
        if !texts.contains_key(&c.file) {
            let t = String::from_utf8(std::fs::read(p.mod_path.join(&c.file)).map_err(|e| format!("{}: {e}", c.file))?).map_err(|_| format!("{} is not UTF-8", c.file))?;
            texts.insert(c.file.clone(), (t.clone(), t));
        }
        let t = texts.get_mut(&c.file).unwrap();
        let at: Vec<_> = d.spots.iter().map(|s| (s.name.clone(), [s.at[0] + sh[0], s.at[1] + sh[1]])).collect();
        t.1 = set_places(&t.1, &c.key, &at)?;
        let pics = std::iter::once((c.key.clone(), &d.base)).chain(d.spots.iter().zip(&d.over).map(|(s, o)| (format!("{}_{}", c.key, s.name), o)));
        for (n, g) in pics {
            files.push(Bytes::new(p, format!("{FOLDER}/{n}.dds"), encode_dds(g))?);
        }
    }
    for (f, (old, new)) in texts {
        let (a, b) = (open_closed(&old).0, open_closed(&new).0);
        let (a, b) = (parse::parse(&a), parse::parse(&b));
        if a.0.len() != b.0.len() || b.1.len() > a.1.len() {
            return Err(format!("{f}: the result would not be sound script. Nothing was written; please report this."));
        }
        files.push(Bytes { path: f, before: Some(old.into_bytes()), after: new.into_bytes() });
    }
    files.retain(|f| f.before.as_deref() != Some(&f.after));
    write::put(p, files, &format!("bookmark maps: {}", v.iter().map(|x| x.0.key.as_str()).collect::<Vec<_>>().join(", ")))
}

/// Draws several bookmarks, each start worked out once.
pub fn draw_all(w: &World, a: &Atlas, cards: &[&Card], hands: &Hands) -> Vec<Result<Drawn, String>> {
    let mut dates: Vec<Date> = cards.iter().map(|c| c.date).collect();
    dates.sort();
    dates.dedup();
    let days: Map<Date, Day> = dates.into_par_iter().map(|d| (d, Day::at(w, d))).collect();
    let none = Hand::default();
    cards.par_iter().map(|c| draw(w, a, &days[&c.date], c, hands.get(&c.key).unwrap_or(&none))).collect()
}

/// The pictures into a folder, to be looked at, and what each map would change in the mod.
pub fn save_all(w: &World, cards: &[&Card], drawn: &[Result<Drawn, String>], dir: &Path) -> Result<Vec<Diff>, String> {
    cards
        .par_iter()
        .zip(drawn)
        .map(|(c, d)| {
            let Ok(d) = d else { return Ok(Diff::default()) };
            write_png(&dir.join(format!("{}.png", c.key)), &d.base)?;
            write_png(&dir.join(format!("{}_preview.png", c.key)), &preview(w, d))?;
            d.spots.par_iter().zip(&d.over).try_for_each(|(s, o)| write_png(&dir.join(format!("{}_{}.png", c.key, s.name)), o))?;
            Ok(compare(w.project(), c, d))
        })
        .collect()
}

/// "bm_1066_AD_005" -> "1066 AD 005", for a bookmark without a name.
pub fn title_of(w: &World, key: &str) -> String {
    w.text(&format!("{key}_name")).or_else(|| w.text(key)).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| key.trim_start_matches("bm_").split('_').map(cap).collect::<Vec<_>>().join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    const T: &str = "\u{feff}# head {\r\nbm_a = {\r\n\tstart_date = 1.1.1\r\n\tcharacter = {\r\n\t\tname = \"x\"\r\n\t\tposition = { 1 2 } # here\r\n\t\tcharacter = { name = \"y\" }\r\n\t}\r\n}\r\n#bm_b = {\r\n#\tstart_date = 2.1.1 # don't { \r\n\r\n#\tcharacter = {\r\n#\t\tname = \"x\"\r\n#\t}\r\n#}\r\n# end }\r\n";
    #[test]
    fn closed_ones() {
        let (o, off) = open_closed(T);
        assert_eq!(o.len(), T.len());
        assert!(off.contains("bm_b") && off.len() == 1);
        assert!(o.ends_with("# end }\r\n"));
        let (n, e) = parse::parse(&o);
        assert!(e.is_empty() && n.len() == 2, "{e:?}");
    }
    #[test]
    fn places() {
        let at = |x, y| [("x".to_string(), [x, y])];
        assert_eq!(set_places(T, "bm_a", &at(-30, 40)).unwrap(), T.replace("{ 1 2 }", "{ -30 40 }"));
        let t = set_places(T, "bm_b", &at(3, 4)).unwrap();
        assert_eq!(t, T.replace("#\t\tname = \"x\"", "#\t\tname = \"x\" position = { 3 4 }"));
        assert!(set_places(T, "bm_a", &[("z".into(), [0, 0])]).is_err());
    }
    #[test]
    fn colours() {
        for c in [[200., 30., 90.], [10., 200., 60.], [120., 120., 120.], [0., 0., 255.]] {
            let [h, l, s] = hls(c);
            assert!(rgb(h, l, s).iter().zip(c).all(|(a, b)| (a - b).abs() < 0.1));
        }
        assert_eq!((mirror(-1, 5), mirror(5, 5), mirror(4, 5), mirror(-9, 5)), (1, 3, 4, 1));
    }
}
