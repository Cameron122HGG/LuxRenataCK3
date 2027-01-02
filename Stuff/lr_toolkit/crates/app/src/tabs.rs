//! The page "Tabs and buttons": the two small pictures of a bookmark, cut from a painting with two frames that can be moved.
use crate::{Data, GOLD, GREEN, RED, Shared, pages::{Job, head, job, many}};
use eframe::egui;
use egui::{Color32, Pos2, Rect, RichText, Sense, Ui, pos2, vec2};
use lrt_core::{cards::{self, Card}, paint::Rgba, tabs::{self, *}, write, *};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc, time::{Duration, Instant}};

struct Ready {
    shop: Arc<Shop>,
    list: Arc<Vec<Card>>,
    screen: Arc<String>,
}
/// The painting on show.
struct Canvas {
    path: String,
    g: Arc<Painting>,
    tex: egui::TextureHandle,
}
type Opened = (String, Result<(Arc<Painting>, Rgba), String>);
/// Pictures as the screen shows them: new and in the mod, tab and button.
type Seen = (String, Recipe, Result<[Rgba; 2], String>);

#[derive(Clone, PartialEq)]
enum Ask {
    One(String),
    All(Vec<String>),
}

#[derive(Default)]
struct New {
    file: String,
    name: String,
    work: String,
    licence: String,
    from: String,
}

#[derive(Default)]
pub struct Tabs {
    ready: Option<Ready>,
    ready_job: Job<Ready>,
    rows: BTreeMap<String, Row>,
    rows_job: Job<Vec<Row>>,
    recipes: Recipes,
    sel: String,
    canvas: Option<Canvas>,
    open_job: Job<Opened>,
    /// Why a painting could not be opened.
    bad: Option<(String, String)>,
    new: Option<[egui::TextureHandle; 2]>,
    old: Option<(String, [Option<egui::TextureHandle>; 2])>,
    seen_job: Job<Seen>,
    due: Option<Instant>,
    /// The frame being dragged, the corner (or 9 for the whole), and where it began.
    grip: Option<(Which, usize, Pos2, [f64; 4])>,
    thumbs: BTreeMap<String, Option<egui::TextureHandle>>,
    thumb_job: Job<Vec<(String, Option<Rgba>)>>,
    find: String,
    add: Option<New>,
    ask: Option<Ask>,
    write_job: Job<write::Record>,
}

fn image(g: &Rgba) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([g.w, g.h], g.v.as_flattened())
}
/// Scaled down for the screen.
fn small(g: &Painting, w: usize, h: usize) -> Rgba {
    let k = (w as f64 / g.w as f64).min(h as f64 / g.h as f64).min(1.);
    let (w, h) = (((g.w as f64 * k) as usize).max(1), ((g.h as f64 * k) as usize).max(1));
    tabs::sample(g, [0., 0., g.w as f64, g.h as f64], w, h).map(|c| [c[0].clamp(0., 255.) as u8, c[1].clamp(0., 255.) as u8, c[2].clamp(0., 255.) as u8, 255])
}
fn colour(k: Which) -> Color32 {
    if k == Which::Tab { GOLD } else { Color32::from_rgb(120, 200, 235) }
}

impl Tabs {
    /// The mod was read anew.
    pub fn load(&mut self, d: &Data) -> Result<(), String> {
        let sel = std::mem::take(&mut self.sel);
        *self = Tabs { sel, thumbs: std::mem::take(&mut self.thumbs), ..Default::default() };
        // a painting that could not be shown is tried again
        self.thumbs.retain(|_, t| t.is_some());
        self.recipes = tabs::load(d.w.project())?;
        Ok(())
    }
    fn keep(&mut self, s: &mut Shared) {
        if let Err(e) = tabs::save(s.d.w.project(), &self.recipes) {
            s.bad(e);
        }
    }
    /// The recipe on show was changed by hand.
    fn changed(&mut self, wait: u64) {
        if let Some(r) = self.recipes.get_mut(&self.sel) {
            r.as_it_was = false;
        }
        self.due = Some(Instant::now() + Duration::from_millis(wait));
    }

    fn jobs(&mut self, ctx: &egui::Context, s: &mut Shared) {
        let d = s.d.clone();
        if self.ready.is_none() && self.ready_job.is_none() {
            let d = d.clone();
            self.ready_job = job(ctx, move || {
                let p = d.w.project();
                Ok(Ready { shop: Arc::new(Shop::open(p)?), list: Arc::new(cards::list(&d.w)), screen: Arc::new(parse::read(&p.mod_path.join(&p.bookmark_pictures.screen))) })
            });
        }
        if let Some(r) = self.ready_job.as_ref().and_then(|r| r.try_recv().ok()) {
            match r {
                Ok(r) => {
                    if !r.list.iter().any(|c| c.key == self.sel) {
                        self.sel = r.list.iter().find(|c| !c.off).map_or(String::new(), |c| c.key.clone());
                    }
                    let (d, shop, list, x) = (d.clone(), r.shop.clone(), r.list.clone(), self.recipes.clone());
                    self.rows_job = job(ctx, move || Ok(tabs::status(&d.w, &shop, &list, &x)));
                    self.ready = Some(r);
                    self.ready_job = None;
                    self.due = Some(Instant::now());
                }
                Err(e) => s.bad(e),
            }
        }
        if let Some(r) = self.rows_job.as_ref().and_then(|r| r.try_recv().ok()) {
            self.rows_job = None;
            match r {
                Ok(v) => {
                    for r in v {
                        // what was changed meanwhile has a newer verdict
                        self.rows.entry(r.key.clone()).and_modify(|x| x.twins = r.twins.clone()).or_insert(r);
                    }
                }
                Err(e) => s.bad(e),
            }
        }
        if let Some(r) = self.write_job.as_ref().and_then(|r| r.try_recv().ok()) {
            self.write_job = None;
            match r {
                Ok(r) => {
                    s.ok(format!("{} written: {}. Backup: {}. It can be undone under 'Changes to write'.", many(r.files.len(), "file"), r.what, r.folder.display()));
                    s.reload = true;
                }
                Err(e) => s.bad(e),
            }
        }
        if let Some((k, r)) = self.open_job.as_ref().and_then(|r| r.try_recv().ok()).and_then(|r| r.ok()) {
            self.open_job = None;
            match r {
                Ok((g, t)) => {
                    self.canvas = Some(Canvas { path: k, g, tex: ctx.load_texture("painting", image(&t), egui::TextureOptions::LINEAR) });
                    self.due = Some(Instant::now());
                }
                Err(e) => {
                    self.bad = Some((k, e.clone()));
                    s.bad(e);
                }
            }
        }
        let Some(ready) = &self.ready else { return };
        // the painting of the chosen bookmark
        if let Some(r) = self.recipes.get(&self.sel) {
            let there = self.canvas.as_ref().is_some_and(|c| c.path == r.painting) || self.bad.as_ref().is_some_and(|b| b.0 == r.painting);
            if !there && self.open_job.is_none() {
                let (k, d) = (r.painting.clone(), d.clone());
                self.open_job = job(ctx, move || {
                    let g = tabs::read_picture(&tabs::place(d.w.project(), &k));
                    Ok((k, g.map(|g| { let t = small(&g, 1600, 1200); (Arc::new(g), t) })))
                });
            }
        }
        // what the mod has
        if self.old.as_ref().is_none_or(|o| o.0 != self.sel) {
            let p = d.w.project();
            let words = cards::title_of(&d.w, &self.sel);
            let t = [0, 1].map(|i| {
                let g = tabs::in_mod(p, &self.sel, BOTH[i])?.ok()?;
                let x = tabs::seen(&p.bookmark_pictures, &ready.shop.trim, &g, BOTH[i], if i == 0 { &words } else { "START" });
                Some(ctx.load_texture("old", image(&x), egui::TextureOptions::LINEAR))
            });
            self.old = Some((self.sel.clone(), t));
        }
        // how the new ones would look
        if let Some((k, r, x)) = self.seen_job.as_ref().and_then(|r| r.try_recv().ok()).and_then(|r| r.ok()) {
            self.seen_job = None;
            if k == self.sel && self.recipes.get(&k) == Some(&r) {
                match x {
                    Ok(x) => {
                        let p = d.w.project();
                        let words = cards::title_of(&d.w, &k);
                        self.new = Some([0, 1].map(|i| ctx.load_texture("new", image(&tabs::seen(&p.bookmark_pictures, &ready.shop.trim, &x[i], BOTH[i], if i == 0 { &words } else { "START" })), egui::TextureOptions::LINEAR)));
                        if self.grip.is_none() {
                            let twins = self.rows.get(&k).map_or(Vec::new(), |r| r.twins.clone());
                            let off = ready.list.iter().find(|c| c.key == k).is_some_and(|c| c.off);
                            let g = self.canvas.as_ref().map_or([1, 1], |c| [c.g.w, c.g.h]);
                            let row = tabs::judge_made(p, &ready.shop, &k, off, Some(&r), Some(&Ok((x, g))), &ready.screen);
                            self.rows.insert(k, Row { twins, ..row });
                        }
                    }
                    Err(e) => s.bad(e),
                }
            } else {
                self.due = Some(Instant::now());
            }
        }
        if let Some(t) = self.due {
            if t > Instant::now() {
                ctx.request_repaint_after(t - Instant::now());
            } else if self.seen_job.is_none() {
                if let (Some(r), Some(c)) = (self.recipes.get(&self.sel), &self.canvas) {
                    if c.path == r.painting {
                        self.due = None;
                        let (k, r, g, shop, d) = (self.sel.clone(), r.clone(), c.g.clone(), ready.shop.clone(), d.clone());
                        self.seen_job = job(ctx, move || {
                            let l = &d.w.project().bookmark_pictures;
                            let x = tabs::make(l, &shop.mask, &g, &r, Which::Tab).and_then(|a| Ok([a, tabs::make(l, &shop.mask, &g, &r, Which::Button)?]));
                            Ok((k, r, x))
                        });
                    }
                }
            }
        }
        // small pictures of the paintings, a few at a time
        if let Some(r) = self.thumb_job.as_ref().and_then(|r| r.try_recv().ok()) {
            self.thumb_job = None;
            for (k, g) in r.unwrap_or_default() {
                self.thumbs.insert(k, g.map(|g| ctx.load_texture("thumb", image(&g), egui::TextureOptions::LINEAR)));
            }
        }
        if self.thumb_job.is_none() {
            let v: Vec<String> = ready.shop.sources.iter().filter(|x| !self.thumbs.contains_key(&x.path)).take(4).map(|x| x.path.clone()).collect();
            if !v.is_empty() {
                let d = d.clone();
                self.thumb_job = job(ctx, move || Ok(v.into_iter().map(|k| { let g = tabs::read_picture(&tabs::place(d.w.project(), &k)).ok().map(|g| small(&g, 200, 110)); (k, g) }).collect()));
            }
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, s: &mut Shared) {
        let ctx = ui.ctx().clone();
        self.jobs(&ctx, s);
        // a file dropped on the window
        if let Some(f) = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone())) {
            self.add = Some(New { name: f.file_stem().unwrap_or_default().to_string_lossy().into_owned(), file: f.display().to_string(), ..Default::default() });
        }
        head(ui, "Tabs and buttons", "The two small pictures of a bookmark, cut from a painting. Drag a frame to move it, a corner to make it larger or smaller. Nothing goes into the mod before you write it.");
        if self.ready.is_none() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Looking at the pictures");
            });
            return;
        }
        egui::Panel::left("tabs_list").default_size(250.).show(ui, |ui| self.list(ui, s));
        egui::Panel::right("tabs_paintings").default_size(250.).show(ui, |ui| self.library(ui, s));
        self.work(ui, s);
    }

    fn list(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        let list = self.ready.as_ref().unwrap().list.clone();
        let live: Vec<String> = cards::kept(&d.w, &list).iter().map(|c| c.key.clone()).collect();
        let wait: Vec<String> = live.iter().filter(|k| self.rows.get(*k).is_some_and(|r| r.waits())).cloned().collect();
        ui.horizontal(|ui| {
            if ui.add_enabled(!wait.is_empty() && self.write_job.is_none(), egui::Button::new(format!("Write {} waiting", wait.len()))).clicked() {
                self.ask = Some(Ask::All(wait));
            }
            if self.rows_job.is_some() {
                ui.spinner();
            }
        });
        let mut pick = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let row = |ui: &mut Ui, c: &Card, pick: &mut Option<String>| {
                let r = self.rows.get(&c.key);
                let (fill, col, tip) = match r {
                    None => (false, ui.visuals().weak_text_color(), "not looked at yet".to_string()),
                    Some(r) => {
                        let bad = [&r.tab, &r.button].into_iter().any(|h| matches!(h, Has::Missing | Has::Broken(_)));
                        let made = r.painting.is_some();
                        (made || bad, if bad { RED } else if r.waits() { GOLD } else if made { GREEN } else { ui.visuals().weak_text_color() }, format!("Tab: {}\nStart button: {}", r.tab.say(), r.button.say()))
                    }
                };
                ui.horizontal(|ui| {
                    let (dot, x) = ui.allocate_exact_size(vec2(12., 12.), Sense::hover());
                    if fill { ui.painter().circle_filled(dot.center(), 4., col) } else { ui.painter().circle_stroke(dot.center(), 4., egui::Stroke::new(1., col)) };
                    x.on_hover_text(tip);
                    if ui.selectable_label(self.sel == c.key, cards::title_of(&d.w, &c.key)).on_hover_text(&c.key).clicked() {
                        *pick = Some(c.key.clone());
                    }
                });
            };
            let mut v: Vec<&Card> = list.iter().filter(|c| live.contains(&c.key)).collect();
            v.sort_by_key(|c| c.date);
            let mut last = Date::default();
            for c in v {
                if std::mem::replace(&mut last, c.date) != c.date {
                    ui.label(RichText::new(d.w.project().starts.iter().find(|s| s.date() == c.date).map_or(d.w.project().calendar.label(c.date.0), |s| s.name.clone())).color(GOLD));
                }
                row(ui, c, &mut pick);
            }
            ui.collapsing("Closed in the mod", |ui| list.iter().filter(|c| c.off && !live.contains(&c.key)).for_each(|c| row(ui, c, &mut pick)));
        });
        if let Some(k) = pick.filter(|k| *k != self.sel) {
            self.sel = k;
            (self.new, self.ask, self.grip, self.due) = (None, None, None, Some(Instant::now()));
        }
    }

    fn asking(&mut self, ui: &mut Ui, s: &mut Shared) {
        if self.write_job.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Writing");
            });
            return;
        }
        let Some(a) = self.ask.clone() else { return };
        let p = s.d.w.project();
        let (what, keys) = match a {
            Ask::One(k) => (format!("Write the tab and the Start button of {}", cards::title_of(&s.d.w, &k)), vec![k]),
            Ask::All(v) => (format!("Write the pictures of {}", many(v.len(), "bookmark")), v),
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("{what}? Into {}{}.", p.mod_path.file_name().unwrap_or_default().to_string_lossy(), Some(write::branch(p)).filter(|b| !b.is_empty()).map_or(String::new(), |b| format!(", branch {b}")))).strong());
            if ui.button("No").clicked() {
                self.ask = None;
            }
            if ui.button(RichText::new("Yes, write").color(GOLD)).clicked() {
                self.ask = None;
                let r = self.ready.as_ref().unwrap();
                let (d, shop, list, x) = (s.d.clone(), r.shop.clone(), r.list.clone(), self.recipes.clone());
                self.write_job = job(ui.ctx(), move || tabs::write(&d.w, &shop, &list, &x, &keys));
            }
        });
    }

    fn work(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        let l = &d.w.project().bookmark_pictures;
        let has = self.recipes.contains_key(&self.sel);
        let size = self.canvas.as_ref().filter(|c| self.recipes.get(&self.sel).is_some_and(|r| r.painting == c.path)).map(|c| [c.g.w, c.g.h]);
        let mut save = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(cards::title_of(&d.w, &self.sel)).size(17.).color(GOLD));
            if ui.add_enabled(has && size.is_some() && self.write_job.is_none(), egui::Button::new("Write both pictures")).clicked() {
                self.ask = Some(Ask::One(self.sel.clone()));
            }
            let off = self.recipes.get(&self.sel).zip(size).is_some_and(|(r, z)| BOTH.iter().any(|k| (tabs::aspect_of(z, k.cut(r)) / k.of(l).aspect() - 1.).abs() > 0.02));
            if ui.add_enabled(off, egui::Button::new("Right their shape")).on_hover_text("The screen squeezes these pictures. This cuts them in the shape it shows, so that nobody looks thin").clicked() {
                let (r, z) = (self.recipes.get_mut(&self.sel).unwrap(), size.unwrap());
                for k in BOTH {
                    let c = k.cut_mut(r);
                    *c = tabs::right(z, *c, k.of(l).aspect());
                }
                self.changed(0);
                save = true;
            }
            if ui.add_enabled(has, egui::Button::new("Button as the tab")).on_hover_text("Puts the blue frame round the same spot as the gold one").clicked() {
                if let Some(z) = size {
                    let r = self.recipes.get_mut(&self.sel).unwrap();
                    r.button = tabs::right(z, r.tab, l.button.aspect());
                    self.changed(0);
                    save = true;
                }
            }
            if ui.add_enabled(has, egui::Button::new("Forget")).on_hover_text("Forgets how the two are made. The pictures in the mod stay").clicked() {
                self.recipes.remove(&self.sel);
                self.rows.remove(&self.sel);
                self.new = None;
                save = true;
            }
            if self.seen_job.is_some() || self.open_job.is_some() {
                ui.spinner();
            }
        });
        self.asking(ui, s);
        if let Some(r) = self.recipes.get_mut(&self.sel) {
            let mut c = false;
            ui.horizontal(|ui| {
                ui.label("Light");
                c |= ui.add(egui::Slider::new(&mut r.light, 0.4..=1.8).step_by(0.05)).changed();
                ui.label("Colour");
                c |= ui.add(egui::Slider::new(&mut r.colour, 0.0..=1.6).step_by(0.05)).changed();
                c |= ui.checkbox(&mut r.flip, "Mirrored").changed();
            });
            if c {
                self.changed(80);
                save = true;
            }
        }

        // as the screen shows them
        let small = |x: &Form| vec2(x.shown[0] as f32, x.shown[1] as f32);
        egui::Grid::new("seen").spacing(vec2(14., 6.)).show(ui, |ui| {
            let old = self.old.as_ref().map(|o| &o.1);
            for (say, t) in [("In the mod", [0, 1].map(|i| old.and_then(|o| o[i].as_ref()))), ("As set here", [0, 1].map(|i| self.new.as_ref().map(|n| &n[i])))] {
                ui.label(RichText::new(say).weak());
                for (i, k) in BOTH.iter().enumerate() {
                    let z = if i == 0 { small(k.of(l)) * vec2(1.05, 1.13) } else { small(k.of(l)) };
                    match t[i] {
                        Some(t) => drop(ui.add(egui::Image::new((t.id(), z)))),
                        None => {
                            let (r, _) = ui.allocate_exact_size(z, Sense::hover());
                            ui.painter().rect_stroke(r, 2., egui::Stroke::new(1., Color32::from_gray(70)), egui::StrokeKind::Inside);
                            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, if say == "In the mod" { "no picture" } else if has { "" } else { "choose a painting" }, egui::FontId::proportional(13.), Color32::from_gray(140));
                        }
                    }
                }
                ui.end_row();
            }
        });
        if let Some(r) = self.rows.get(&self.sel) {
            let mut v = Vec::new();
            if r.narrow.iter().any(|n| n.abs() > 2) {
                v.push(format!("The screen shows the tab {}% and the button {}% narrower than painted.", r.narrow[0], r.narrow[1]));
            }
            if !r.twins.is_empty() {
                v.push(format!("The same tab as {}.", r.twins.iter().map(|k| cards::title_of(&d.w, k)).collect::<Vec<_>>().join(", ")));
            }
            v.extend(r.notes.iter().map(|n| format!("Look at: {n}")));
            if !has && r.tab == Has::Elsewhere {
                v.push("Made elsewhere: the toolkit does not know from what. Choose a painting at the right to make new ones.".into());
            }
            for n in v {
                ui.label(RichText::new(n).color(GOLD));
            }
        }
        ui.add_space(4.);
        save |= self.painting(ui);
        if save {
            self.keep(s);
        }
    }

    /// The painting with both frames; true when a change is finished.
    fn painting(&mut self, ui: &mut Ui) -> bool {
        let Some(path) = self.recipes.get(&self.sel).map(|r| r.painting.clone()) else {
            ui.label(RichText::new("No painting is chosen for this bookmark. Click one at the right, or drop a picture file on the window.").weak());
            return false;
        };
        if let Some((_, e)) = self.bad.as_ref().filter(|b| b.0 == path) {
            ui.colored_label(RED, e);
            return false;
        }
        let Some(c) = self.canvas.as_ref().filter(|c| c.path == path) else {
            ui.spinner();
            return false;
        };
        let name = self.ready.as_ref().and_then(|r| r.shop.sources.iter().find(|x| x.path == path)).map_or(path.clone(), |x| if x.credit.is_empty() { x.name.clone() } else { x.credit.clone() });
        ui.label(RichText::new(format!("{name}, {} x {}", c.g.w, c.g.h)).weak());
        let free = ui.available_size();
        let (gw, gh) = (c.g.w as f32, c.g.h as f32);
        let k = (free.x / gw).min((free.y - 6.).max(160.) / gh);
        let (rect, resp) = ui.allocate_exact_size(vec2(gw, gh) * k, Sense::click_and_drag());
        let paint = ui.painter_at(rect.expand(2.));
        paint.image(c.tex.id(), rect, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE);
        let r = self.recipes.get_mut(&self.sel).unwrap();
        let on = |c: [f64; 4]| Rect::from_min_max(rect.min + vec2(c[0] as f32 * rect.width(), c[1] as f32 * rect.height()), rect.min + vec2(c[2] as f32 * rect.width(), c[3] as f32 * rect.height()));
        // corners first, then an edge, then the inside; of two frames the smaller one
        let hit = |at: Pos2| {
            let corners = BOTH.iter().flat_map(|k| { let q = on(k.cut(r)); [q.left_top(), q.right_top(), q.left_bottom(), q.right_bottom()].into_iter().enumerate().map(move |(i, p)| (p.distance(at), *k, i)) });
            if let Some((_, k, i)) = corners.filter(|x| x.0 < 12.).min_by(|a, b| a.0.total_cmp(&b.0)) {
                return Some((k, i));
            }
            let edge = |k: &Which| on(k.cut(r)).signed_distance_to_pos(at).abs();
            if let Some(k) = BOTH.iter().filter(|k| edge(k) < 6.).min_by(|a, b| edge(a).total_cmp(&edge(b))) {
                return Some((*k, 9));
            }
            BOTH.iter().filter(|k| on(k.cut(r)).contains(at)).min_by(|a, b| on(a.cut(r)).area().total_cmp(&on(b.cut(r)).area())).map(|k| (*k, 9))
        };
        let over = resp.hover_pos().and_then(hit);
        if let Some((_, i)) = self.grip.map(|g| (g.0, g.1)).or(over) {
            ui.ctx().set_cursor_icon(match i { 0 | 3 => egui::CursorIcon::ResizeNwSe, 1 | 2 => egui::CursorIcon::ResizeNeSw, _ => egui::CursorIcon::Grab });
        }
        if resp.drag_started() {
            let from = ui.input(|i| i.pointer.press_origin());
            self.grip = from.and_then(|p| hit(p).map(|(k, i)| (k, i, p, k.cut(r))));
        }
        let (mut moved, mut done) = (false, false);
        if let (Some((k, i, from, was)), Some(at)) = (self.grip, resp.interact_pointer_pos()) {
            let (dx, dy) = (((at.x - from.x) / rect.width()) as f64, ((at.y - from.y) / rect.height()) as f64);
            let new = if i == 9 {
                tabs::inside([was[0] + dx, was[1] + dy, was[2] + dx, was[3] + dy])
            } else {
                // the far corner stays, the shape too
                let (w, h) = (was[2] - was[0], was[3] - was[1]);
                let (right, low) = (i == 1 || i == 3, i >= 2);
                let want = ((w + if right { dx } else { -dx }) / w).max((h + if low { dy } else { -dy }) / h);
                let most = (if right { 1. - was[0] } else { was[2] } / w).min(if low { 1. - was[1] } else { was[3] } / h);
                let z = want.clamp(0.04f64.min(most) / w.max(1e-6), most.max(1e-6)).min(most);
                let (w, h) = (w * z, h * z);
                let (x, y) = (if right { was[0] } else { was[2] - w }, if low { was[1] } else { was[3] - h });
                [x, y, x + w, y + h]
            };
            if k.cut(r) != new {
                *k.cut_mut(r) = new;
                moved = true;
            }
        }
        if resp.drag_stopped() {
            done = self.grip.take().is_some();
        }
        // the wheel makes the frame under the pointer larger or smaller
        if let (Some(at), Some((k, _))) = (resp.hover_pos(), over.filter(|_| self.grip.is_none())) {
            let y = ui.input(|i| i.smooth_scroll_delta().y) as f64;
            if y != 0. {
                let c = k.cut(r);
                let (u, v) = (((at.x - rect.min.x) / rect.width()) as f64, ((at.y - rect.min.y) / rect.height()) as f64);
                let most = (1. / (c[2] - c[0])).min(1. / (c[3] - c[1]));
                let z = (-y / 500.).exp().min(most).max(0.04 / (c[2] - c[0]));
                *k.cut_mut(r) = tabs::inside([u - (u - c[0]) * z, v - (v - c[1]) * z, u + (c[2] - u) * z, v + (c[3] - v) * z]);
                (moved, done) = (true, true);
            }
        }
        for k in BOTH {
            let q = on(k.cut(r));
            let thick = if over.is_some_and(|o| o.0 == k) || self.grip.is_some_and(|g| g.0 == k) { 3. } else { 2. };
            paint.rect_stroke(q, 0., egui::Stroke::new(thick + 2., Color32::from_black_alpha(150)), egui::StrokeKind::Middle);
            paint.rect_stroke(q, 0., egui::Stroke::new(thick, colour(k)), egui::StrokeKind::Middle);
            for c in [q.left_top(), q.right_top(), q.left_bottom(), q.right_bottom()] {
                paint.rect_filled(Rect::from_center_size(c, vec2(9., 9.)), 1., colour(k));
            }
            let (at, al) = if k == Which::Tab { (q.left_top() + vec2(8., 5.), egui::Align2::LEFT_TOP) } else { (q.right_bottom() - vec2(8., 5.), egui::Align2::RIGHT_BOTTOM) };
            let say = if k == Which::Tab { "Tab" } else { "Start button" };
            paint.text(at + vec2(1., 1.), al, say, egui::FontId::proportional(14.), Color32::BLACK);
            paint.text(at, al, say, egui::FontId::proportional(14.), colour(k));
        }
        if moved || done {
            self.changed(if done { 0 } else { 60 });
        }
        done
    }

    fn library(&mut self, ui: &mut Ui, s: &mut Shared) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Paintings").size(16.).color(GOLD));
            if ui.button("Add one").on_hover_text("A picture file from this computer. You can also drop it on the window").clicked() {
                self.add = if self.add.is_some() { None } else { Some(New::default()) };
            }
        });
        let mut taken = None;
        if let Some(n) = &mut self.add {
            ui.group(|ui| {
                for (v, hint) in [(&mut n.file, "Path of the file"), (&mut n.name, "Short name"), (&mut n.work, "Painter, title (year)"), (&mut n.licence, "Licence, e.g. Public domain"), (&mut n.from, "Where it is from (link)")] {
                    ui.add(egui::TextEdit::singleline(v).hint_text(hint).desired_width(f32::INFINITY));
                }
                if ui.button("Take it among the paintings").clicked() {
                    let f = PathBuf::from(n.file.trim().trim_matches('"'));
                    taken = Some(tabs::add_painting(s.d.w.project(), &f, if n.name.trim().is_empty() { f.file_stem().and_then(|x| x.to_str()).unwrap_or("") } else { &n.name }, &n.work, &n.licence, &n.from));
                }
            });
        }
        match taken {
            Some(Ok(x)) => {
                s.ok(format!("{} is among the paintings", x.name));
                self.add = None;
                self.find.clear();
                let r = self.ready.as_mut().unwrap();
                r.shop = Arc::new(r.shop.with(x.clone()));
                self.choose(x.path, s);
            }
            Some(Err(e)) => s.bad(e),
            None => {}
        }
        ui.add(egui::TextEdit::singleline(&mut self.find).hint_text("Find by name or painter").desired_width(f32::INFINITY));
        let shop = self.ready.as_ref().unwrap().shop.clone();
        let find = self.find.to_lowercase();
        let now = self.recipes.get(&self.sel).map(|r| r.painting.clone());
        let mut pick = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for x in shop.sources.iter().filter(|x| format!("{} {}", x.name, x.credit).to_lowercase().contains(&find)) {
                let used: Vec<String> = self.recipes.iter().filter(|r| r.1.painting == x.path).map(|r| cards::title_of(&s.d.w, r.0)).collect();
                let t = self.thumbs.get(&x.path);
                let z = t.and_then(|t| t.as_ref()).map_or(vec2(200., 40.), |t| t.size_vec2());
                let (rect, r) = ui.allocate_exact_size(z, Sense::click());
                if ui.is_rect_visible(rect) {
                    match t {
                        Some(Some(t)) => drop(ui.painter().image(t.id(), rect, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE)),
                        x => drop(ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, if x.is_some() { "cannot be shown" } else { "..." }, egui::FontId::proportional(12.), Color32::from_gray(140))),
                    }
                    let on = now.as_deref() == Some(x.path.as_str());
                    if on || r.hovered() {
                        ui.painter().rect_stroke(rect, 0., egui::Stroke::new(if on { 3. } else { 1.5 }, GOLD), egui::StrokeKind::Outside);
                    }
                }
                if r.on_hover_text(&x.path).clicked() {
                    pick = Some(x.path.clone());
                }
                ui.label(RichText::new(if x.credit.is_empty() { format!("{}: nobody has written down who made it", x.name) } else { x.credit.clone() }).small());
                if !used.is_empty() {
                    ui.label(RichText::new(format!("used by {}", used.join(", "))).small().color(GOLD));
                }
                ui.add_space(6.);
            }
        });
        if let Some(p) = pick.filter(|p| Some(p) != now.as_ref()) {
            self.choose(p, s);
        }
    }

    fn choose(&mut self, path: String, s: &mut Shared) {
        if self.sel.is_empty() {
            return;
        }
        let l = s.d.w.project().bookmark_pictures.clone();
        // the size is in the head of the file; opening the whole painting follows
        match tabs::size_of(&tabs::place(s.d.w.project(), &path)) {
            Ok(z) => {
                let old = self.recipes.get(&self.sel).cloned();
                let mut r = tabs::first(&l, &path, z);
                if let Some(o) = old {
                    (r.light, r.colour) = (o.light, o.colour);
                }
                self.recipes.insert(self.sel.clone(), r);
                (self.new, self.grip, self.bad) = (None, None, None);
                self.due = Some(Instant::now());
                self.keep(s);
            }
            Err(e) => s.bad(e),
        }
    }
}
