//! The page "Bookmark maps": the map of each bookmark as the game will show it, portraits that can be dragged, and whose picture
//! each ruler has. Drawing runs beside the window.
use crate::{Data, GOLD, GREEN, RED, Shared, pages::{Job, head, job, many}};
use eframe::egui;
use egui::{Color32, Rect, RichText, Sense, Ui, pos2, vec2};
use lrt_core::{cards::{self, *}, faces::{self, Face, Picture, Row}, write, *};
use std::{collections::BTreeMap, sync::Arc, time::{Duration, Instant}};

struct Ready {
    atlas: Arc<Atlas>,
    list: Vec<Card>,
    rows: Vec<Row>,
}
/// The map on show, with its picture on the graphics card.
struct Shown {
    d: Drawn,
    diff: Diff,
    base: egui::TextureHandle,
    over: Vec<Option<egui::TextureHandle>>,
}

#[derive(Clone, PartialEq)]
enum Ask {
    Map(String),
    Old(Vec<String>),
    Take,
    Faces,
    StandIn(String, String),
}

#[derive(Default)]
pub struct Marks {
    ready: Option<Ready>,
    ready_job: Job<Ready>,
    /// A bookmark that is only a draft yet.
    draft: Option<Card>,
    sel: String,
    hands: Hands,
    shown: Option<Shown>,
    draw_job: Job<(Drawn, Diff)>,
    /// Redraw from this moment on: the wheel may still be turning.
    due: Option<Instant>,
    state: BTreeMap<String, Result<Diff, String>>,
    all_job: Job<Vec<(String, Result<Diff, String>)>>,
    ask: Option<Ask>,
    write_job: Job<write::Record>,
    pan: egui::Vec2,
    who: Option<usize>,
    plain: bool,
    /// Who could lend a face, worked out when the menu opens.
    lend: Option<(String, Vec<String>)>,
}

fn picture(g: &paint::Rgba) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([g.w, g.h], g.v.as_flattened())
}

/// Draws one map and compares it with the mod's.
fn one(d: &Data, a: &Atlas, c: &Card, h: &Hand) -> Result<(Drawn, Diff), String> {
    let x = cards::draw(&d.w, a, &Day::at(&d.w, c.date), c, h)?;
    let y = cards::compare(d.w.project(), c, &x);
    Ok((x, y))
}

impl Marks {
    /// The mod was read anew.
    pub fn load(&mut self, d: &Data) -> Result<(), String> {
        let (sel, draft) = (std::mem::take(&mut self.sel), self.draft.take());
        *self = Marks { sel, draft, plain: self.plain, ..Default::default() };
        self.hands = cards::load_hands(d.w.project())?;
        Ok(())
    }
    pub fn show_draft(&mut self, c: Card) {
        self.sel = c.key.clone();
        self.draft = Some(c);
        self.shown = None;
        self.draw_job = None;
    }
    fn card(&self, k: &str) -> Option<&Card> {
        self.draft.iter().chain(self.ready.iter().flat_map(|r| &r.list)).find(|c| c.key == k)
    }
    fn keep(&mut self, s: &mut Shared) {
        if let Err(e) = cards::save_hands(s.d.w.project(), &self.hands) {
            s.bad(e);
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        let ctx = ui.ctx().clone();
        if self.ready.is_none() && self.ready_job.is_none() {
            let d = d.clone();
            self.ready_job = job(&ctx, move || {
                let list = cards::list(&d.w);
                Ok(Ready { atlas: Arc::new(Atlas::load(&d.w)?), rows: faces::status(&d.w, &list), list })
            });
        }
        if let Some(r) = self.ready_job.as_ref().and_then(|r| r.try_recv().ok()) {
            match r {
                Ok(r) => {
                    if self.sel.is_empty() || !(r.list.iter().chain(&self.draft).any(|c| c.key == self.sel)) {
                        self.sel = r.list.iter().find(|c| !c.off).map_or(String::new(), |c| c.key.clone());
                    }
                    self.ready = Some(r);
                    self.ready_job = None;
                    self.due = Some(Instant::now());
                }
                // the job stays, so a fault is not tried again every frame; F5 does
                Err(e) => s.bad(e),
            }
        }
        if let Some(r) = self.all_job.as_ref().and_then(|r| r.try_recv().ok()) {
            self.all_job = None;
            match r {
                Ok(v) => {
                    let n = v.iter().filter(|x| x.1.as_ref().is_ok_and(|d| d.old())).count();
                    s.ok(format!("{} compared, {n} out of date", many(v.len(), "map")));
                    self.state = v.into_iter().collect();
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
        self.redraw(&ctx, s);

        head(ui, "Bookmark maps", "Drawn from today's borders. Drag a portrait to place it, turn the wheel to zoom, drag with the right button to move the map. Nothing goes into the mod before you write it.");
        if self.ready.is_none() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading the map");
            });
            return;
        }
        egui::Panel::left("marks").default_size(250.).show(ui, |ui| self.list(ui, s));
        egui::Panel::right("faces").default_size(360.).show(ui, |ui| self.people(ui, s));
        self.canvas(ui, s);
    }

    fn redraw(&mut self, ctx: &egui::Context, s: &mut Shared) {
        if let Some(r) = self.draw_job.as_ref().and_then(|r| r.try_recv().ok()) {
            self.draw_job = None;
            self.pan = Default::default();
            match r {
                // a draft's or an older choice's map may arrive late
                Ok((d, diff)) if d.key == self.sel => {
                    self.state.insert(d.key.clone(), Ok(diff.clone()));
                    let base = ctx.load_texture("bookmark", picture(&d.base), egui::TextureOptions::LINEAR);
                    self.shown = Some(Shown { over: d.over.iter().map(|_| None).collect(), d, diff, base });
                }
                Ok(_) => self.due = Some(Instant::now()),
                Err(e) => {
                    self.shown = None;
                    self.state.insert(self.sel.clone(), Err(e.clone()));
                    s.bad(e);
                }
            }
        }
        let Some(t) = self.due else { return };
        if t > Instant::now() {
            ctx.request_repaint_after(t - Instant::now());
        } else if self.draw_job.is_none() {
            self.due = None;
            let (Some(c), Some(r)) = (self.card(&self.sel).cloned(), &self.ready) else { return };
            let (d, a, h) = (s.d.clone(), r.atlas.clone(), self.hands.get(&c.key).cloned().unwrap_or_default());
            self.draw_job = job(ctx, move || one(&d, &a, &c, &h));
        }
    }

    fn list(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        let w = &d.w;
        let r = self.ready.as_ref().unwrap();
        let kept: Vec<String> = cards::kept(w, &r.list).iter().map(|c| c.key.clone()).collect();
        ui.horizontal(|ui| {
            if ui.add_enabled(self.all_job.is_none(), egui::Button::new("Compare all")).on_hover_text("Draws every map and looks whether borders or rulers differ from the picture in the mod").clicked() {
                let (d, a, h) = (d.clone(), r.atlas.clone(), self.hands.clone());
                let v: Vec<Card> = r.list.iter().filter(|c| kept.contains(&c.key)).cloned().collect();
                self.all_job = job(ui.ctx(), move || {
                    // a few at a time: a drawn map is large
                    Ok(v.chunks(8).flat_map(|v| {
                        let v: Vec<&Card> = v.iter().collect();
                        let x = cards::draw_all(&d.w, &a, &v, &h);
                        v.iter().zip(x).map(|(c, r)| (c.key.clone(), r.map(|x| cards::compare(d.w.project(), c, &x)))).collect::<Vec<_>>()
                    }).collect())
                });
            }
            if self.all_job.is_some() {
                ui.spinner();
            }
            let old: Vec<String> = self.state.iter().filter(|(k, x)| kept.contains(k) && x.as_ref().is_ok_and(|x| x.old())).map(|x| x.0.clone()).collect();
            if !old.is_empty() && ui.button(format!("Write {} out of date", old.len())).clicked() {
                self.ask = Some(Ask::Old(old));
            }
        });
        let r = self.ready.as_ref().unwrap();
        let mut pick = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let mut row = |ui: &mut Ui, c: &Card| {
                let (mark, col, tip) = match self.state.get(&c.key) {
                    None => (false, ui.visuals().weak_text_color(), "not compared yet".into()),
                    Some(Err(e)) => (true, RED, e.clone()),
                    Some(Ok(x)) if x.old() => (true, GOLD, "the map in the mod is out of date".into()),
                    Some(Ok(_)) => (true, GREEN, "the borders are those in the mod".into()),
                };
                ui.horizontal(|ui| {
                    let (dot, r) = ui.allocate_exact_size(vec2(12., 12.), Sense::hover());
                    if mark { ui.painter().circle_filled(dot.center(), 4., col) } else { ui.painter().circle_stroke(dot.center(), 4., egui::Stroke::new(1., col)) };
                    r.on_hover_text(tip);
                    if ui.selectable_label(self.sel == c.key, cards::title_of(w, &c.key)).on_hover_text(format!("{}, {}", c.key, w.project().calendar.label(c.date.0))).clicked() {
                        pick = Some(c.key.clone());
                    }
                });
            };
            if let Some(c) = &self.draft {
                ui.label(RichText::new("Draft").color(GOLD));
                row(ui, c);
            }
            let mut last = Date::default();
            let mut live: Vec<&Card> = r.list.iter().filter(|c| kept.contains(&c.key) && !c.off).collect();
            live.sort_by_key(|c| c.date);
            for c in live {
                if std::mem::replace(&mut last, c.date) != c.date {
                    let n = w.project().starts.iter().find(|s| s.date() == c.date).map_or(c.date.to_string(), |s| s.name.clone());
                    ui.label(RichText::new(n).color(GOLD));
                }
                row(ui, c);
            }
            ui.collapsing("Closed in the mod", |ui| r.list.iter().filter(|c| c.off).for_each(|c| row(ui, c)));
        });
        if let Some(k) = pick {
            self.sel = k;
            self.shown = None;
            self.who = None;
            self.ask = None;
            self.due = Some(Instant::now());
        }
    }

    /// The question before a write, and the write.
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
        let what = match &a {
            Ask::Map(k) => format!("Write the map, {} and their places of {k}", many(self.shown.as_ref().map_or(0, |x| x.over.len()), "realm")),
            Ask::Old(v) => format!("Draw and write {}", many(v.len(), "map")),
            Ask::Take => format!("Take in {}", many(self.ready.as_ref().unwrap().rows.iter().filter(|r| r.waiting).count(), "portrait")),
            Ask::Faces => "Give rulers the face of their picture in play".into(),
            Ask::StandIn(n, f) => format!("Lend {n} the face of {f}"),
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("{what}? Into {}{}.", p.mod_path.file_name().unwrap_or_default().to_string_lossy(), Some(write::branch(p)).filter(|b| !b.is_empty()).map_or(String::new(), |b| format!(", branch {b}")))).strong());
            if ui.button("No").clicked() {
                self.ask = None;
            }
            if ui.button(RichText::new("Yes, write").color(GOLD)).clicked() {
                self.ask = None;
                let d = s.d.clone();
                let r = self.ready.as_ref().unwrap();
                let (atlas, rows, hands, list) = (r.atlas.clone(), r.rows.clone(), self.hands.clone(), r.list.clone());
                // what is on show is what gets written
                let shown = if matches!(a, Ask::Map(_)) { self.shown.take().map(|x| x.d) } else { None };
                self.write_job = job(ui.ctx(), move || match a {
                    Ask::Map(k) => {
                        let c = list.iter().find(|c| c.key == k).ok_or("This is only a draft. Write the bookmark into the mod first.")?;
                        cards::write(&d.w, &[(c, &shown.ok_or("No map is on show.")?)])
                    }
                    Ask::Old(v) => {
                        let c: Vec<&Card> = list.iter().filter(|c| v.contains(&c.key)).collect();
                        let x = cards::draw_all(&d.w, &atlas, &c, &hands).into_iter().collect::<Result<Vec<_>, _>>()?;
                        cards::write(&d.w, &c.into_iter().zip(&x).collect::<Vec<_>>())
                    }
                    Ask::Take => faces::take_in(&d.w, &rows),
                    Ask::Faces => write::put(d.w.project(), faces::faces(&d.w, &rows)?, "faces of the bookmark pictures in play"),
                    Ask::StandIn(n, f) => faces::stand_in(&d.w, rows.iter().find(|r| r.name == n).ok_or("This ruler is gone.")?, &f),
                });
            }
        });
    }

    fn canvas(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        let w = &d.w;
        let l = &w.project().bookmark_maps;
        let is_draft = self.ready.as_ref().is_some_and(|r| !r.list.iter().any(|c| c.key == self.sel));
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(cards::title_of(w, &self.sel)).size(17.).color(GOLD));
            let by_hand = self.hands.contains_key(&self.sel);
            let ok = self.shown.is_some() && self.write_job.is_none() && self.draw_job.is_none() && self.due.is_none();
            if is_draft {
                ui.label(RichText::new("A draft: its map can be written once the bookmark is in the mod.").weak());
            } else if ui.add_enabled(ok, egui::Button::new("Write this map")).clicked() {
                self.ask = Some(Ask::Map(self.sel.clone()));
            }
            if ui.add_enabled(by_hand && ok, egui::Button::new("Let the toolkit choose again")).on_hover_text("Forgets the places and the piece of map set by hand for this bookmark").clicked() {
                self.hands.remove(&self.sel);
                self.keep(s);
                self.due = Some(Instant::now());
            }
            ui.checkbox(&mut self.plain, "Map alone");
            if self.draw_job.is_some() || self.due.is_some() {
                ui.spinner();
            }
        });
        self.asking(ui, s);
        let free = ui.available_size();
        let k = (free.x / W as f32).min((free.y - 48.) / H as f32).max(0.1);
        let (rect, resp) = ui.allocate_exact_size(vec2(W as f32 * k, H as f32 * k), Sense::click_and_drag());
        let paint = ui.painter_at(rect);
        paint.rect_filled(rect, 0., Color32::from_rgb(20, 20, 22));
        let Some(x) = &mut self.shown else {
            if let Some(Err(e)) = self.state.get(&self.sel) {
                paint.text(rect.center(), egui::Align2::CENTER_CENTER, e, egui::FontId::proportional(15.), RED);
            }
            return;
        };
        let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
        let to = |x: f32, y: f32| rect.min + vec2(x, y) * k;
        paint.image(x.base.id(), rect.translate(self.pan), uv, Color32::WHITE);

        // the piece of map: wheel and right button
        let mut c = x.d.crop;
        let mut moved = false;
        if resp.dragged_by(egui::PointerButton::Secondary) {
            self.pan += resp.drag_delta();
        }
        if resp.drag_stopped_by(egui::PointerButton::Secondary) && self.pan != vec2(0., 0.) {
            let f = (c[2] - c[0]) / rect.width() as f64;
            let (dx, dy) = (self.pan.x as f64 * f, self.pan.y as f64 * f);
            c = [c[0] - dx, c[1] - dy, c[2] - dx, c[3] - dy];
            moved = true;
        }
        if let Some(at) = resp.hover_pos() {
            let z = (-ui.input(|i| i.smooth_scroll_delta().y) as f64 / 500.).exp();
            if z != 1. {
                let (u, v) = (((at.x - rect.min.x) / rect.width()) as f64, ((at.y - rect.min.y) / rect.height()) as f64);
                let wide = ((c[2] - c[0]) * z).clamp(300., self.ready.as_ref().unwrap().atlas.id.w as f64);
                let (px, py) = (c[0] + u * (c[2] - c[0]), c[1] + v * (c[3] - c[1]));
                let high = wide * H as f64 / W as f64;
                c = [px - u * wide, py - v * high, px + (1. - u) * wide, py + (1. - v) * high];
                moved = true;
            }
        }
        if moved {
            c[1] = c[1].max(0.);
            x.d.crop = c;
            self.hands.entry(self.sel.clone()).or_default().crop = Some(c);
            self.due = Some(Instant::now() + Duration::from_millis(300));
            ui.ctx().request_repaint_after(Duration::from_millis(310));
        }

        // what the screen's own panels cover
        if !self.plain {
            let dark = Color32::from_black_alpha(130);
            for (a, b, c, e) in [(0., 0., l.left as f32 - 20., H as f32), (l.left as f32 - 20., 0., W as f32, l.top as f32 - 75.), (W as f32 - l.right as f32, l.top as f32 - 75., W as f32, H as f32)] {
                paint.rect_filled(Rect::from_min_max(to(a, b), to(c, e)), 0., dark);
            }
        }

        let q = l.scale as f32;
        let (mut hover, mut drop, mut pressed) = (None, false, None);
        for (i, t) in x.d.spots.iter_mut().enumerate() {
            let at = |t: &Spot, a: f32, b: f32| to(t.at[0] as f32 + a * q, t.at[1] as f32 + b * q);
            let whole = Rect::from_min_max(at(t, 20., 15.), at(t, 250., 262.)).expand(2.);
            let r = ui.interact(whole, ui.id().with(("portrait", &self.sel, i)), Sense::click_and_drag());
            if r.dragged_by(egui::PointerButton::Primary) {
                let m = r.drag_delta() / k;
                // whole points of the screen, without losing the rest of a slow drag
                let id = r.id.with("rest");
                let rest: egui::Vec2 = ui.data(|d| d.get_temp::<egui::Vec2>(id)).unwrap_or_default() + m;
                let step = vec2(rest.x.trunc(), rest.y.trunc());
                ui.data_mut(|d| d.insert_temp(id, rest - step));
                t.at = [(t.at[0] + step.x as i32).clamp(0, W as i32 - 200), (t.at[1] + step.y as i32).clamp(0, H as i32 - 200)];
                pressed = Some(i);
            }
            drop |= r.drag_stopped();
            if r.clicked() {
                pressed = Some(i);
            }
            if r.hovered() || r.dragged() {
                hover = Some(i);
            }
        }
        if pressed.is_some() {
            self.who = pressed;
        }
        let light = hover.or(self.who);
        if let Some(i) = light.filter(|i| *i < x.over.len()) {
            let t = x.over[i].get_or_insert_with(|| ui.ctx().load_texture("realm", picture(&x.d.over[i]), egui::TextureOptions::LINEAR));
            paint.image(t.id(), rect.translate(self.pan), uv, Color32::WHITE);
        }
        if !self.plain {
            let rows = &self.ready.as_ref().unwrap().rows;
            for (i, t) in x.d.spots.iter().enumerate() {
                let at = |a: f32, b: f32| to(t.at[0] as f32 + a * q, t.at[1] as f32 + b * q);
                let col = Color32::from_rgb(t.colour[0], t.colour[1], t.colour[2]);
                paint.line_segment([at(130., 110.), to(t.seat[0], t.seat[1])], egui::Stroke::new(1.5, col));
                let (mid, r) = (at(130., 105.), 88. * q * k);
                paint.circle(mid, r, Color32::from_rgb(46, 41, 37), egui::Stroke::new(if light == Some(i) { 3.5 } else { 2. }, col));
                let (say, c) = rows.iter().find(|r| r.name == t.name).map_or(("draft", GOLD), |r| (r.picture.say(), if r.picture == Picture::Own { GREEN } else if r.picture == Picture::StandIn { GOLD } else { RED }));
                paint.text(mid, egui::Align2::CENTER_CENTER, say, egui::FontId::proportional(11.), c);
                let plate = Rect::from_min_max(to(t.at[0] as f32, t.at[1] as f32 + 190. * q), to(t.at[0] as f32 + t.wide - 10., t.at[1] as f32 + 262. * q));
                paint.rect_filled(plate, 2., Color32::from_rgba_unmultiplied(28, 24, 20, 225));
                let n = w.text(&t.name).unwrap_or_else(|| w.person_name(&t.person));
                paint.with_clip_rect(plate).text(plate.center(), egui::Align2::CENTER_CENTER, n, egui::FontId::proportional((22. * k).max(9.)), Color32::WHITE);
            }
        }
        if drop {
            // all of them stay where they are seen, so that the others do not jump at the next drawing
            let h = self.hands.entry(self.sel.clone()).or_default();
            for t in &mut x.d.spots {
                t.by_hand = true;
                h.at.insert(t.name.clone(), t.at);
            }
            let c = self.draft.iter().chain(self.ready.iter().flat_map(|r| &r.list)).find(|c| c.key == self.sel);
            if let Some(c) = c {
                x.diff.moved = cards::places(w.project(), c, &x.d);
            }
        }
        if resp.clicked() {
            self.who = None;
        }
        let say = if x.diff.ground.is_none() {
            "The mod has no map for it yet.".to_string()
        } else {
            let b: Vec<&str> = x.diff.shapes.iter().filter(|y| y.1.is_none_or(|v| v > 0.01)).map(|y| y.0.trim_start_matches("bookmark_")).collect();
            let b = if b.is_empty() { "The borders are those in the mod".into() } else { format!("Borders differ from the mod: {}", b.join(", ")) };
            format!("{b}. {} elsewhere than in the mod.", many(x.diff.moved.len(), "portrait"))
        };
        ui.label(RichText::new(say).weak());
        x.d.notes.iter().for_each(|n| drop_label(ui, n));
        let save = drop || (moved && self.due.is_some());
        if save {
            self.keep(s);
        }
    }

    fn people(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        let w = &d.w;
        let r = self.ready.as_ref().unwrap();
        let live = || r.rows.iter().filter(|r| !r.off);
        let n = |f: &dyn Fn(&Row) -> bool| live().filter(|r| f(r)).count();
        ui.label(RichText::new("Portraits").size(16.).color(GOLD));
        ui.label(format!("{} rulers on live cards: {} with their own picture, {} stand-ins, {} without a fitting one.", live().count(), n(&|r| r.picture == Picture::Own), n(&|r| r.picture == Picture::StandIn), n(&|r| r.picture < Picture::StandIn)));
        ui.label(RichText::new("Only the game can draw a face. In its console: dump_bookmark_portraits, with the start open whose rulers you want. Then read the mod again (F5) and take them in here.").weak());
        let (waiting, faceless) = (r.rows.iter().filter(|r| r.waiting).count(), r.rows.iter().filter(|r| r.picture == Picture::Own && r.face == Face::Random).count());
        let mut ask = None;
        ui.horizontal(|ui| {
            if ui.add_enabled(waiting > 0, egui::Button::new(format!("Take in {waiting} from the game"))).clicked() {
                ask = Some(Ask::Take);
            }
            if ui.add_enabled(faceless > 0, egui::Button::new(format!("Same face in play for {faceless}"))).on_hover_text("Rulers with a picture of their own who get a random face in the game").clicked() {
                ask = Some(Ask::Faces);
            }
        });
        ui.separator();
        let card = self.draft.iter().chain(&r.list).find(|c| c.key == self.sel);
        let spots = self.shown.as_ref().map(|x| &x.d.spots);
        let mut who = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for c in card.into_iter().flat_map(|c| &c.rulers) {
                let spot = spots.and_then(|v| v.iter().position(|x| x.name == c.name));
                let g = ui.group(|ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let t = RichText::new(w.text(&c.name).unwrap_or_else(|| w.person_name(&c.person))).strong();
                        if ui.selectable_label(spot.is_some() && self.who == spot, t).on_hover_text(format!("{}\n{}", c.name, c.person)).clicked() {
                            who = spot;
                        }
                        if c.beside {
                            ui.label(RichText::new("beside").weak());
                        }
                    });
                    if let Some(x) = spot.and_then(|i| spots.map(|v| &v[i])) {
                        ui.label(format!("{}, at {} {}{}", if x.counties == 0 { "no land".into() } else if x.counties == 1 { "1 county".into() } else { format!("{} counties", x.counties) }, x.at[0], x.at[1], if x.by_hand { ", by hand" } else { "" }));
                    }
                    let Some(row) = r.rows.iter().find(|r| r.name == c.name) else { return };
                    ui.horizontal(|ui| {
                        let col = if row.picture == Picture::Own { GREEN } else if row.picture == Picture::StandIn { GOLD } else { RED };
                        ui.colored_label(col, row.picture.say()).on_hover_text(if row.why.is_empty() { "The picture on the card" } else { &row.why });
                        ui.label(RichText::new(row.face.say()).weak()).on_hover_text("The face this character has in the game itself");
                        if row.waiting {
                            ui.colored_label(GREEN, "a dump is waiting");
                        }
                    });
                    if row.picture != Picture::Own {
                        ui.menu_button("Lend a face", |ui| {
                            ui.label(RichText::new("Same sex. Rulers on cards first, then pictures no card uses").weak());
                            if self.lend.as_ref().is_none_or(|x| x.0 != row.name) {
                                self.lend = Some((row.name.clone(), faces::lenders(w, &r.rows, row)));
                            }
                            egui::ScrollArea::vertical().max_height(360.).show(ui, |ui| {
                                for x in &self.lend.as_ref().unwrap().1 {
                                    if ui.button(w.name(x)).on_hover_text(x).clicked() {
                                        ask = Some(Ask::StandIn(row.name.clone(), x.clone()));
                                        ui.close();
                                    }
                                }
                            });
                        });
                    }
                });
                if g.response.hovered() && spot.is_some() {
                    who = who.or(spot);
                }
            }
        });
        if who.is_some() {
            self.who = who;
        }
        if ask.is_some() {
            self.ask = ask;
        }
    }
}

fn drop_label(ui: &mut Ui, n: &str) {
    ui.colored_label(GOLD, format!("Look at: {n}"));
}
