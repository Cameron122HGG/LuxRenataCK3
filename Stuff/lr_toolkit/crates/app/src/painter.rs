//! The page "Paint provinces": the province map point for point, the tools, and what writing the result would change.
//! The rules live in lrt_core::land.
use crate::{GOLD, GREEN, RED, Shared, gpu, map::hash_color, pages::{Job, edit, head, job, many}};
use eframe::{egui, egui_wgpu};
use egui::{Color32, Key, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2, vec2};
use lrt_core::{land::{self, Area, Draft, Kind, Land, Made, Note, Over, Plan}, setdraft::slug, write};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Copy, PartialEq, Default)]
enum Tool {
    #[default]
    Choose,
    Brush,
    Fill,
    Cut,
    Outline,
}
const TOOLS: [(Tool, &str, Key, &str); 5] = [
    (Tool::Choose, "Look", Key::V, "Drag moves the map, a click chooses the province"),
    (Tool::Brush, "Brush", Key::B, "Gives land to the chosen province. [ and ] change the size"),
    (Tool::Fill, "Fill", Key::F, "Gives the whole connected piece to the chosen province"),
    (Tool::Cut, "Cut", Key::C, "Draw a line across a province: the smaller side comes off"),
    (Tool::Outline, "Outline", Key::O, "Draw round a piece of land"),
];
#[derive(Clone, Copy, PartialEq, Default)]
enum Shade {
    #[default]
    Baronies,
    Counties,
    Duchies,
    Terrain,
}
#[derive(Clone, Copy, PartialEq, Default)]
enum From {
    #[default]
    Land,
    Province,
    County,
    All,
}
const FROM: [(From, &str); 4] = [(From::Land, "any land"), (From::Province, "only the province I start in"), (From::County, "only the county I start in"), (From::All, "water and wasteland too")];

/// What a button asked for.
enum Do {
    Undo,
    Redo,
    Tidy,
    Reset,
    Unmake(u16),
    Edit(u16, Made),
    Open(PathBuf),
    Take(PathBuf),
    Write,
}

/// A plan, with the lines of every text file it changes.
type Seen = (Plan, Vec<(String, bool, Vec<(char, usize, String)>)>);

/// Kept after every step, so that nothing is lost with the window.
const LAST: &str = "last_session";

#[derive(Default)]
pub struct Painter {
    pub srgb: bool,
    land: Option<Arc<Land>>,
    load: Job<(Land, Vec<String>)>,
    /// The whole picture has to go to the graphics card.
    fresh: bool,
    patches: gpu::Patches,
    table: Option<gpu::Table>,
    fail: Option<String>,
    centre: Vec2,
    zoom: f32,
    tool: Tool,
    shade: Shade,
    shown: Option<(Shade, lrt_core::Date)>,
    from: From,
    size: f32,
    /// Cut and outline make a new barony; else the land goes to the chosen province.
    anew: bool,
    to: Option<u16>,
    over: Option<Over>,
    last: Option<(f32, f32)>,
    line: Vec<(f32, f32)>,
    notes: Vec<Note>,
    touched: usize,
    /// Something changed that the checks have not seen.
    stale: bool,
    old: bool,
    drop_roads: bool,
    name: String,
    file: String,
    find: String,
    keep: Option<Draft>,
    drafts: Vec<(String, PathBuf)>,
    plan: Job<Seen>,
    planned: Option<Seen>,
    sure: bool,
    todo: Vec<Do>,
    ctx: Option<egui::Context>,
    write: Job<write::Record>,
}

impl Painter {
    /// The mod was read anew. What is painted is laid on the new map.
    pub fn load(&mut self) {
        if let Some(l) = self.land.take() {
            self.keep = Some(l.draft(&self.name)).filter(|d| !d.runs.is_empty());
        }
        self.load = None;
        self.fail = None;
        self.planned = None;
        self.sure = false;
    }
    pub fn upload(&mut self, rs: &egui_wgpu::RenderState) {
        if let (true, Some(l)) = (self.fresh, &self.land) {
            self.fresh = false;
            self.patches.lock().unwrap().clear();
            if let Err(e) = gpu::upload(rs, gpu::PROVINCES, (l.w, l.h), &l.px, l.provs.len() + 1) {
                self.fail = Some(e);
            }
            self.shown = None;
        }
    }
    fn patch(&self, a: Option<Area>, old: bool) {
        if let (Some([x0, y0, x1, y1]), Some(l)) = (a, &self.land) {
            let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
            let of = if old { &l.base } else { &l.px };
            let v = (y0..=y1).flat_map(|y| { let s = y as usize * l.w + x0 as usize; of[s..s + w as usize].iter().copied() }).collect();
            self.patches.lock().unwrap().push(gpu::Patch([x0, y0, w, h], v));
        }
    }
    /// Changes the land, unless a preview is reading it.
    fn change(&mut self, s: &mut Shared, f: impl FnOnce(&mut Land) -> Result<Option<Area>, String>) {
        let Some(l) = self.land.as_mut().and_then(Arc::get_mut) else { return s.bad("The preview is still being worked out.") };
        match f(l) {
            Ok(a) => self.patch(a, false),
            Err(e) => s.bad(e),
        }
        self.planned = None;
        self.sure = false;
    }
    fn closed(&mut self, s: &Shared) {
        self.stale = true;
        self.shown = None;
        if let Some(l) = &self.land {
            let _ = land::save(s.d.w.project(), &Draft { drop_roads: self.drop_roads, ..l.draft(LAST) });
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, s: &mut Shared) {
        let ctx = ui.ctx().clone();
        self.ctx = Some(ctx.clone());
        if self.land.is_none() && self.load.is_none() && self.fail.is_none() {
            let (d, keep) = (s.d.clone(), self.keep.take());
            self.drafts = land::drafts(d.w.project());
            if self.size == 0. {
                (self.size, self.anew, self.zoom, self.centre) = (6., true, 0.25, vec2(2900., 1450.));
            }
            self.load = job(&ctx, move || {
                let mut l = Land::load(&d.w)?;
                let said = keep.map_or(Ok(vec![]), |k| l.open(&k))?;
                Ok((l, said))
            });
        }
        if let Some(r) = self.load.as_ref().and_then(|r| r.try_recv().ok()) {
            self.load = None;
            match r {
                Ok((l, said)) => {
                    self.land = Some(Arc::new(l));
                    (self.fresh, self.stale) = (true, true);
                    if let Some(x) = said.into_iter().next() {
                        s.bad(x);
                    }
                    ctx.request_repaint();
                }
                Err(e) => self.fail = Some(e),
            }
        }
        if let Some(r) = self.plan.as_ref().and_then(|r| r.try_recv().ok()) {
            self.plan = None;
            match r {
                Ok(p) => self.planned = Some(p),
                Err(e) => s.bad(e),
            }
        }
        if let Some(r) = self.write.as_ref().and_then(|r| r.try_recv().ok()) {
            self.write = None;
            match r {
                Ok(r) => {
                    s.ok(format!("{} written. Backup: {}. It can be undone under 'Changes to write'.", many(r.files.len(), "file"), r.folder.display()));
                    // the mod has it now
                    self.land = None;
                    self.keep = None;
                    self.name.clear();
                    let _ = std::fs::remove_file(s.d.w.project().home.join(format!("drafts/provinces/{LAST}.json")));
                    s.reload = true;
                }
                Err(e) => s.bad(e),
            }
        }
        let Some(land) = self.land.clone() else {
            head(ui, "Paint provinces", "");
            match &self.fail {
                Some(e) => drop(ui.colored_label(RED, e)),
                None => drop(ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Reading the province map");
                })),
            }
            return;
        };
        if self.stale && self.over.is_none() {
            self.stale = false;
            self.notes = land.check(&s.d.w, self.drop_roads);
            self.touched = land.touched().len();
        }
        drop(land);
        self.keys(ui, s);
        egui::Panel::left("painter").default_size(372.).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.side(ui, s));
        });
        self.run(s);
        if self.land.is_some() {
            self.color(s);
            self.canvas(ui, s);
        }
    }

    fn keys(&mut self, ui: &Ui, s: &mut Shared) {
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let hit = |k: Key| ui.input(|i| i.key_pressed(k) && !i.modifiers.command);
        if let Some(t) = TOOLS.iter().find(|t| hit(t.2)) {
            self.tool = t.0;
        }
        if hit(Key::OpenBracket) {
            self.size = (self.size / 1.25).max(0.5);
        }
        if hit(Key::CloseBracket) {
            self.size = (self.size * 1.25).min(80.);
        }
        let (z, y) = ui.input(|i| (i.modifiers.command && i.key_pressed(Key::Z), i.modifiers.command && i.key_pressed(Key::Y)));
        if z || y {
            self.back(s, z);
        }
    }
    fn back(&mut self, s: &mut Shared, undo: bool) {
        self.change(s, |l| Ok(if undo { l.undo() } else { l.redo() }));
        if self.to.is_some_and(|t| self.land.as_ref().is_some_and(|l| !l.provs[t as usize].used)) {
            self.to = None;
        }
        self.closed(s);
    }

    fn side(&mut self, ui: &mut Ui, s: &mut Shared) {
        head(ui, "Paint provinces", "Nothing goes into the mod before the last button.");
        let Some(l) = self.land.clone() else { return };
        ui.horizontal(|ui| {
            for (t, n, k, about) in TOOLS {
                ui.selectable_value(&mut self.tool, t, n).on_hover_text(format!("{about} ({})", k.name()));
            }
        });
        match self.tool {
            Tool::Brush => drop(ui.add(egui::Slider::new(&mut self.size, 0.5..=80.).logarithmic(true).text("size"))),
            Tool::Cut | Tool::Outline => {
                ui.radio_value(&mut self.anew, true, "makes a new barony");
                ui.radio_value(&mut self.anew, false, "goes to the chosen province");
            }
            _ => drop(ui.label(RichText::new("Right click chooses a province with any tool.").weak())),
        }
        if !matches!(self.tool, Tool::Choose | Tool::Cut) {
            ui.horizontal(|ui| {
                ui.label("Takes from");
                let n = FROM.iter().find(|f| f.0 == self.from).unwrap().1;
                egui::ComboBox::from_id_salt("from").width(210.).selected_text(n).show_ui(ui, |ui| FROM.iter().for_each(|f| drop(ui.selectable_value(&mut self.from, f.0, f.1))));
            });
        }
        ui.horizontal(|ui| {
            ui.label("Colours");
            for (m, n) in [(Shade::Baronies, "Baronies"), (Shade::Counties, "Counties"), (Shade::Duchies, "Duchies"), (Shade::Terrain, "Terrain")] {
                ui.selectable_value(&mut self.shade, m, n);
            }
        });
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.find).hint_text("Find a barony or a number").desired_width(200.));
            if ui.button("Go").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) {
                let q = self.find.trim().to_lowercase();
                let hits = |f: &dyn Fn(&str) -> bool| (1..l.provs.len() as u16).find(|i| l.stat[*i as usize].n > 0 && (i.to_string() == q || f(&l.name(&s.d.w, *i).to_lowercase()) || l.provs[*i as usize].barony.is_some_and(|b| s.d.w.titles[b as usize].key == q)));
                match (!q.is_empty()).then(|| hits(&|n| n == q).or_else(|| hits(&|n| n.contains(&q)))).flatten() {
                    Some(i) => {
                        self.to = Some(i);
                        let c = l.stat[i as usize].centre();
                        (self.centre, self.zoom) = (vec2(c.0, c.1), self.zoom.max(5.));
                    }
                    None => s.bad("Nothing on the map has that name or number."),
                }
            }
        });
        ui.separator();
        self.chosen(ui, s, &l);
        ui.separator();
        let busy = self.plan.is_some() || self.write.is_some();
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(!busy && l.can_undo().is_some(), egui::Button::new("Undo")).on_hover_text(l.can_undo().unwrap_or("")).clicked() {
                self.todo.push(Do::Undo);
            }
            if ui.add_enabled(!busy && l.can_redo().is_some(), egui::Button::new("Redo")).on_hover_text(l.can_redo().unwrap_or("")).clicked() {
                self.todo.push(Do::Redo);
            }
            if ui.add_enabled(!busy && self.touched > 0, egui::Button::new("Tidy up")).on_hover_text("Gives loose crumbs the brush left to the land round them").clicked() {
                self.todo.push(Do::Tidy);
            }
            if ui.add_enabled(self.touched > 0, egui::Button::selectable(self.old, "As it was")).on_hover_text("Shows the map without the changes").clicked() {
                self.old = !self.old;
                self.patch(l.changed(), self.old);
            }
            ui.menu_button("Start again", |ui| {
                if ui.button("Throw away all that is painted").clicked() {
                    self.todo.push(Do::Reset);
                    ui.close();
                }
            });
        });
        self.made(ui, s, &l);
        self.list(ui);
        self.files(ui, s, &l);
        self.finish(ui, s, &l, busy);
    }

    fn chosen(&mut self, ui: &mut Ui, s: &Shared, l: &Land) {
        let w = &s.d.w;
        let Some(i) = self.to else {
            ui.label(RichText::new("No province chosen. Right click one: it takes the land you paint.").weak());
            return;
        };
        let (p, n) = (&l.provs[i as usize], l.stat[i as usize].n);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(16., 16.), Sense::hover());
            ui.painter().rect_filled(r, 3., Color32::from_rgb(p.color[0], p.color[1], p.color[2]));
            ui.label(RichText::new(l.name(w, i)).size(17.).color(GOLD));
        });
        let c = l.county(w, i).map_or(String::new(), |c| format!(" in {}", w.name(&w.titles[c as usize].key)));
        let b = p.barony.map_or(l.made.get(&i).map_or(String::new(), |m| m.key.clone()), |b| w.titles[b as usize].key.clone());
        ui.label(format!("{}{c}. {}", if p.kind == Kind::Land { l.terrain(i).to_string() } else { p.kind.name().into() }, many(n as usize, "point")));
        let was = l.stat0[i as usize].n;
        if was != n {
            ui.label(RichText::new(format!("The mod has {was}")).weak());
        }
        ui.label(RichText::new(format!("number {i}   {b}")).weak().small());
    }

    fn made(&mut self, ui: &mut Ui, s: &Shared, l: &Land) {
        if l.made.is_empty() {
            return;
        }
        let w = &s.d.w;
        ui.separator();
        ui.label(RichText::new("New baronies").color(GOLD));
        for (i, old) in &l.made {
            let mut m = old.clone();
            egui::CollapsingHeader::new(RichText::new(format!("{}  ({i})", l.name(w, *i))).strong()).id_salt(("made", i)).default_open(true).show(ui, |ui| {
                egui::Grid::new(("grid", i)).num_columns(2).show(ui, |ui| {
                    let own = m.key.is_empty() || m.key == format!("b_{}", slug(&m.name));
                    if edit(ui, "Name", &mut m.name, 200.).changed() && own {
                        m.key = if slug(&m.name).is_empty() { String::new() } else { format!("b_{}", slug(&m.name)) };
                    }
                    ui.end_row();
                    edit(ui, "Key", &mut m.key, 200.);
                    ui.end_row();
                    ui.label("County");
                    // its own county and those it touches
                    let mut near: Vec<u32> = l.neighbours(*i).into_iter().chain([m.from]).filter_map(|n| l.provs[n as usize].county).collect();
                    near.sort();
                    near.dedup();
                    egui::ComboBox::from_id_salt(("county", i)).width(200.).selected_text(w.name(&m.county)).show_ui(ui, |ui| near.iter().for_each(|c| { let k = &w.titles[*c as usize].key; ui.selectable_value(&mut m.county, k.clone(), w.name(k)); }));
                    ui.end_row();
                    ui.label("Terrain");
                    let mut all: Vec<&str> = l.provs.iter().filter(|p| p.kind == Kind::Land).map(|p| p.terrain.as_str()).filter(|t| !t.is_empty()).collect();
                    all.sort();
                    all.dedup();
                    egui::ComboBox::from_id_salt(("terrain", i)).width(200.).selected_text(&m.terrain).show_ui(ui, |ui| all.iter().for_each(|t| drop(ui.selectable_value(&mut m.terrain, t.to_string(), *t))));
                    ui.end_row();
                    ui.label("Holding");
                    egui::ComboBox::from_id_salt(("holding", i)).width(200.).selected_text(m.holding.replace('_', " ")).show_ui(ui, |ui| land::HOLDINGS.iter().for_each(|h| drop(ui.selectable_value(&mut m.holding, h.to_string(), h.replace('_', " ")))));
                    ui.end_row();
                });
                ui.horizontal(|ui| {
                    if ui.small_button("Paint with it").clicked() {
                        self.to = Some(*i);
                        self.tool = Tool::Brush;
                    }
                    if ui.small_button("Show").clicked() {
                        let c = l.stat[*i as usize].centre();
                        (self.centre, self.zoom) = (vec2(c.0, c.1), self.zoom.max(4.));
                    }
                    if ui.small_button("Take it back").on_hover_text("Its land goes back to what it was. The steps before this can no longer be undone one by one.").clicked() {
                        self.todo.push(Do::Unmake(*i));
                    }
                });
            });
            if m != *old {
                self.todo.push(Do::Edit(*i, m));
            }
        }
    }

    fn list(&mut self, ui: &mut Ui) {
        ui.separator();
        if self.touched == 0 {
            ui.label(RichText::new("Nothing painted yet").weak());
            return;
        }
        let stops = self.notes.iter().filter(|n| n.stop).count();
        ui.colored_label(if stops == 0 { GREEN } else { RED }, format!("{} changed, {} still to do", many(self.touched, "province"), many(stops, "thing")));
        let mut go = None;
        for n in self.notes.iter().take(40) {
            ui.horizontal_wrapped(|ui| {
                if let Some(a) = n.at {
                    if ui.link("Show").clicked() {
                        go = Some(a);
                    }
                }
                ui.colored_label(if n.stop { RED } else { GOLD }, &n.text);
            });
        }
        if let Some(a) = go {
            (self.centre, self.zoom) = (vec2(a.0 as f32, a.1 as f32), self.zoom.max(6.));
        }
    }

    fn files(&mut self, ui: &mut Ui, s: &mut Shared, l: &Arc<Land>) {
        ui.separator();
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.name).hint_text("Name of this work").desired_width(170.));
            if ui.add_enabled(self.touched > 0 && !self.name.trim().is_empty(), egui::Button::new("Save")).clicked() {
                match land::save(s.d.w.project(), &Draft { drop_roads: self.drop_roads, ..l.draft(self.name.trim()) }) {
                    Ok(f) => s.ok(format!("Saved to {}", f.display())),
                    Err(e) => s.bad(e),
                }
                self.drafts = land::drafts(s.d.w.project());
            }
            ui.menu_button("Open", |ui| {
                if self.drafts.is_empty() {
                    ui.label(RichText::new("Nothing saved yet").weak());
                }
                for (n, f) in &self.drafts {
                    if ui.button(if n == LAST { "What I painted last".into() } else { n.clone() }).clicked() {
                        self.todo.push(Do::Open(f.clone()));
                        ui.close();
                    }
                }
            });
        });
        ui.collapsing("Painted in Photoshop", |ui| {
            ui.label("Take in a whole province map, or a layer with only the changes, saved as PNG without smoothing. Land in a new colour becomes a new barony.");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.file).hint_text("Path of the picture").desired_width(230.));
                if ui.button("Take in").clicked() {
                    self.todo.push(Do::Take(PathBuf::from(self.file.trim().trim_matches('"'))));
                }
            });
            if ui.add_enabled(self.touched > 0, egui::Button::new("Save my changes as a layer")).on_hover_text("To lay over provinces.psd, which the toolkit does not change").clicked() {
                let f = s.d.w.project().home.join("drafts/provinces").join(format!("{}_layer.png", if self.name.trim().is_empty() { "provinces" } else { self.name.trim() }));
                match l.layer(&f) {
                    Ok(()) => s.ok(format!("Saved to {}", f.display())),
                    Err(e) => s.bad(e),
                }
            }
        });
    }

    fn finish(&mut self, ui: &mut Ui, s: &mut Shared, l: &Arc<Land>, busy: bool) {
        ui.separator();
        if ui.checkbox(&mut self.drop_roads, "Take out roads that no longer join").changed() {
            (self.stale, self.planned, self.sure) = (true, None, false);
        }
        let stops = self.notes.iter().any(|n| n.stop);
        if ui.add_enabled(!busy && self.touched > 0 && !stops, egui::Button::new(RichText::new("See what it changes").strong())).clicked() {
            let (d, l, drop_roads) = (s.d.clone(), l.clone(), self.drop_roads);
            (self.planned, self.sure) = (None, false);
            self.plan = job(ui.ctx(), move || {
                let p = l.plan(&d.w, drop_roads)?;
                let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
                let v = p.files.iter().map(|f| (f.path.clone(), f.before.is_none(), if f.path.ends_with(".png") { vec![] } else { write::diff(&f.before.as_deref().map(text).unwrap_or_default(), &text(&f.after)) })).collect();
                Ok((p, v))
            });
        }
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(if self.write.is_some() { "Writing" } else { "Working it out" });
            });
        }
        let Some((p, v)) = &self.planned else { return };
        p.stops.iter().for_each(|x| drop(ui.colored_label(RED, format!("Stops it: {x}"))));
        p.notes.iter().for_each(|x| drop(ui.label(x)));
        let bad = p.new_faults.iter().filter(|i| i.level != "info").count();
        ui.colored_label(if bad > 0 { GOLD } else { GREEN }, many(bad, "new fault"));
        p.new_faults.iter().filter(|i| i.level != "info").take(20).for_each(|i| drop(ui.label(format!("    {} {}", i.key, i.text))));
        if p.stops.is_empty() && !p.files.is_empty() && !busy {
            let pr = s.d.w.project();
            if self.sure {
                let b = Some(write::branch(pr)).filter(|b| !b.is_empty()).map_or(String::new(), |b| format!(", branch {b}"));
                ui.label(RichText::new(format!("Write {} into {}{b}?", many(p.files.len(), "file"), pr.mod_path.file_name().unwrap_or_default().to_string_lossy())).strong());
                ui.horizontal(|ui| {
                    if ui.button("No").clicked() {
                        self.sure = false;
                    }
                    if ui.button(RichText::new("Yes, write").color(GOLD)).clicked() {
                        self.todo.push(Do::Write);
                    }
                });
            } else if ui.button(RichText::new("Write to the mod").strong()).clicked() {
                self.sure = true;
            }
        }
        for (f, new, d) in v {
            let n = |c: char| d.iter().filter(|l| l.0 == c).count();
            let t = if d.is_empty() { format!("{f}  (picture)") } else { format!("{f}  +{} -{}{}", n('+'), n('-'), if *new { ", new" } else { "" }) };
            ui.collapsing(t, |ui| {
                for (c, l, t) in d.iter().take(200) {
                    let col = match c { '+' => GREEN, '-' => RED, _ => ui.visuals().weak_text_color() };
                    ui.label(RichText::new(format!("{l:>6} {c} {}", t.replace('\t', "  "))).monospace().size(11.).color(col));
                }
            });
        }
    }

    /// What the buttons asked for, done once nobody else looks at the land.
    fn run(&mut self, s: &mut Shared) {
        for d in std::mem::take(&mut self.todo) {
            if self.old && !matches!(d, Do::Edit(..)) {
                self.old = false;
                let a = self.land.as_ref().and_then(|l| l.changed());
                self.patch(a, false);
            }
            match d {
                Do::Undo => self.back(s, true),
                Do::Redo => self.back(s, false),
                Do::Tidy => {
                    let mut n = 0;
                    self.change(s, |l| { let r = l.tidy(); n = r.0; Ok(r.1) });
                    s.ok(if n == 0 { "There were no crumbs.".into() } else { format!("{} given to the land round them", many(n, "crumb")) });
                }
                Do::Reset => {
                    self.change(s, |l| Ok(l.reset()));
                    self.to = None;
                }
                Do::Unmake(i) => {
                    self.change(s, |l| Ok(l.unmake(i)));
                    self.to = self.to.filter(|t| *t != i);
                }
                Do::Edit(i, m) => self.change(s, |l| {
                    l.provs[i as usize].terrain = m.terrain.clone();
                    l.made.insert(i, m);
                    Ok(None)
                }),
                Do::Open(f) => match land::load(&f) {
                    Ok(x) => {
                        let (mut said, mut area) = (vec![], None);
                        self.change(s, |l| {
                            let a = l.changed();
                            said = l.open(&x)?;
                            area = l.changed();
                            Ok(a)
                        });
                        self.patch(area, false);
                        self.drop_roads = x.drop_roads;
                        self.name = if x.name == LAST { String::new() } else { x.name.clone() };
                        self.to = None;
                        if let Some([x0, y0, x1, y1]) = area {
                            self.centre = vec2((x0 + x1) as f32 / 2., (y0 + y1) as f32 / 2.);
                            self.zoom = (700. / (((x1 - x0).max(y1 - y0)) as f32 + 120.)).clamp(0.12, 5.);
                        }
                        match said.into_iter().next() {
                            Some(x) => s.bad(x),
                            None => s.ok("Opened"),
                        }
                    }
                    Err(e) => s.bad(e),
                },
                Do::Take(f) => {
                    let w = s.d.clone();
                    let mut said = None;
                    self.change(s, |l| {
                        let (a, v) = l.take(&w.w, &f)?;
                        said = Some(v);
                        Ok(a)
                    });
                    if let Some(v) = said {
                        s.ok(if v.is_empty() { "Taken in".into() } else { v.join("  ") });
                    }
                }
                Do::Write => {
                    self.sure = false;
                    if let Some((p, _)) = self.planned.take() {
                        let (d, n) = (s.d.clone(), if self.name.trim().is_empty() { "painted in the toolkit".to_string() } else { self.name.trim().to_string() });
                        self.write = self.ctx.as_ref().and_then(|c| job(c, move || land::apply(d.w.project(), &n, &p)));
                    }
                    continue;
                }
            }
            self.closed(s);
        }
    }

    // ---------- the map

    fn color(&mut self, s: &Shared) {
        let Some(l) = &self.land else { return };
        if self.shown == Some((self.shade, s.date)) && self.table.is_some() {
            return;
        }
        let w = &s.d.w;
        let pack = |c: Color32| u32::from_le_bytes([c.r(), c.g(), c.b(), 255]);
        let n = l.provs.len();
        let group = |k: &str| k.bytes().fold(0x811c9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x01000193)) | 64;
        let mut t: Vec<[u32; 2]> = (0..n as u16)
            .map(|i| {
                let p = &l.provs[i as usize];
                match p.kind {
                    _ if !p.used => return [pack(Color32::from_rgb(200, 40, 160)), 1],
                    Kind::Waste => return [pack(Color32::from_rgb(44, 45, 48)), 2],
                    Kind::Sea => return [pack(Color32::from_rgb(20, 30, 42)), 3],
                    Kind::DeadSea => return [pack(Color32::from_rgb(14, 20, 28)), 4],
                    Kind::Lake => return [pack(Color32::from_rgb(26, 44, 58)), 5],
                    Kind::River => return [pack(Color32::from_rgb(30, 52, 72)), 6],
                    Kind::Land => {}
                }
                let c = l.county(w, i);
                let ck = c.map_or("", |c| w.titles[c as usize].key.as_str());
                let (color, g) = match self.shade {
                    Shade::Baronies => (Color32::from_rgb(70 + p.color[0] / 2, 70 + p.color[1] / 2, 70 + p.color[2] / 2), group(ck)),
                    Shade::Counties => (hash_color(ck), group(ck)),
                    Shade::Duchies => {
                        let d = c.and_then(|c| s.state.over(w, c, 2)).map_or("", |d| w.titles[d as usize].key.as_str());
                        (hash_color(d), group(d))
                    }
                    Shade::Terrain => (ground(l.terrain(i)), group(l.terrain(i))),
                };
                let color = if l.made.contains_key(&i) { Color32::from_rgb(236, 204, 110) } else if c.is_none() { Color32::from_rgb(90, 70, 70) } else { color };
                [pack(color), g]
            })
            .collect();
        t.push([pack(Color32::from_rgb(255, 0, 200)), 7]);
        self.table = Some(gpu::table(t));
        self.shown = Some((self.shade, s.date));
    }

    fn canvas(&mut self, ui: &mut Ui, s: &mut Shared) {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let Some(l) = self.land.clone() else { return };
        let (w, h) = (l.w as f32, l.h as f32);
        let prim = egui::PointerButton::Primary;
        let (alt, down) = ui.input(|i| (i.modifiers.alt, i.pointer.primary_down()));
        let pans = resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) || (self.tool == Tool::Choose && resp.dragged_by(prim));
        if pans {
            self.centre -= resp.drag_delta() / self.zoom;
        }
        if let Some(q) = resp.hover_pos() {
            let k = ui.input(|i| (i.smooth_scroll_delta().y / 300.).exp() * i.zoom_delta());
            if k != 1. {
                let before = self.to_map(rect, q);
                self.zoom = (self.zoom * k).clamp((rect.width() / w).min(rect.height() / h).min(0.2), 40.);
                self.centre += before - self.to_map(rect, q);
            }
        }
        self.centre = self.centre.clamp(Vec2::ZERO, vec2(w, h));
        let here = resp.hover_pos().or(resp.interact_pointer_pos()).map(|q| self.to_map(rect, q));
        let under = here.and_then(|p| l.at(p.x.floor() as i64, p.y.floor() as i64));
        if resp.secondary_clicked() || ((self.tool == Tool::Choose || alt) && resp.clicked()) {
            self.to = under.filter(|i| *i != 0);
        }
        let paint = gpu::Paint {
            which: gpu::PROVINCES,
            patches: self.patches.clone(),
            origin: self.to_map(rect, rect.min),
            span: rect.size() / self.zoom,
            size: [w, h],
            rect: Some(rect),
            selected: if self.tool == Tool::Brush && down { 0 } else { self.to.unwrap_or(0) as u32 },
            hover: if down { 0 } else { under.filter(|i| l.provs[*i as usize].kind == Kind::Land).unwrap_or(0) as u32 },
            county_lines: self.zoom > 0.5,
            srgb: self.srgb,
            table: self.table.clone().unwrap(),
        };
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(rect, paint));
        let pen = ui.painter().with_clip_rect(rect);
        if let (Some(i), false) = (under, down) {
            let t = l.name(&s.d.w, i);
            let c = l.county(&s.d.w, i).map(|c| s.d.w.name(&s.d.w.titles[c as usize].key));
            let k = l.provs[i as usize].kind;
            resp.clone().on_hover_ui_at_pointer(|ui| {
                ui.add(egui::Label::new(RichText::new(if k == Kind::Land { t } else { t.replace('_', " ") }).strong()).extend());
                ui.add(egui::Label::new(c.unwrap_or_else(|| k.name().into())).extend());
            });
        }
        drop(l);
        if self.old || alt {
            return;
        }
        let at = here.map(|p| (p.x, p.y));
        match self.tool {
            Tool::Choose => {}
            Tool::Brush => {
                if let (Some(q), true) = (resp.hover_pos(), self.size * self.zoom > 2.) {
                    pen.circle_stroke(q, self.size * self.zoom, Stroke::new(1.5, Color32::WHITE));
                    pen.circle_stroke(q, self.size * self.zoom + 1.5, Stroke::new(1., Color32::BLACK));
                }
                if down && resp.is_pointer_button_down_on() {
                    let Some(to) = self.to else {
                        if self.last.is_none() {
                            s.bad("Choose the province that takes the land first: right click it.");
                        }
                        self.last = at;
                        return;
                    };
                    if self.over.is_none() {
                        self.over = self.start(s, under);
                    }
                    if let (Some(p), Some(o)) = (at, self.over) {
                        let (a, r) = (self.last.unwrap_or(p), self.size);
                        if self.last != at {
                            self.change(s, |l| Ok(l.dab(a, p, r, to, o)));
                        }
                        self.last = at;
                    }
                } else if self.last.take().is_some() && self.over.take().is_some() {
                    self.change(s, |l| { l.done("Brush"); Ok(None) });
                    self.closed(s);
                }
            }
            Tool::Fill => {
                if let (true, Some(p)) = (resp.clicked(), at) {
                    match (self.to, self.start(s, under)) {
                        (Some(to), Some(o)) => {
                            self.change(s, |l| l.fill(p.0 as u32, p.1 as u32, to, o));
                            self.closed(s);
                        }
                        _ => s.bad("Choose the province that takes the land first: right click it."),
                    }
                }
            }
            Tool::Cut | Tool::Outline => {
                if down && resp.is_pointer_button_down_on() {
                    if let Some(p) = at {
                        if self.line.is_empty() {
                            self.over = self.start(s, under);
                        }
                        let far = self.line.last().is_none_or(|q| (q.0 - p.0).hypot(q.1 - p.1) * self.zoom > 2.);
                        if self.tool == Tool::Cut { self.line.truncate(1) }
                        if far || self.tool == Tool::Cut {
                            self.line.push(p);
                        }
                    }
                } else if !self.line.is_empty() {
                    let (v, o) = (std::mem::take(&mut self.line), self.over.take().unwrap_or(Over::Land));
                    self.shape(s, v, o);
                }
                let pts: Vec<Pos2> = self.line.iter().map(|p| rect.center() + (vec2(p.0, p.1) - self.centre) * self.zoom).collect();
                if pts.len() > 1 {
                    pen.add(egui::Shape::line(pts.clone(), Stroke::new(3.5, Color32::BLACK)));
                    pen.add(egui::Shape::line(pts, Stroke::new(1.8, GOLD)));
                }
            }
        }
    }
    /// What the tool may paint over, by where the hand came down.
    fn start(&self, s: &Shared, under: Option<u16>) -> Option<Over> {
        let l = self.land.as_ref()?;
        Some(match self.from {
            From::Land => Over::Land,
            From::All => Over::All,
            From::Province => Over::Province(under?),
            From::County => Over::County(l.county(&s.d.w, under?)?),
        })
    }
    fn shape(&mut self, s: &mut Shared, line: Vec<(f32, f32)>, o: Over) {
        let Some(l) = &self.land else { return };
        let label = if self.tool == Tool::Cut { "Cut" } else { "Outline" };
        let v = if self.tool == Tool::Cut {
            let (a, b) = (line[0], line[line.len() - 1]);
            // a line may begin and end outside: the province under its middle is meant
            let mid = l.at(((a.0 + b.0) / 2.) as i64, ((a.1 + b.1) / 2.) as i64);
            match mid.filter(|i| l.provs[*i as usize].kind == Kind::Land).ok_or("There is no province under the middle of the line.".to_string()).and_then(|i| l.side(i, a, b)) {
                Ok(v) => v,
                Err(e) => return s.bad(e),
            }
        } else {
            l.inside(&line, o)
        };
        if v.is_empty() {
            return s.bad("There is no land in it that may be painted over.");
        }
        let d = s.d.clone();
        if self.anew {
            let mut id = None;
            self.change(s, |l| {
                let (i, a) = l.make(&d.w, v, label)?;
                id = Some(i);
                Ok(a)
            });
            if id.is_some() {
                self.to = id;
            }
        } else if let Some(to) = self.to {
            self.change(s, |l| Ok(l.give(v, to, label)));
        } else {
            return s.bad("Choose the province that takes the land first: right click it.");
        }
        self.closed(s);
    }
    fn to_map(&self, rect: Rect, q: Pos2) -> Vec2 {
        self.centre + (q - rect.center()) / self.zoom
    }
}

fn ground(t: &str) -> Color32 {
    let (r, g, b) = match t {
        "plains" => (150, 170, 90),
        "farmlands" => (190, 200, 90),
        "hills" => (150, 130, 80),
        "mountains" => (120, 110, 105),
        "desert" => (220, 200, 130),
        "desert_mountains" => (170, 140, 100),
        "oasis" => (90, 180, 120),
        "jungle" => (40, 120, 60),
        "forest" => (50, 110, 50),
        "taiga" => (70, 110, 90),
        "wetlands" => (80, 130, 130),
        "steppe" => (190, 170, 110),
        "floodplains" => (110, 170, 110),
        "drylands" => (200, 170, 100),
        _ => return hash_color(t),
    };
    Color32::from_rgb(r, g, b)
}
