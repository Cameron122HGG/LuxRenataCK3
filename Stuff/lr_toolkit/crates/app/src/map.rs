//! The map: who rules, what is de jure under what, title sets, and moving borders by clicking.
use crate::{GOLD, Page, Shared, gpu, pages::Pages};
use eframe::{egui, egui_wgpu};
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Vec2, vec2};
use lrt_core::{Date, Map, World, drafts, history::{Shift, State}, map::Raster, world::tier, write};
use std::sync::Arc;

pub type RasterBox = Arc<Raster>;

#[derive(Clone, PartialEq)]
pub enum Mode {
    Realms,
    Holders,
    DeJure(usize),
    Set(String, usize),
    Depth,
    Origin,
    Culture,
    Faith,
    /// A title set in the making: what each county counts as comes from `draft`.
    Draft,
}

impl Mode {
    fn name(&self) -> String {
        match self {
            Mode::Realms => "Realms".into(),
            Mode::Holders => "Holders of counties".into(),
            Mode::DeJure(2) => "De jure duchies".into(),
            Mode::DeJure(3) => "De jure kingdoms".into(),
            Mode::DeJure(4) => "De jure great kingdoms".into(),
            Mode::DeJure(_) => "De jure empires".into(),
            Mode::Set(s, r) => format!("Set {s}, {}", ["", "", "duchies", "kingdoms", "great kingdoms", "empires"][*r]),
            Mode::Depth => "How many sets".into(),
            Mode::Origin => "Base game, own or made-up".into(),
            Mode::Culture => "Culture".into(),
            Mode::Faith => "Rite".into(),
            Mode::Draft => "Draft of a set".into(),
        }
    }
}

pub struct MapView {
    pub mode: Mode,
    pub srgb: bool,
    centre: Vec2,
    zoom: f32,
    fitted: bool,
    sel: Option<u32>,
    table: gpu::Table,
    drawn: Option<Mode>,
    labels: Vec<(String, Vec2, f32)>,
    legend: Vec<(String, Color32, usize, Option<u32>)>,
    names: bool,
    /// Moving borders: the title that takes what is clicked.
    moving: bool,
    target: Option<u32>,
    whole: bool,
    find: String,
    date: String,
    undo: Vec<Shift>,
    pub draft: Vec<Option<(String, String, Color32, Option<u32>)>>,
    /// The county clicked in draft mode, and whether with the right button. Shift paints.
    pub hit: Option<(u32, bool)>,
    pub painting: bool,
    pub tip: Vec<String>,
}

impl Default for MapView {
    fn default() -> Self {
        MapView {
            mode: Mode::Realms,
            srgb: false,
            centre: vec2(3400., 1500.),
            zoom: 0.2,
            fitted: false,
            sel: None,
            table: gpu::table(vec![]),
            drawn: None,
            labels: vec![],
            legend: vec![],
            names: true,
            moving: false,
            target: None,
            whole: false,
            find: String::new(),
            date: String::new(),
            undo: vec![],
            draft: vec![],
            hit: None,
            painting: false,
            tip: vec![],
        }
    }
}

pub fn hash_color(s: &str) -> Color32 {
    let h = s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    let hue = (h % 360) as f32 / 360.;
    egui::ecolor::Hsva::new(hue, 0.35 + (h >> 20 & 15) as f32 / 50., 0.5 + (h >> 30 & 15) as f32 / 45., 1.).into()
}
fn title_color(w: &World, t: u32) -> Color32 {
    let x = &w.titles[t as usize];
    x.color.map_or_else(|| hash_color(&x.key), |c| Color32::from_rgb(c[0], c[1], c[2]))
}

impl MapView {
    /// What each county counts as in this mode: (group key, its name, colour, title).
    fn groups(&self, s: &Shared, m: &Raster) -> Vec<Option<(String, String, Color32, Option<u32>)>> {
        if self.mode == Mode::Draft {
            return self.draft.clone();
        }
        let (w, st) = (&s.d.w, &s.state);
        let title = |t: u32| (w.titles[t as usize].key.clone(), w.name(&w.titles[t as usize].key), title_color(w, t), Some(t));
        let plain = |k: String| {
            let n = w.text(&k).or_else(|| w.text(&format!("{k}_rite"))).unwrap_or_else(|| k.replace('_', " "));
            let c = hash_color(&k);
            (k, n, c, None)
        };
        let set_of: Map<u32, u32> = match &self.mode {
            Mode::Set(k, r) => s.d.layout.get(k).and_then(|x| x.get(r)).into_iter().flatten().flat_map(|(t, cs)| cs.iter().map(|c| (*c, w.title_ix[t]))).collect(),
            _ => Map::default(),
        };
        let depth: Map<u32, usize> = if self.mode == Mode::Depth {
            let mut d: Map<u32, usize> = Map::default();
            for ranks in s.d.layout.values() {
                let mut v: Vec<u32> = ranks.values().flat_map(|x| x.values()).flatten().copied().collect();
                v.sort();
                v.dedup();
                v.into_iter().for_each(|c| *d.entry(c).or_default() += 1);
            }
            d
        } else {
            Map::default()
        };
        m.counties
            .iter()
            .map(|&c| {
                let h = st.holder[c as usize];
                match &self.mode {
                    Mode::Realms => h.and_then(|h| st.primary(st.top(h))).map(title),
                    Mode::Holders => h.and_then(|h| st.primary(h)).map(title),
                    Mode::DeJure(r) => st.over(w, c, *r).map(title),
                    Mode::Set(..) => set_of.get(&c).copied().map(title),
                    Mode::Depth => {
                        let n = depth.get(&c).copied().unwrap_or(0);
                        let ramp = [(70, 72, 78), (52, 84, 110), (54, 120, 130), (80, 152, 118), (150, 176, 92), (214, 178, 94), (222, 130, 74), (206, 84, 70)];
                        let (r, g, b) = ramp[n.min(7)];
                        Some((n.to_string(), format!("in {n} sets"), Color32::from_rgb(r, g, b), None))
                    }
                    Mode::Origin => Some(match h.map(|h| st.who[h as usize].as_str()) {
                        None => ("0".into(), "nobody".into(), Color32::from_rgb(150, 50, 50), None),
                        Some(k) if w.person_ix.get(k).is_some_and(|i| s.d.van_people.contains(i)) => ("1".into(), "a base game character".into(), Color32::from_rgb(78, 118, 168), None),
                        Some(k) if w.person(k).is_none_or(|p| w.project().is_filler(&w.files[p.file as usize])) => ("2".into(), "a made-up lord".into(), Color32::from_rgb(120, 112, 100), None),
                        _ => ("3".into(), "a character of our own".into(), Color32::from_rgb(196, 160, 82), None),
                    }),
                    Mode::Culture => Some(w.county_people(c, st.date).0).filter(|x| !x.is_empty()).map(plain),
                    Mode::Draft => None,
                    Mode::Faith => Some(w.county_people(c, st.date).1).filter(|x| !x.is_empty()).map(plain),
                }
            })
            .collect()
    }

    fn recolor(&mut self, s: &Shared, m: &Raster) {
        let g = self.groups(s, m);
        let mut ids: Map<&str, usize> = Map::default();
        struct G<'a> {
            id: u32,
            name: &'a str,
            color: Color32,
            title: Option<u32>,
            at: Vec2,
            area: f32,
            n: usize,
        }
        let mut gs: Vec<G> = Vec::new();
        let mut t = Vec::with_capacity(g.len() + 2);
        t.push([0, 0]);
        let pack = |c: Color32| u32::from_le_bytes([c.r(), c.g(), c.b(), 255]);
        for (i, x) in g.iter().enumerate() {
            let Some((k, n, c, ti)) = x else {
                t.push([pack(Color32::from_rgb(62, 62, 66)), u32::MAX]);
                continue;
            };
            let id = *ids.entry(k).or_insert_with(|| {
                gs.push(G { id: gs.len() as u32 + 1, name: n, color: *c, title: *ti, at: Vec2::ZERO, area: 0., n: 0 });
                gs.len() - 1
            });
            let (a, p) = (m.area[i] as f32, m.centre[i]);
            let y = &mut gs[id];
            y.at += vec2(p.0, p.1) * a;
            y.area += a;
            y.n += 1;
            t.push([pack(*c), id as u32 + 1]);
        }
        t.push([pack(Color32::from_rgb(44, 45, 48)), u32::MAX - 1]);
        self.table = gpu::table(t);
        gs.sort_by(|a, b| b.area.total_cmp(&a.area));
        // the middle of a bent realm may lie outside it, so a name stands on its nearest county
        let near = |g: &G| {
            let c = g.at / g.area.max(1.);
            (0..m.counties.len())
                .filter(|i| self.table.1[i + 1][1] == g.id)
                .map(|i| vec2(m.centre[i].0, m.centre[i].1))
                .min_by(|a, b| (*a - c).length_sq().total_cmp(&(*b - c).length_sq()))
                .unwrap_or(c)
        };
        self.labels = gs.iter().take(400).filter(|g| g.title.is_some()).map(|g| (g.name.to_string(), near(g), g.area.sqrt())).collect();
        self.legend = gs.iter().map(|g| (g.name.to_string(), g.color, g.n, g.title)).collect();
        self.drawn = Some(self.mode.clone());
    }

    fn change(&mut self, s: &mut Shared, f: impl FnOnce(&mut Shift)) {
        self.undo.push(s.shift.clone());
        s.shift.date = s.date.to_string();
        f(&mut s.shift);
        s.refresh();
    }

    fn click(&mut self, s: &mut Shared, c: u32) {
        self.sel = Some(c);
        let Some(t) = self.target.filter(|_| self.moving) else { return };
        let d = s.d.clone();
        let want = tier(&d.w.titles[t as usize].key);
        // what moves is the title one rank below the target, or only the county when the target is a duchy
        let unit = if want == 2 { Some(c) } else { s.state.over(&d.w, c, want - 1) };
        let Some(u) = unit else { return s.bad("This county has no title of the rank that could move.") };
        if s.state.de_jure[u as usize] == Some(t) {
            return s.ok(format!("{} lies there already.", d.w.name(&d.w.titles[u as usize].key)));
        }
        let (a, b) = (d.w.titles[u as usize].key.clone(), d.w.titles[t as usize].key.clone());
        let mut keys = vec![a.clone()];
        if self.whole && want == 2 {
            if let Some(o) = s.state.over(&d.w, c, 2) {
                keys = d.w.counties().into_iter().filter(|x| s.state.de_jure[*x as usize] == Some(o)).map(|x| d.w.titles[x as usize].key.clone()).collect();
            }
        }
        let n = keys.len();
        self.change(s, |x| keys.into_iter().for_each(|k| drop(x.de_jure.insert(k, b.clone()))));
        s.ok(format!("{} now lies under {}", if n > 1 { format!("{n} counties") } else { d.w.name(&a) }, d.w.name(&b)));
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, s: &mut Shared, p: &mut Pages) {
        let d = s.d.clone();
        let m = match &d.map {
            Ok(m) => m.clone(),
            Err(e) => {
                egui::CentralPanel::default().show(ui, |ui| ui.colored_label(crate::RED, format!("The map could not be read: {e}")));
                return;
            }
        };
        if let Some(k) = s.show.take() {
            self.show_title(s, &m, &k);
        }
        self.top(ui, s);
        self.side(ui, s, &m, p);
        if self.drawn.as_ref() != Some(&self.mode) || s.dirty {
            s.dirty = false;
            self.recolor(s, &m);
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.canvas(ui, s, &m));
    }

    /// The map alone, for a page that works on a draft. `fresh`: the draft has changed.
    pub fn draft_ui(&mut self, ui: &mut egui::Ui, s: &mut Shared, m: &Raster, fresh: bool) {
        self.hit = None;
        if fresh || self.drawn.as_ref() != Some(&Mode::Draft) {
            self.mode = Mode::Draft;
            self.recolor(s, m);
        }
        self.canvas(ui, s, m);
    }
    pub fn look_at(&mut self, m: &Raster, cs: &[u32]) {
        let pts: Vec<_> = cs.iter().filter_map(|c| m.slot.get(c)).map(|i| m.centre[*i as usize]).collect();
        if pts.is_empty() {
            return;
        }
        let (a, b) = pts.iter().fold((Vec2::INFINITY, -Vec2::INFINITY), |(a, b), p| (a.min(vec2(p.0, p.1)), b.max(vec2(p.0, p.1))));
        self.centre = (a + b) / 2.;
        self.zoom = (700. / ((b - a).max_elem() + 250.)).clamp(0.12, 2.5);
        self.fitted = true;
    }

    fn show_title(&mut self, s: &mut Shared, m: &Raster, k: &str) {
        let Some(&t) = s.d.w.title_ix.get(k) else { return s.bad(format!("No title {k}.")) };
        let w = &s.d.w;
        let r = tier(k);
        let mut set_mode = None;
        let mut cs: Vec<u32> = if r == 1 { vec![t] } else { m.counties.iter().copied().filter(|c| s.state.over(w, *c, r) == Some(t)).collect() };
        if cs.is_empty() {
            // no land by these borders: perhaps in a set's layout, or held
            if let Some((set, l)) = s.d.layout.iter().find_map(|(n, x)| x.get(&r)?.get(k).map(|l| (n.clone(), l.clone()))) {
                set_mode = Some(Mode::Set(set, r));
                cs = l;
            } else if let Some(h) = s.state.holder[t as usize] {
                cs = m.counties.iter().copied().filter(|c| s.state.holder[*c as usize].is_some_and(|x| s.state.chain(x).contains(&h))).collect();
                set_mode = Some(Mode::Realms);
            }
        } else if r > 1 && !matches!(self.mode, Mode::Realms) {
            set_mode = Some(Mode::DeJure(r));
        }
        if let Some(x) = set_mode {
            self.mode = x;
        }
        let pts: Vec<_> = cs.iter().filter_map(|c| m.slot.get(c)).map(|i| m.centre[*i as usize]).collect();
        if pts.is_empty() {
            return s.bad(format!("{} has no land on {}.", s.d.w.name(k), s.date));
        }
        let (a, b) = pts.iter().fold((Vec2::INFINITY, -Vec2::INFINITY), |(a, b), p| (a.min(vec2(p.0, p.1)), b.max(vec2(p.0, p.1))));
        self.centre = (a + b) / 2.;
        self.zoom = (700. / ((b - a).max_elem() + 250.)).clamp(0.12, 2.5);
        self.fitted = true;
        self.sel = Some(cs[0]);
    }

    fn top(&mut self, ui: &mut egui::Ui, s: &mut Shared) {
        egui::Panel::top("map_top").show(ui, |ui| {
            ui.add_space(4.);
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("mode").width(240.).selected_text(self.mode.name()).height(520.).show_ui(ui, |ui| {
                    for m in [Mode::Realms, Mode::Holders, Mode::DeJure(2), Mode::DeJure(3), Mode::DeJure(4), Mode::DeJure(5), Mode::Origin, Mode::Culture, Mode::Faith, Mode::Depth] {
                        let n = m.name();
                        ui.selectable_value(&mut self.mode, m, n);
                    }
                    ui.separator();
                    for x in &s.d.sets.sets {
                        for r in (2..6).filter(|r| x.titles[*r] > 0) {
                            let m = Mode::Set(x.key.clone(), r);
                            let n = m.name();
                            ui.selectable_value(&mut self.mode, m, n);
                        }
                    }
                });
                ui.checkbox(&mut self.names, "Names");
                ui.separator();
                let id = ui.id().with("date");
                if !ui.memory(|m| m.has_focus(id)) {
                    self.date = s.date.to_string();
                }
                let r = ui.add(egui::TextEdit::singleline(&mut self.date).id(id).desired_width(90.)).on_hover_text("6066.1.1, 1066 AD or 44 BC, then Enter");
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    match s.d.w.project().calendar.read(&self.date) {
                        Some(d) => s.set_date(d),
                        None => s.bad(format!("'{}' is not a date.", self.date)),
                    }
                }
                ui.label(RichText::new(s.d.w.project().calendar.label(s.date.0)).color(GOLD));
                for x in s.d.w.project().starts.clone() {
                    if ui.selectable_label(s.date == x.date(), &x.name).clicked() {
                        s.set_date(x.date());
                    }
                }
                ui.separator();
                let mut y = s.date.0;
                let end = s.d.w.project().starts.iter().map(|x| x.date().0).max().unwrap_or(y) + 20;
                let span = 3000.min(y)..=end.max(y);
                ui.spacing_mut().slider_width = (ui.available_width() - 20.).clamp(80., 600.);
                if ui.add(egui::Slider::new(&mut y, span).show_value(false)).on_hover_text("Drag through history").changed() {
                    s.set_date(Date(y, 1, 1));
                }
            });
            ui.add_space(4.);
        });
    }

    fn side(&mut self, ui: &mut egui::Ui, s: &mut Shared, m: &Raster, p: &mut Pages) {
        let d = s.d.clone();
        let w = &d.w;
        egui::Panel::right("map_side").default_size(330.).show(ui, |ui| {
            ui.add_space(6.);
            let r = ui.add(egui::TextEdit::singleline(&mut self.find).hint_text("Find a title").desired_width(f32::INFINITY));
            if self.find.len() > 2 {
                let q = self.find.to_lowercase();
                let mut hit: Vec<(usize, &String, String)> = w.title_ix.keys().filter(|k| !k.starts_with("b_")).filter_map(|k| {
                    let n = w.name(k);
                    let l = n.to_lowercase();
                    (l.contains(&q) || k.contains(&q)).then(|| {
                        // several titles share a name: the one somebody holds comes first, then the higher rank
                        let word = if l == q || **k == q { 0 } else if l.starts_with(&q) { 1 } else { 2 };
                        let held = s.state.holder[w.title_ix[k.as_str()] as usize].is_none() as usize;
                        (word * 100 + held * 10 + 5 - tier(k), k, n)
                    })
                }).collect();
                hit.sort();
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                for (i, (_, k, n)) in hit.iter().take(8).enumerate() {
                    if ui.link(format!("{n}  ({k})")).clicked() || (enter && i == 0) {
                        s.show = Some(k.to_string());
                        self.find.clear();
                        break;
                    }
                }
            }
            ui.separator();
            egui::CollapsingHeader::new(RichText::new("Move borders").color(GOLD)).default_open(true).show(ui, |ui| self.borders(ui, s));
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                if let Some(c) = self.sel {
                    self.county(ui, s, c, p);
                    ui.separator();
                }
                ui.label(RichText::new(format!("{} on the map", self.legend.len())).weak());
                let mut go = None;
                for (n, c, k, t) in self.legend.iter().take(120) {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(12., 12.), Sense::hover());
                        ui.painter().rect_filled(r, 2., *c);
                        match t {
                            Some(t) => {
                                if ui.link(n).on_hover_text(&w.titles[*t as usize].key).clicked() {
                                    go = Some(*t)
                                }
                            }
                            None => drop(ui.label(n)),
                        }
                        ui.label(RichText::new(k.to_string()).weak());
                    });
                }
                if let Some(t) = go {
                    if let Some(c) = (0..m.counties.len()).find(|i| self.group_title(s, m.counties[*i]) == Some(t)) {
                        self.sel = Some(m.counties[c]);
                        self.centre = vec2(m.centre[c].0, m.centre[c].1);
                    }
                }
            });
        });
    }

    fn group_title(&self, s: &Shared, c: u32) -> Option<u32> {
        let st = &s.state;
        match &self.mode {
            Mode::Realms => st.holder[c as usize].and_then(|h| st.primary(st.top(h))),
            Mode::Holders => st.holder[c as usize].and_then(|h| st.primary(h)),
            Mode::DeJure(r) => st.over(&s.d.w, c, *r),
            Mode::Set(k, r) => s.d.layout.get(k)?.get(r)?.iter().find(|x| x.1.contains(&c)).map(|x| s.d.w.title_ix[x.0]),
            _ => None,
        }
    }

    fn borders(&mut self, ui: &mut egui::Ui, s: &mut Shared) {
        let d = s.d.clone();
        let w = &d.w;
        ui.checkbox(&mut self.moving, "Clicks move land");
        match self.target {
            Some(t) => ui.label(format!("Goes to: {}", w.name(&w.titles[t as usize].key))),
            None => ui.label(RichText::new("Right-click the map to choose the title that takes the land. It offers the duchy, kingdom or empire there.").weak()),
        };
        if self.target.is_some_and(|t| w.titles[t as usize].key.starts_with("d_")) {
            ui.checkbox(&mut self.whole, "Take the whole duchy's counties at once");
        }
        ui.horizontal(|ui| {
            if ui.add_enabled(!self.undo.is_empty(), egui::Button::new("Undo")).clicked() {
                s.shift = self.undo.pop().unwrap();
                s.refresh();
            }
            let n = s.shift.de_jure.len() + s.shift.holders.len();
            if ui.add_enabled(n > 0, egui::Button::new("Clear")).clicked() {
                self.change(s, |x| {
                    x.de_jure.clear();
                    x.holders.clear();
                });
            }
            ui.label(format!("{n} moved"));
        });
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut s.shift.name).desired_width(130.));
            if ui.button("Save").on_hover_text("A JSON file to share, and history lines to copy into the mod").clicked() {
                s.shift.date = s.date.to_string();
                let r = s.shift.write(w);
                s.tell(r);
            }
            if ui.add_enabled(!s.shift.de_jure.is_empty() || !s.shift.holders.is_empty(), egui::Button::new("To the changes")).on_hover_text(format!("Puts them on the list of changes to write, from {} on", s.date)).clicked() {
                let (at, note) = (s.date.to_string(), s.shift.name.replace('_', " "));
                let one = |f: &str, (k, v): (&String, &String)| write::Change::Title { title: k.clone(), date: at.clone(), field: f.into(), value: Some(if v.is_empty() { "0".into() } else { v.clone() }), note: note.clone() };
                let c: Vec<_> = s.shift.de_jure.iter().map(|x| one("de_jure_liege", x)).chain(s.shift.holders.iter().map(|x| one("holder", x))).collect();
                s.queue(c);
            }
            ui.menu_button("Open", |ui| {
                let v: Vec<(String, Shift)> = drafts::load(&w.project().home, "borders");
                if v.is_empty() {
                    ui.label("Nothing saved yet");
                }
                for (n, x) in v {
                    if ui.button(format!("{n}  ({})", x.date)).clicked() {
                        self.undo.push(s.shift.clone());
                        let at = Date::parse(&x.date).unwrap_or(s.date);
                        s.shift = x;
                        s.set_date(at);
                        ui.close();
                    }
                }
            });
        });
    }

    fn county(&mut self, ui: &mut egui::Ui, s: &mut Shared, c: u32, p: &mut Pages) {
        let d = s.d.clone();
        let w = &d.w;
        let key = |t: u32| w.titles[t as usize].key.as_str();
        ui.label(RichText::new(w.name(key(c))).size(18.).color(GOLD));
        ui.horizontal(|ui| {
            ui.label(RichText::new(key(c)).weak());
            if ui.small_button("Copy").clicked() {
                ui.ctx().copy_text(key(c).into());
            }
        });
        let (cu, ri) = w.county_people(c, s.date);
        ui.label(format!("{cu}, {ri}"));
        if let Some(h) = s.state.holder[c as usize] {
            for (i, x) in s.state.chain(h).into_iter().enumerate() {
                let k = s.state.who[x as usize].clone();
                let t = s.state.primary(x).map(|t| w.name(key(t))).unwrap_or_default();
                let born = w.person(&k).and_then(|q| q.birth).map(|b| format!(", {} years", s.date.years_since(b))).unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.add_space(i as f32 * 12.);
                    if ui.link(format!("{} of {t}{born}", w.person_name(&k))).on_hover_text(&k).clicked() {
                        p.find_person(&k);
                        s.goto = Some(Page::Characters);
                    }
                });
            }
            ui.horizontal(|ui| {
                if ui.button("Ruler into bookmark").clicked() {
                    let t = s.state.primary(s.state.top(h)).unwrap_or(c);
                    let r = p.add_ruler(w, &s.state, key(t));
                    match r {
                        Ok(n) => s.ok(format!("{n} is in the bookmark draft")),
                        Err(e) => s.bad(e),
                    }
                }
                if ui.button("History").clicked() {
                    p.edit_title(key(c), s.date);
                    s.goto = Some(Page::Titles);
                }
                if ui.button("Note").clicked() {
                    p.new_note(vec![key(c).into(), s.date.to_string()]);
                    s.goto = Some(Page::Notes);
                }
            });
        } else {
            ui.colored_label(crate::RED, "Nobody holds it");
        }
        for r in 2..6 {
            if let Some(t) = s.state.over(w, c, r) {
                ui.label(format!("{}: {}", w.project().tier_names.get(&key(t)[..1]).map_or("", |x| x), w.name(key(t)))).on_hover_text(key(t));
            }
        }
        let mut sets = Vec::new();
        for (n, x) in &d.layout {
            for t in x.get(&3).into_iter().flatten().filter(|t| t.1.contains(&c)) {
                sets.push(format!("{n}: {}", w.name(t.0)));
            }
        }
        if !sets.is_empty() {
            ui.collapsing(format!("In {} sets", sets.len()), |ui| sets.iter().for_each(|x| drop(ui.label(x))));
        }
    }

    fn canvas(&mut self, ui: &mut egui::Ui, s: &mut Shared, m: &Raster) {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        if !self.fitted && rect.width() > 100. {
            self.fitted = true;
            self.zoom = (rect.width() / 5200.).max(rect.height() / 3300.);
            self.centre = vec2(2900., 1450.);
        }
        let least = (rect.width() / m.w as f32).min(rect.height() / m.h as f32);
        let paints = self.mode == Mode::Draft && ui.input(|i| i.modifiers.shift);
        if (resp.dragged_by(egui::PointerButton::Primary) && !paints) || resp.dragged_by(egui::PointerButton::Middle) {
            self.centre -= resp.drag_delta() / self.zoom;
        }
        if let Some(q) = resp.hover_pos() {
            let k = ui.input(|i| (i.smooth_scroll_delta().y / 300.).exp() * i.zoom_delta());
            if k != 1. {
                let before = self.to_map(rect, q);
                self.zoom = (self.zoom * k).clamp(least, 12.);
                self.centre += before - self.to_map(rect, q);
            }
        }
        self.centre = self.centre.clamp(Vec2::ZERO, vec2(m.w as f32, m.h as f32));
        let at = |q: Pos2| {
            let p = self.to_map(rect, q);
            (p.x >= 0. && p.y >= 0. && (p.x as usize) < m.w && (p.y as usize) < m.h).then(|| m.px[p.y as usize * m.w + p.x as usize]).filter(|v| *v != 0 && *v != lrt_core::map::WASTE)
        };
        let hover = resp.hover_pos().and_then(at);
        let paint = gpu::Paint {
            which: gpu::COUNTIES,
            patches: Default::default(),
            origin: self.to_map(rect, rect.min),
            span: rect.size() / self.zoom,
            size: [m.w as f32, m.h as f32],
            rect: Some(rect),
            selected: self.sel.and_then(|c| m.slot.get(&c)).map_or(0, |i| *i as u32 + 1),
            hover: hover.unwrap_or(0) as u32,
            county_lines: self.zoom > 0.22,
            srgb: self.srgb,
            table: self.table.clone(),
        };
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(rect, paint));
        if self.names {
            self.draw_names(ui, rect);
        }
        let county = hover.map(|v| m.counties[v as usize - 1]);
        if let Some(c) = county {
            if self.mode == Mode::Draft {
                if resp.clicked() || (paints && resp.dragged_by(egui::PointerButton::Primary)) {
                    self.hit = Some((c, false));
                    self.painting = paints;
                } else if resp.secondary_clicked() {
                    self.hit = Some((c, true));
                }
            } else if resp.clicked() {
                self.click(s, c);
            }
            let w = &s.d.w;
            let g = self.group_title(s, c).map(|t| w.name(&w.titles[t as usize].key)).unwrap_or_else(|| hover.and_then(|v| self.tip.get(v as usize - 1)).cloned().unwrap_or_default());
            resp.clone().on_hover_ui_at_pointer(|ui| {
                ui.label(RichText::new(w.name(&w.titles[c as usize].key)).strong());
                if !g.is_empty() {
                    ui.label(g);
                }
            });
        }
        if self.mode == Mode::Draft {
            return;
        }
        let id = ui.id().with("menu_county");
        if resp.secondary_clicked() {
            ui.data_mut(|x| x.insert_temp(id, county));
        }
        resp.context_menu(|ui| {
            let Some(c) = ui.data(|x| x.get_temp::<Option<u32>>(id)).flatten() else {
                ui.close();
                return;
            };
            ui.label(RichText::new("Land goes to").weak());
            for r in 2..6 {
                if let Some(t) = s.state.over(&s.d.w, c, r) {
                    if ui.button(s.d.w.name(&s.d.w.titles[t as usize].key)).clicked() {
                        self.target = Some(t);
                        self.moving = true;
                        if !matches!(self.mode, Mode::DeJure(_)) {
                            self.mode = Mode::DeJure(r);
                        }
                        ui.close();
                    }
                }
            }
            ui.separator();
            // a realm on a mock-up: one ruler takes this county
            if let Some(h) = self.sel.filter(|x| *x != c).and_then(|x| s.state.holder[x as usize]) {
                let k = s.state.who[h as usize].clone();
                if ui.button(format!("Give this county to {}", s.d.w.person_name(&k))).clicked() {
                    let t = s.d.w.titles[c as usize].key.clone();
                    self.change(s, |x| drop(x.holders.insert(t, k)));
                    ui.close();
                }
            }
        });
    }

    fn to_map(&self, rect: Rect, q: Pos2) -> Vec2 {
        self.centre + (q - rect.center()) / self.zoom
    }

    fn draw_names(&self, ui: &egui::Ui, rect: Rect) {
        let p = ui.painter().with_clip_rect(rect);
        let mut used: Vec<Rect> = Vec::new();
        for (n, at, size) in &self.labels {
            let px = size * self.zoom;
            if px < 34. {
                break;
            }
            let pos = rect.center() + (*at - self.centre) * self.zoom;
            if !rect.contains(pos) {
                continue;
            }
            let f = FontId::proportional((px / 9.).clamp(11., 30.));
            let g = p.layout_no_wrap(n.clone(), f, Color32::WHITE);
            let r = Align2::CENTER_CENTER.anchor_size(pos, g.size());
            if g.size().x > px * 2.2 || used.iter().any(|u| u.intersects(r)) {
                continue;
            }
            used.push(r.expand(2.));
            for o in [vec2(1., 1.), vec2(-1., 1.), vec2(1., -1.), vec2(-1., -1.)] {
                p.galley_with_override_text_color(r.min + o, g.clone(), Color32::from_black_alpha(170));
            }
            p.galley(r.min, g, Color32::WHITE);
        }
    }
}

/// Realms at a date, for other pages.
pub fn count_realm(w: &World, s: &State, person: &str) -> usize {
    s.who_ix.get(person).map_or(0, |h| s.realms(w)[*h as usize].len())
}
