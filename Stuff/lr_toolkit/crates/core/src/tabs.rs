//! The two small pictures of a bookmark: its tab above the map, and the one on the Start button. Both are cut from a painting.
//! What was cut from where is kept, so that a picture can be made again and moved later.
use crate::{
    Project, World,
    cards::{self, Card},
    paint::*,
    write::{self, Bytes},
};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::{Path, PathBuf}};

/// One of the two pictures: where its file lies, how large it is, and how large the screen shows it.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Form {
    pub folder: String,
    pub size: [usize; 2],
    pub shown: [usize; 2],
}
impl Form {
    /// Width by height as it is seen. The file may have another: the game then squeezes it.
    pub fn aspect(&self) -> f64 {
        self.shown[0] as f64 / self.shown[1] as f64
    }
    pub fn file(&self, key: &str) -> String {
        format!("{}/{key}.dds", self.folder)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Look {
    pub tab: Form,
    pub button: Form,
    /// Grey picture with the outline of the button, in the workspace.
    pub mask: String,
    /// Where paintings lie, in the workspace or, after @mod/, in the mod. A * stands for anything between two strokes.
    pub paintings: Vec<String>,
    /// Folder in the workspace for paintings added here; their credits stand in its CREDITS.md.
    pub keep: String,
    /// A screen that shows some tabs a second time, in another shape.
    pub screen: String,
}
impl Default for Look {
    fn default() -> Self {
        Look {
            tab: Form { folder: "gfx/interface/icons/bookmark_buttons".into(), size: [580, 160], shown: [205, 75] },
            button: Form { folder: "gfx/interface/bookmarks/start_buttons".into(), size: [548, 140], shown: [330, 91] },
            mask: String::new(),
            paintings: vec!["art_sources/bookmarks/*.*".into()],
            keep: "art_sources/bookmarks".into(),
            screen: "gui/frontend_bookmarks.gui".into(),
        }
    }
}

/// How the pictures of one bookmark are made.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Recipe {
    /// As in the list of paintings: a path in the workspace, or @mod/ and a path in the mod.
    pub painting: String,
    /// Left, top, right and bottom as parts of the painting's width and height.
    pub tab: [f64; 4],
    pub button: [f64; 4],
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub light: f32,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub colour: f32,
    /// Left and right changed over.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
    /// Written down after the fact: the picture in the mod, packed by another program, was made like this. Any change ends it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub as_it_was: bool,
}
fn one() -> f32 {
    1.
}
fn is_one(x: &f32) -> bool {
    *x == 1.
}
pub type Recipes = BTreeMap<String, Recipe>;

fn recipe_file(p: &Project) -> PathBuf {
    p.home.join(format!("projects/{}_bookmark_pictures.json", p.stem))
}
pub fn load(p: &Project) -> Result<Recipes, String> {
    match std::fs::read(recipe_file(p)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", recipe_file(p).display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Recipes::new()),
        Err(e) => Err(format!("{}: {e}", recipe_file(p).display())),
    }
}
pub fn save(p: &Project, r: &Recipes) -> Result<(), String> {
    crate::project::save(&recipe_file(p), &(serde_json::to_string_pretty(r).map_err(|e| e.to_string())? + "\n"))
}

// ---------- paintings

pub type Painting = Grid<[u8; 3]>;

#[derive(Serialize, Clone, Debug)]
pub struct Source {
    pub path: String,
    pub name: String,
    /// Who painted it, and its licence; empty where nobody has written it down.
    pub credit: String,
}

const MOD: &str = "@mod/";
const KINDS: &[&str] = &["jpg", "jpeg", "png", "webp", "dds"];

pub fn place(p: &Project, f: &str) -> PathBuf {
    f.strip_prefix(MOD).map_or_else(|| p.workspace.join(f), |x| p.mod_path.join(x))
}

fn matching(root: &Path, pattern: &str) -> Vec<String> {
    fn go(at: PathBuf, done: String, rest: &[&str], out: &mut Vec<String>) {
        let Some((a, rest)) = rest.split_first() else { return out.push(done) };
        let mut names: Vec<String> = if a.contains('*') {
            let (x, z) = a.split_once('*').unwrap();
            let z = z.trim_start_matches(".*").replace('*', "");
            std::fs::read_dir(&at).into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).filter(|n| n.len() >= x.len() + z.len() && n.starts_with(x) && n.ends_with(&z)).collect()
        } else if at.join(a).exists() {
            vec![a.to_string()]
        } else {
            Vec::new()
        };
        names.sort();
        for n in names {
            let p = at.join(&n);
            if p.is_dir() != rest.is_empty() {
                go(p, if done.is_empty() { n } else { format!("{done}/{n}") }, rest, out);
            }
        }
    }
    let mut out = Vec::new();
    go(root.into(), String::new(), &pattern.split('/').collect::<Vec<_>>(), &mut out);
    out
}

/// Rows of a CREDITS.md: | file | work | licence | where from |
fn credits(t: &str) -> Vec<(String, String)> {
    t.lines()
        .filter_map(|l| {
            let c: Vec<&str> = l.trim().strip_prefix('|')?.split('|').map(str::trim).collect();
            let stem = c.first()?.rsplit('/').next()?.split('.').next()?;
            (c.len() > 3 && !stem.is_empty() && !stem.starts_with('-')).then(|| (stem.trim_matches('`').to_lowercase(), format!("{}. {}", c[1], c[2])))
        })
        .collect()
}

pub fn paintings(p: &Project) -> Vec<Source> {
    let l = &p.bookmark_pictures;
    let mut v: Vec<Source> = Vec::new();
    let mut read: BTreeMap<PathBuf, Vec<(String, String)>> = BTreeMap::new();
    for g in &l.paintings {
        let (root, pre, g) = g.strip_prefix(MOD).map_or((&p.workspace, "", g.as_str()), |x| (&p.mod_path, MOD, x));
        for f in matching(root, g) {
            let at = Path::new(&f);
            if !at.extension().is_some_and(|x| KINDS.contains(&x.to_string_lossy().to_lowercase().as_str())) || v.iter().any(|s| s.path == format!("{pre}{f}")) {
                continue;
            }
            let stem = at.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let dir = at.parent().unwrap_or(Path::new(""));
            // a folder for each painting, with the file always named alike
            let (name, home) = if stem == "source" { (dir.file_name().unwrap_or_default().to_string_lossy().into_owned(), dir.parent().unwrap_or(dir)) } else { (stem, dir) };
            let rows = read.entry(root.join(home)).or_insert_with_key(|d| credits(&crate::parse::read(&d.join("CREDITS.md"))));
            let k = name.to_lowercase();
            let credit = rows.iter().find(|r| r.0 == k || r.0.ends_with(&format!("_temp_{k}")) || r.0.ends_with(&format!("_loadscreen_{k}"))).map_or(String::new(), |r| r.1.clone());
            v.push(Source { path: format!("{pre}{f}"), name, credit });
        }
    }
    v
}

pub fn read_picture(f: &Path) -> Result<Painting, String> {
    let e = |x: String| format!("{}: {x}", f.display());
    if f.extension().is_some_and(|x| x.eq_ignore_ascii_case("dds")) {
        return Ok(read_dds(f)?.map(|c| [c[0], c[1], c[2]]));
    }
    let mut r = image::ImageReader::open(f).and_then(|r| r.with_guessed_format()).map_err(|x| e(x.to_string()))?;
    r.limits({
        let mut l = image::Limits::default();
        l.max_alloc = Some(1 << 30);
        l
    });
    let mut d = r.into_decoder().map_err(|x| e(x.to_string()))?;
    // a photograph may say which way up it is
    let turn = image::ImageDecoder::orientation(&mut d).unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut i = image::DynamicImage::from_decoder(d).map_err(|x| e(x.to_string()))?;
    i.apply_orientation(turn);
    let clear = i.color().has_alpha();
    let (w, h) = (i.width() as usize, i.height() as usize);
    let v = if clear {
        // what is transparent lies on black
        i.into_rgba8().into_raw().par_chunks_exact(4).map(|c| [0, 1, 2].map(|k| (c[k] as u32 * c[3] as u32 / 255) as u8)).collect()
    } else {
        i.into_rgb8().into_raw().par_chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()
    };
    Ok(Grid { w, h, v })
}

/// Width and height, as read_picture gives them, without opening the whole file where that can be helped.
pub fn size_of(f: &Path) -> Result<[usize; 2], String> {
    let e = |x: String| format!("{}: {x}", f.display());
    if f.extension().is_some_and(|x| x.eq_ignore_ascii_case("dds")) {
        return read_dds(f).map(|g| [g.w, g.h]);
    }
    let mut d = image::ImageReader::open(f).and_then(|r| r.with_guessed_format()).map_err(|x| e(x.to_string()))?.into_decoder().map_err(|x| e(x.to_string()))?;
    use image::{ImageDecoder, metadata::Orientation::*};
    let (w, h) = d.dimensions();
    let (w, h) = (w as usize, h as usize);
    Ok(if matches!(d.orientation(), Ok(Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH)) { [h, w] } else { [w, h] })
}

/// A piece of a painting (left, top, right, bottom in its points) at another size.
pub fn sample(g: &Painting, b: [f64; 4], w: usize, h: usize) -> Rgb {
    // far larger than needed: whole blocks are averaged first, which keeps memory small
    let k = (((b[2] - b[0]) / w as f64).min((b[3] - b[1]) / h as f64) / 4.).floor().max(1.) as usize;
    let pad = (4. * ((b[2] - b[0]) / w as f64).max((b[3] - b[1]) / h as f64)).ceil() + 2.;
    let (x0, y0) = ((b[0] - pad).max(0.) as usize, (b[1] - pad).max(0.) as usize);
    let (x1, y1) = (((b[2] + pad).ceil() as usize).min(g.w), ((b[3] + pad).ceil() as usize).min(g.h));
    let (cw, ch) = (((x1 - x0) / k).max(1), ((y1 - y0) / k).max(1));
    let mut a: Rgb = Grid::new(cw, ch);
    a.v.par_chunks_mut(cw).enumerate().for_each(|(y, row)| {
        for (x, o) in row.iter_mut().enumerate() {
            let mut s = [0u32; 3];
            for j in 0..k {
                let i = (y0 + y * k + j) * g.w + x0 + x * k;
                g.v[i..i + k].iter().for_each(|c| (0..3).for_each(|n| s[n] += c[n] as u32));
            }
            *o = s.map(|x| x as f32 / (k * k) as f32);
        }
    });
    let (x0, y0, k) = (x0 as f64, y0 as f64, k as f64);
    resize_from(&a, [(b[0] - x0) / k, (b[1] - y0) / k, (b[2] - x0) / k, (b[3] - y0) / k], w, h)
}

// ---------- the cut

/// The largest piece with this shape, as parts of the painting; `cy` says how far down it stands.
pub fn widest(size: [usize; 2], aspect: f64, cy: f64) -> [f64; 4] {
    let (w, h) = (size[0] as f64, size[1] as f64);
    if w / h > aspect {
        let x = h * aspect / w;
        [(1. - x) / 2., 0., (1. + x) / 2., 1.]
    } else {
        let y = w / aspect / h;
        [0., (1. - y) * cy, 1., (1. - y) * cy + y]
    }
}
/// Width by height of a piece in the painting's points.
pub fn aspect_of(size: [usize; 2], c: [f64; 4]) -> f64 {
    (c[2] - c[0]) * size[0] as f64 / ((c[3] - c[1]) * size[1] as f64)
}
/// The same piece with the shape the screen shows: about the same middle and the same size, inside the painting.
pub fn right(size: [usize; 2], c: [f64; 4], aspect: f64) -> [f64; 4] {
    let (w, h) = (size[0] as f64, size[1] as f64);
    let (mut pw, mut ph) = ((c[2] - c[0]) * w, (c[3] - c[1]) * h);
    if pw / ph > aspect { pw = ph * aspect } else { ph = pw / aspect }
    inside([(c[0] + c[2]) / 2. - pw / w / 2., (c[1] + c[3]) / 2. - ph / h / 2., (c[0] + c[2]) / 2. + pw / w / 2., (c[1] + c[3]) / 2. + ph / h / 2.])
}
/// Pushed back into the painting, shape kept; what is larger than the painting becomes smaller.
pub fn inside(mut c: [f64; 4]) -> [f64; 4] {
    let (w, h) = (c[2] - c[0], c[3] - c[1]);
    let k = (1. / w).min(1. / h).min(1.);
    let (w, h) = (w * k, h * k);
    c[0] = ((c[0] + c[2] - w) / 2.).clamp(0., 1. - w);
    c[1] = ((c[1] + c[3] - h) / 2.).clamp(0., 1. - h);
    [c[0], c[1], c[0] + w, c[1] + h]
}
/// Both pictures from a painting nobody has cut yet.
pub fn first(l: &Look, painting: &str, size: [usize; 2]) -> Recipe {
    Recipe { painting: painting.into(), tab: widest(size, l.tab.aspect(), 0.5), button: widest(size, l.button.aspect(), 0.5), light: 1., colour: 1., flip: false, as_it_was: false }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Which {
    Tab,
    Button,
}
pub const BOTH: [Which; 2] = [Which::Tab, Which::Button];
impl Which {
    pub fn say(self) -> &'static str {
        if self == Which::Tab { "tab" } else { "Start button" }
    }
    pub fn of(self, l: &Look) -> &Form {
        if self == Which::Tab { &l.tab } else { &l.button }
    }
    pub fn cut(self, r: &Recipe) -> [f64; 4] {
        if self == Which::Tab { r.tab } else { r.button }
    }
    pub fn cut_mut(self, r: &mut Recipe) -> &mut [f64; 4] {
        if self == Which::Tab { &mut r.tab } else { &mut r.button }
    }
}

/// The outline of the Start button, as the transparency of each point.
pub fn outline(p: &Project) -> Result<Vec<u8>, String> {
    let l = &p.bookmark_pictures;
    if l.mask.is_empty() {
        return Ok(vec![255; l.button.size[0] * l.button.size[1]]);
    }
    let g = read_picture(&p.data(&l.mask))?;
    if [g.w, g.h] != l.button.size {
        return Err(format!("{} is {} x {}, the button {} x {}", l.mask, g.w, g.h, l.button.size[0], l.button.size[1]));
    }
    Ok(g.v.iter().map(|c| c[0]).collect())
}

/// One picture as it goes into the mod.
pub fn make(l: &Look, mask: &[u8], g: &Painting, r: &Recipe, k: Which) -> Result<Rgba, String> {
    let c = k.cut(r);
    if !c.iter().all(|x| (-1e-6..=1.000001).contains(x)) || c[2] - c[0] < 1e-4 || c[3] - c[1] < 1e-4 || g.w == 0 {
        return Err(format!("the piece for the {} does not lie in the painting", k.say()));
    }
    let [w, h] = k.of(l).size;
    let (gw, gh) = (g.w as f64, g.h as f64);
    let a = sample(g, [c[0] * gw, c[1] * gh, c[2] * gw, c[3] * gh], w, h);
    let mut o: Rgba = Grid::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let q = a.v[y * w + if r.flip { w - 1 - x } else { x }];
            let grey = 0.299 * q[0] + 0.587 * q[1] + 0.114 * q[2];
            let q = q.map(|v| ((grey + (v - grey) * r.colour) * r.light).round().clamp(0., 255.) as u8);
            o.v[y * w + x] = [q[0], q[1], q[2], if k == Which::Button { mask[y * w + x] } else { 255 }];
        }
    }
    Ok(o)
}

// ---------- as the screen shows them

/// Frames and shades the game lays over them.
#[derive(Clone)]
pub struct Trim {
    shade: Option<Rgba>,
    fade: Option<Rgba>,
    frame: Option<Rgba>,
    button_shade: Option<Rgba>,
    button_frame: Option<Rgba>,
}
impl Trim {
    pub fn load(p: &Project) -> Trim {
        let get = |f: &str| [&p.mod_path, &p.game_path].iter().find_map(|r| read_dds(&r.join("gfx/interface").join(f)).ok());
        Trim {
            shade: get("buttons/button_stone_glass_overlay.dds"),
            fade: get("component_masks/mask_fade_vertical.dds"),
            frame: get("component_tiles/tile_frame_subwindow_01.dds"),
            button_shade: get("buttons/button_fancy_overlay.dds"),
            button_frame: get("bookmarks/start_buttons/start_frame.dds"),
        }
    }
}

fn scaled(g: &Rgba, w: usize, h: usize) -> Rgba {
    let c = resize(&g.map(|c| [c[0] as f32, c[1] as f32, c[2] as f32]), w, h);
    let a = resize(&g.map(|c| [c[3] as f32; 3]), w, h);
    Grid { w, h, v: c.v.iter().zip(&a.v).map(|(c, a)| [c[0], c[1], c[2], a[0]].map(|x| x.round().clamp(0., 255.) as u8)).collect() }
}
fn overlay(g: &mut Rgba, by: &Option<Rgba>) {
    let Some(b) = by else { return };
    let b = scaled(b, g.w, g.h);
    for (q, s) in g.v.iter_mut().zip(&b.v) {
        for i in 0..3 {
            let (x, y) = (q[i] as f32 / 255., s[i] as f32 / 255.);
            let o = if x < 0.5 { 2. * x * y } else { 1. - 2. * (1. - x) * (1. - y) };
            let a = s[3] as f32 / 255.;
            q[i] = ((x + (o - x) * a) * 255.).round() as u8;
        }
    }
}

/// The picture at twice the size the screen has, squeezed as the game squeezes it, with shade, frame and words.
pub fn seen(l: &Look, t: &Trim, g: &Rgba, k: Which, words: &str) -> Rgba {
    let [w, h] = k.of(l).shown.map(|x| x * 2);
    let mut a = scaled(g, w, h);
    let white = [250., 244., 228., 255.];
    let write = |on: &mut Rgba, px: f32, cx: f32, cy: f32| {
        let f = cards::font();
        let wide: f32 = words.chars().map(|c| f.metrics(c, px).advance_width).sum();
        let px = px * ((on.w as f32 - 30.) / wide.max(1.)).min(1.);
        for (dx, dy) in [(-2., 0.), (2., 0.), (0., -2.), (0., 2.), (1., 2.)] {
            letters(on, f, words, px, |_, r| (cx + r + dx, cy + dy), 0., [0., 0., 0., 150.]);
        }
        letters(on, f, words, px, |_, r| (cx + r, cy), 0., white);
    };
    if k == Which::Button {
        overlay(&mut a, &t.button_shade);
        if let Some(f) = &t.button_frame {
            lay(&mut a, &scaled(f, w, h), 0, 0);
        }
        write(&mut a, 46., w as f32 / 2., h as f32 / 2.);
        return a;
    }
    overlay(&mut a, &t.shade);
    if let Some(f) = &t.fade {
        let f = scaled(f, w, h);
        a.v.iter_mut().zip(&f.v).for_each(|(q, s)| *q = over(*q, [25.; 3], s[3] as f32 / 510.));
    }
    // the frame stands a little outside, its corners keep their size
    let (mx, my) = (w * 5 / 200, h * 13 / 200);
    let mut o: Rgba = Grid::new(w + 2 * mx, h + 2 * my);
    lay(&mut o, &a, mx as i64, my as i64);
    if let Some(f) = &t.frame {
        let e = 30;
        let at = |i: usize, n: usize, from: usize| {
            let (i, n) = (i / 2, n / 2);
            if i < e { i } else if i + e >= n { from - (n - i) } else { e + (i - e) * (from - 2 * e) / (n - 2 * e).max(1) }
        };
        for y in 0..o.h {
            for x in 0..o.w {
                let c = f.v[at(y, o.h, f.h).min(f.h - 1) * f.w + at(x, o.w, f.w).min(f.w - 1)];
                let q = &mut o.v[y * (w + 2 * mx) + x];
                *q = over(*q, [c[0] as f32, c[1] as f32, c[2] as f32], c[3] as f32 / 255.);
            }
        }
    }
    let (cx, cy) = (o.w as f32 / 2., o.h as f32 / 2.);
    write(&mut o, 32., cx, cy);
    o
}

// ---------- what the mod has

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Has {
    /// No file: the game shows an empty tab or button.
    Missing,
    /// The file cannot be read.
    Broken(String),
    /// Nobody told the toolkit how it was made.
    Elsewhere,
    /// As the toolkit would make it.
    Same,
    /// The toolkit would make it otherwise.
    Waits,
}
impl Has {
    pub fn say(&self) -> String {
        match self {
            Has::Missing => "no picture".into(),
            Has::Broken(e) => format!("cannot be read: {e}"),
            Has::Elsewhere => "made elsewhere".into(),
            Has::Same => "as set here".into(),
            Has::Waits => "waits to be written".into(),
        }
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct Row {
    pub key: String,
    pub off: bool,
    pub tab: Has,
    pub button: Has,
    pub painting: Option<String>,
    /// How much narrower than painted the game shows the tab and the button, in hundredths; 0 is right.
    pub narrow: [i32; 2],
    /// Other bookmarks of the live list with the same tab.
    pub twins: Vec<String>,
    pub notes: Vec<String>,
}
impl Row {
    pub fn waits(&self) -> bool {
        self.tab == Has::Waits || self.button == Has::Waits || self.painting.is_some() && (self.tab == Has::Missing || self.button == Has::Missing)
    }
}

/// Mean difference of two pictures of one size, 0 to 255, in blocks of four by four: what packing does to single points falls
/// out. What neither shows does not count.
pub fn differ(a: &Rgba, b: &Rgba) -> f32 {
    if (a.w, a.h) != (b.w, b.h) {
        return 255.;
    }
    let (mut s, mut n) = (0f32, 0f32);
    for y in (0..a.h).step_by(4) {
        for x in (0..a.w).step_by(4) {
            let (mut d, mut m) = ([0i32; 4], 0);
            for i in 0..16 {
                let (x, y) = (x + i % 4, y + i / 4);
                if x < a.w && y < a.h {
                    let (p, q) = (a.v[y * a.w + x], b.v[y * a.w + x]);
                    if p[3] > 8 || q[3] > 8 {
                        m += 1;
                        (0..4).for_each(|k| d[k] += p[k] as i32 - q[k] as i32);
                    }
                }
            }
            s += (d[0].abs() + d[1].abs() + d[2].abs()) as f32 / 3. + d[3].abs() as f32 / 8.;
            n += m as f32;
        }
    }
    s / n.max(1.)
}
/// Up to here two pictures from different programs are the same.
const ALIKE: f32 = 2.5;

/// What the work needs from the disk, read once.
#[derive(Clone)]
pub struct Shop {
    pub mask: Vec<u8>,
    pub trim: Trim,
    pub sources: Vec<Source>,
}
impl Shop {
    pub fn open(p: &Project) -> Result<Shop, String> {
        let sources = paintings(p);
        Ok(Shop { mask: outline(p)?, trim: Trim::load(p), sources })
    }
    pub fn with(&self, s: Source) -> Shop {
        let mut x = self.clone();
        x.sources.insert(0, s);
        x
    }
    pub fn name(&self, f: &str) -> String {
        self.sources.iter().find(|s| s.path == f).map_or_else(|| f.rsplit('/').next().unwrap_or(f).to_string(), |s| s.name.clone())
    }
}

/// Both pictures of a bookmark.
pub fn both(p: &Project, s: &Shop, r: &Recipe) -> Made {
    let g = read_picture(&place(p, &r.painting))?;
    let l = &p.bookmark_pictures;
    Ok(([make(l, &s.mask, &g, r, Which::Tab)?, make(l, &s.mask, &g, r, Which::Button)?], [g.w, g.h]))
}

pub fn in_mod(p: &Project, key: &str, k: Which) -> Option<Result<Rgba, String>> {
    let f = p.mod_path.join(k.of(&p.bookmark_pictures).file(key));
    f.is_file().then(|| read_dds(&f))
}

fn compare(had: &Option<Result<(Rgba, Vec<u8>), String>>, new: Option<&Rgba>, as_it_was: bool) -> Has {
    match (had, new) {
        (None, _) => Has::Missing,
        (Some(Err(e)), _) => Has::Broken(e.clone()),
        (_, None) => Has::Elsewhere,
        // what this toolkit packed is the same to the last byte, or it was changed since
        (Some(Ok((g, a))), Some(b)) => if *a == encode_dds(b) || as_it_was && differ(g, b) < 8. { Has::Same } else { Has::Waits },
    }
}

/// One bookmark against the mod, without its twins.
pub fn judge(p: &Project, s: &Shop, key: &str, off: bool, r: Option<&Recipe>, screen: &str) -> Row {
    judge_made(p, s, key, off, r, r.map(|r| both(p, s, r)).as_ref(), screen)
}
type Made = Result<([Rgba; 2], [usize; 2]), String>;
/// The same where the pictures are made already.
pub fn judge_made(p: &Project, s: &Shop, key: &str, off: bool, r: Option<&Recipe>, made: Option<&Made>, screen: &str) -> Row {
    let l = &p.bookmark_pictures;
    let pics = made.and_then(|m| m.as_ref().ok());
    let had = BOTH.map(|k| {
        let f = p.mod_path.join(k.of(l).file(key));
        f.is_file().then(|| std::fs::read(&f).map_err(|e| e.to_string()).and_then(|b| Ok((decode_dds(&b)?, b))))
    });
    let [tab, button] = [0, 1].map(|i| compare(&had[i], pics.map(|m| &m.0[i]), r.is_some_and(|r| r.as_it_was)));
    let mut notes = Vec::new();
    for (k, h) in BOTH.iter().zip(&had) {
        if let Some(Ok((g, _))) = h {
            let z = k.of(l).size;
            if g.w % 4 != 0 || g.h % 4 != 0 {
                notes.push(format!("the {} in the mod is {} x {}: the game wants sides that four divides", k.say(), g.w, g.h));
            } else if [g.w, g.h] != z {
                notes.push(format!("the {} in the mod is {} x {}, the others are {} x {}", k.say(), g.w, g.h, z[0], z[1]));
            }
        }
    }
    let mut narrow = [0; 2];
    if let (Some(r), Some(Ok((_, z)))) = (r, made) {
        narrow = BOTH.map(|k| ((1. - k.of(l).aspect() / aspect_of(*z, k.cut(r))) * 100.).round() as i32);
        for k in BOTH {
            let (c, [w, _]) = (k.cut(r), k.of(l).shown);
            if (c[2] - c[0]) * (z[0] as f64) < w as f64 {
                notes.push(format!("the piece for the {} is only {:.0} points wide and will look blurred", k.say(), (c[2] - c[0]) * z[0] as f64));
            }
        }
        if let Some(x) = s.sources.iter().find(|x| x.path == r.painting).filter(|x| x.credit.is_empty() && !x.path.starts_with(MOD)) {
            notes.push(format!("nobody has written down who made {}", x.name));
        }
    }
    if let Some(Err(e)) = made {
        notes.push(e.clone());
    }
    if screen.contains(&l.tab.file(key)) {
        notes.push("its tab also stands in the column of starts, there cut at the edges instead of squeezed".into());
    }
    Row { key: key.into(), off, tab, button, painting: r.map(|r| r.painting.clone()), narrow, twins: Vec::new(), notes }
}

/// All bookmarks that are kept up to date, and the closed ones that have a recipe.
pub fn status(w: &World, s: &Shop, list: &[Card], r: &Recipes) -> Vec<Row> {
    let p = w.project();
    let screen = crate::parse::read(&p.mod_path.join(&p.bookmark_pictures.screen));
    let keep: Vec<&str> = cards::kept(w, list).iter().map(|c| c.key.as_str()).collect();
    let v: Vec<&Card> = list.iter().filter(|c| keep.contains(&c.key.as_str()) || r.contains_key(&c.key)).collect();
    // a few at a time: an opened painting is large
    let mut rows: Vec<Row> = v.chunks(6).flat_map(|v| v.par_iter().map(|c| judge(p, s, &c.key, c.off, r.get(&c.key), &screen)).collect::<Vec<_>>()).collect();
    let tabs: Vec<Option<Rgba>> = rows.par_iter().map(|r| in_mod(p, &r.key, Which::Tab).and_then(|x| x.ok())).collect();
    for i in 0..rows.len() {
        rows[i].twins = (0..rows.len()).filter(|j| *j != i && !rows[*j].off && !rows[i].off).filter(|j| matches!((&tabs[i], &tabs[*j]), (Some(a), Some(b)) if differ(a, b) <= ALIKE)).map(|j| rows[j].key.clone()).collect();
    }
    rows
}

/// Both pictures of each bookmark as the screen shows them: at the left those in the mod, at the right the new ones.
pub fn sheet(w: &World, s: &Shop, r: &Recipes, keys: &[String], dir: &Path) -> Result<PathBuf, String> {
    let p = w.project();
    let l = &p.bookmark_pictures;
    let made: Vec<_> = keys.chunks(6).flat_map(|v| v.par_iter().map(|k| r.get(k).ok_or_else(|| format!("{k}: no painting is chosen")).and_then(|x| both(p, s, x).map_err(|e| format!("{k}: {e}")))).collect::<Vec<_>>()).collect::<Result<_, String>>()?;
    let (tw, bw, high) = (l.tab.shown[0] * 2 + 40, l.button.shown[0] * 2 + 20, l.tab.shown[1].max(l.button.shown[1]) * 2 + 24);
    let mut o: Rgba = Grid { w: 2 * (tw + bw), h: high * keys.len(), v: vec![[46, 42, 38, 255]; 2 * (tw + bw) * high * keys.len()] };
    for (n, (k, (new, _))) in keys.iter().zip(&made).enumerate() {
        let words = cards::title_of(w, k);
        for (i, b) in BOTH.iter().enumerate() {
            let x = if i == 0 { 10 } else { tw + 10 };
            let say = if i == 0 { words.as_str() } else { "START" };
            if let Some(Ok(g)) = in_mod(p, k, *b) {
                lay(&mut o, &seen(l, &s.trim, &g, *b, say), x as i64, (n * high + 8) as i64);
            }
            lay(&mut o, &seen(l, &s.trim, &new[i], *b, say), (tw + bw + x) as i64, (n * high + 8) as i64);
            write_png(&dir.join(format!("{k}_{}.png", if i == 0 { "tab" } else { "button" })), &new[i])?;
        }
    }
    let f = dir.join("sheet.png");
    write_png(&f, &o)?;
    Ok(f)
}

/// Writes the pictures of these bookmarks, with a backup that 'undo' takes back.
pub fn write(w: &World, s: &Shop, list: &[Card], r: &Recipes, keys: &[String]) -> Result<write::Record, String> {
    let p = w.project();
    let l = &p.bookmark_pictures;
    let mut files = Vec::new();
    for k in keys {
        if !list.iter().any(|c| c.key == *k && !c.file.is_empty()) {
            return Err(format!("{k} is not in the mod yet. Write the bookmark first."));
        }
        let x = r.get(k).ok_or_else(|| format!("{k}: no painting is chosen"))?;
        let (pics, _) = both(p, s, x).map_err(|e| format!("{k}: {e}"))?;
        for (i, g) in BOTH.iter().zip(&pics) {
            files.push(Bytes::new(p, i.of(l).file(k), encode_dds(g))?);
        }
    }
    files.retain(|f| f.before.as_deref() != Some(&f.after));
    write::put(p, files, &format!("tab and button pictures: {}", keys.join(", ")))
}

/// Takes a picture from anywhere on this computer among the paintings, with who made it. The file itself is copied, never moved.
pub fn add_painting(p: &Project, file: &Path, name: &str, work: &str, licence: &str, from: &str) -> Result<Source, String> {
    let l = &p.bookmark_pictures;
    let kind = file.extension().map(|x| x.to_string_lossy().to_lowercase()).filter(|x| KINDS.contains(&x.as_str())).ok_or("A painting has to be a jpg, png, webp or dds file.")?;
    let clean = |s: &str| s.replace(['|', '\n', '\r'], " ").trim().to_string();
    let (work, licence, from) = (clean(work), clean(licence), clean(from));
    if work.is_empty() || licence.is_empty() {
        return Err("Write down what it shows, who made it and its licence. Players see this picture, so somebody will ask.".into());
    }
    let g = read_picture(file)?;
    if g.w < l.tab.shown[0] || g.h < l.tab.shown[1] {
        return Err(format!("The picture is only {} x {}.", g.w, g.h));
    }
    let name = crate::project::safe_name(name).to_lowercase();
    let rel = format!("{}/{name}.{kind}", l.keep);
    let dir = p.data(&l.keep);
    let b = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    if let Some(x) = KINDS.iter().map(|k| dir.join(format!("{name}.{k}"))).find(|x| x.exists()) {
        return Err(format!("There is a painting {} already. Choose another name.", x.file_name().unwrap_or_default().to_string_lossy()));
    }
    let credits = dir.join("CREDITS.md");
    let mut t = if credits.exists() {
        std::fs::read_to_string(&credits).map_err(|e| format!("{}: {e}", credits.display()))?
    } else {
        "# Pictures for bookmark tabs and Start buttons: credits\n\n| File | Work, painter, year | Licence | Source |\n|---|---|---|---|\n".into()
    };
    if !t.ends_with('\n') {
        t.push('\n');
    }
    t += &format!("| {name}.{kind} | {work} | {licence} | {from} |\n");
    let to = p.data(&rel);
    std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&to, b)).map_err(|e| format!("{}: {e}", to.display()))?;
    crate::project::save(&credits, &t)?;
    Ok(Source { path: rel, name, credit: format!("{work}. {licence}") })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cuts() {
        let near = |a: [f64; 4], b: [f64; 4]| assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9), "{a:?} {b:?}");
        near(widest([1000, 1000], 2., 0.5), [0., 0.25, 1., 0.75]);
        near(widest([1000, 1000], 2., 0.), [0., 0., 1., 0.5]);
        near(widest([4000, 1000], 2., 0.3), [0.25, 0., 0.75, 1.]);
        near(inside([-0.1, 0.2, 0.4, 0.7]), [0., 0.2, 0.5, 0.7]);
        near(inside([-0.5, 0., 1.5, 0.5]), [0., 0.125, 1., 0.375]);
        for c in [[0., 0.1, 1., 0.3], [0.8, 0.8, 1., 1.], [0.1, 0., 0.2, 1.]] {
            let r = right([3000, 2000], c, 2.5);
            assert!((aspect_of([3000, 2000], r) - 2.5).abs() < 1e-9 && r.iter().all(|x| (-1e-9..=1. + 1e-9).contains(x)), "{r:?}");
            near(right([3000, 2000], r, 2.5), r);
        }
    }
    #[test]
    fn pieces_keep_their_place() {
        // a slope: a cut out of it is the same slope, with and without the coarse step
        for (w, h) in [(600, 400), (6000, 4000)] {
            let g: Painting = Grid { w, h, v: (0..w * h).map(|i| [(i % w * 255 / w) as u8, (i / w * 255 / h) as u8, 7]).collect() };
            let o = sample(&g, [0.2 * w as f64, 0.1 * h as f64, 0.7 * w as f64, 0.9 * h as f64], 100, 50);
            for (x, y) in [(0, 0), (50, 25), (99, 49)] {
                let c = o.v[y * 100 + x];
                let want = [(0.2 + 0.5 * (x as f32 + 0.5) / 100.) * 255., (0.1 + 0.8 * (y as f32 + 0.5) / 50.) * 255.];
                assert!((c[0] - want[0]).abs() < 1.6 && (c[1] - want[1]).abs() < 1.6 && (c[2] - 7.).abs() < 0.1, "{c:?} {want:?}");
            }
        }
    }
    #[test]
    fn credit_rows() {
        let c = credits("# x\n| Mod file | Work | Licence | Source |\n|---|---|---|---|\n| LR_temp_gaul.dds | Royer, V (1899) | Public domain | http |\n| `sea.jpg` | A | B | |\n");
        assert_eq!(c[1], ("lr_temp_gaul".into(), "Royer, V (1899). Public domain".into()));
        assert_eq!(c[2].0, "sea");
    }
    #[test]
    fn flips_and_lights() {
        let l = Look { tab: Form { folder: "a".into(), size: [8, 4], shown: [8, 4] }, ..Default::default() };
        let g: Painting = Grid { w: 8, h: 4, v: (0..32).map(|i| if i % 8 < 4 { [100, 50, 50] } else { [10, 10, 10] }).collect() };
        let mut r = first(&l, "x", [8, 4]);
        let a = make(&l, &[], &g, &r, Which::Tab).unwrap();
        assert_eq!((a.v[0], a.v[7]), ([100, 50, 50, 255], [10, 10, 10, 255]));
        (r.flip, r.light, r.colour) = (true, 2., 0.);
        let b = make(&l, &[], &g, &r, Which::Tab).unwrap();
        assert_eq!((b.v[0], b.v[7]), ([20, 20, 20, 255], [130, 130, 130, 255]));
        r.tab = [0.5, 0., 1.5, 1.];
        assert!(make(&l, &[], &g, &r, Which::Tab).is_err());
    }
}
