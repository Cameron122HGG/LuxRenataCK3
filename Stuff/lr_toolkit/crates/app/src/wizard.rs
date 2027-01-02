//! The page "Make a title set": seven steps beside the map, then the builders. The rules live in lrt_core::setdraft, the
//! building in lrt_core::setbuild; here is only what is seen and clicked.
use crate::{Data, GOLD, GREEN, RED, Shared, map::MapView, pages::{Job, edit, head, job, many}};
use eframe::egui;
use egui::{Color32, RichText, Sense, Ui, vec2};
use lrt_core::{setbuild::{self, Built}, setdraft::{self, *}, world::cap, write, *};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct Wizard {
    pub map: MapView,
    d: Draft,
    /// The draft as the map, the checks and the file last saw it.
    seen: Option<Draft>,
    saved: Option<Draft>,
    before: Vec<Draft>,
    step: usize,
    sel: usize,
    free: bool,
    stock: Option<Arc<Stock>>,
    stock_job: Job<Stock>,
    library: Vec<Entry>,
    drafts: Vec<(String, Draft)>,
    notes: Vec<Note>,
    reach: Vec<Reach>,
    find: String,
    file: String,
    right_kind: String,
    right_key: String,
    arms: Vec<Option<(String, egui::TextureHandle)>>,
    build: Job<Built>,
    said: Arc<Mutex<Vec<String>>>,
    built: Option<(Draft, Built)>,
    sure: bool,
    write: Job<write::Record>,
    wide: bool,
}

const LAST: usize = 7;

/// A field with a list under it of what there is.
fn choose(ui: &mut Ui, id: &str, v: &mut String, w: f32, hint: &str, from: impl Iterator<Item = (String, String)> + Clone) -> bool {
    let r = ui.add(egui::TextEdit::singleline(v).id_salt(id).desired_width(w).hint_text(hint));
    let q = v.to_lowercase();
    let mut took = false;
    let exact = from.clone().any(|x| x.0 == *v);
    if r.clicked() && exact && let Some(mut st) = egui::text_edit::TextEditState::load(ui.ctx(), r.id) {
        // a finished entry is marked whole, so that typing looks for another
        let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(v.chars().count()));
        st.cursor.set_char_range(Some(all));
        st.store(ui.ctx(), r.id);
    }
    egui::Popup::from_response(&r).id(ui.id().with((id, "list"))).open(r.has_focus() && !q.is_empty() && !exact).show(|ui| {
        ui.set_min_width(w);
        let mut none = true;
        for (k, n) in from.filter(|x| x.0.to_lowercase().contains(&q) || x.1.to_lowercase().contains(&q)).take(14) {
            none = false;
            if ui.selectable_label(false, if n.is_empty() || n == k { k.clone() } else { format!("{n}  ({k})") }).is_pointer_button_down_on() {
                *v = k;
                took = true;
            }
        }
        if none {
            ui.label(RichText::new("Nothing of that name").weak());
        }
    });
    took || r.changed()
}
fn colour_edit(ui: &mut Ui, c: &mut [u8; 3]) {
    ui.color_edit_button_srgb(c);
}
fn long(ui: &mut Ui, label: &str, hint: &str, v: &mut String, rows: usize) {
    ui.label(RichText::new(label).color(GOLD));
    ui.add(egui::TextEdit::multiline(v).hint_text(hint).desired_width(f32::INFINITY).desired_rows(rows));
}

impl Wizard {
    /// The mod was read anew: what it offers may have changed, the draft stays.
    pub fn load(&mut self) {
        self.stock = None;
        self.stock_job = None;
        self.seen = None;
        self.built = None;
        self.sure = false;
    }

    fn open(&mut self, d: Draft, s: &Shared, saved: bool) {
        self.saved = saved.then(|| d.clone());
        self.d = d;
        self.seen = None;
        self.before.clear();
        self.built = None;
        self.sel = 0;
        self.arms.clear();
        if let (Some(st), Ok(m)) = (&self.stock, &s.d.map) {
            self.d.seats(&s.d.w, st);
            let all: Vec<u32> = self.d.kingdoms.iter().flat_map(|k| st.counties(k)).collect();
            self.map.look_at(m, &all);
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        let ctx = ui.ctx().clone();
        if self.stock.is_none() && self.stock_job.is_none() {
            self.library = setdraft::library(d.w.project());
            self.drafts = setdraft::load(d.w.project());
            let d = d.clone();
            self.stock_job = job(&ctx, move || Ok(Stock::load(&d.w)));
        }
        if let Some(Ok(x)) = self.stock_job.as_ref().and_then(|r| r.try_recv().ok()) {
            self.stock = Some(Arc::new(x));
            self.stock_job = None;
            self.seen = None;
        }
        if let Some(r) = self.build.as_ref().and_then(|r| r.try_recv().ok()) {
            self.build = None;
            match r {
                Ok(b) => {
                    s.ok(if b.stops.is_empty() { "The set is built on a copy. Look at it, then write it." } else { "The set was built on a copy, but it cannot be written as it is." });
                    self.built = self.seen.clone().map(|d| (d, b));
                }
                Err(e) => {
                    s.bad(e.lines().next().unwrap_or("").to_string());
                    self.built = Some((self.d.clone(), Built { stops: vec![e], ..Default::default() }));
                }
            }
        }
        if let Some(r) = self.write.as_ref().and_then(|r| r.try_recv().ok()) {
            self.write = None;
            match r {
                Ok(r) => {
                    s.ok(format!("{} written. Backup: {}. It can be undone under 'Changes to write'.", many(r.files.len(), "file"), r.folder.display()));
                    self.built = None;
                    s.reload = true;
                }
                Err(e) => s.bad(e),
            }
        }
        head(ui, "Make a title set", "Kingdoms of whole duchies, a crown over them, and who has the right. Nothing goes into the mod before the last step.");
        let Some(stock) = self.stock.clone() else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading what the mod offers");
            });
            return;
        };
        // anything typed or clicked: check again, and remember the step before
        let fresh = self.seen.as_ref() != Some(&self.d);
        if fresh {
            if let Some(o) = self.seen.take() {
                // a word being typed is one change, land is one change for each click
                if o.kingdoms.iter().map(|k| &k.duchies).ne(self.d.kingdoms.iter().map(|k| &k.duchies)) || o.kingdoms.len() != self.d.kingdoms.len() {
                    self.before.push(o);
                }
            }
            self.notes = self.d.check(&d.w, &stock, d.map.as_ref().ok().map(|m| m.as_ref()));
            self.reach = self.d.reach(&d.w, &stock);
            self.paint(&d, &stock);
            self.seen = Some(self.d.clone());
            if self.built.as_ref().is_some_and(|b| b.0 != self.d && self.build.is_none()) {
                self.built = None;
                self.sure = false;
            }
        }
        self.steps(ui, s);
        egui::Panel::left("wizard").default_size(if self.wide { 720. } else { 500. }).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match self.step {
                0 => self.idea(ui, s, &stock),
                1 => self.land(ui, s, &stock),
                2 => self.right(ui, s, &stock),
                3 => self.crown(ui, s, &stock),
                4 => self.gift(ui, &stock),
                5 => self.heraldry(ui, &stock),
                6 => self.texts(ui),
                _ => self.finish(ui, s, &stock),
            });
        });
        if let Ok(m) = d.map.clone() {
            self.map.draft_ui(ui, s, &m, fresh);
            if let Some((c, right)) = self.map.hit {
                self.touch(s, &stock, c, right);
            }
        }
    }

    fn steps(&mut self, ui: &mut Ui, s: &mut Shared) {
        ui.horizontal_wrapped(|ui| {
            for (i, n) in STEPS.iter().copied().chain(["Check and build"]).enumerate() {
                let stop = self.notes.iter().any(|x| x.stop && (x.step == i || i == LAST));
                let (r, _) = ui.allocate_exact_size(vec2(9., 9.), Sense::hover());
                ui.painter().circle_filled(r.center(), 4., if stop { RED } else { GREEN });
                if ui.selectable_label(self.step == i, format!("{}. {n}", i + 1)).clicked() {
                    self.step = i;
                }
            }
            ui.separator();
            let new = self.saved.as_ref() != Some(&self.d);
            if ui.add_enabled(new && !self.d.key.is_empty(), egui::Button::new("Save the draft")).clicked() {
                let other = self.saved.as_ref().is_none_or(|x| x.key != self.d.key) && self.drafts.iter().any(|x| x.0 == self.d.key);
                if other {
                    s.bad(format!("There is another draft with the key {}. Choose another key, or open that one.", self.d.key));
                } else {
                    self.keep(s);
                }
            }
            if ui.add_enabled(!self.before.is_empty(), egui::Button::new("Undo")).on_hover_text("Takes back the last change of land").clicked() {
                self.d = self.before.pop().unwrap();
                self.seen = None;
            }
        });
        ui.add_space(4.);
    }
    fn keep(&mut self, s: &mut Shared) -> bool {
        match self.d.save(s.d.w.project()) {
            Ok(f) => {
                self.saved = Some(self.d.clone());
                self.drafts = setdraft::load(s.d.w.project());
                s.ok(format!("Saved to {}", f.display()));
                true
            }
            Err(e) => {
                s.bad(e);
                false
            }
        }
    }

    fn paint(&mut self, d: &Data, st: &Stock) {
        let Ok(m) = &d.map else { return };
        let w = &d.w;
        let of: Map<&str, usize> = self.d.kingdoms.iter().enumerate().flat_map(|(i, k)| k.duchies.iter().map(move |x| (x.as_str(), i))).collect();
        let seats: Set<&str> = self.d.kingdoms.iter().map(|k| k.seat.as_str()).collect();
        self.map.tip.clear();
        self.map.draft = m
            .counties
            .iter()
            .map(|c| {
                let du = st.of.get(c);
                let k = du.and_then(|x| of.get(x.as_str()));
                let sets = st.taken.get(c);
                let mut tip = du.map_or("in no duchy".into(), |x| w.name(x));
                if let Some(i) = k {
                    tip = format!("{}\n{tip}", self.d.kingdoms[*i].name);
                }
                if let Some(v) = sets {
                    tip += &format!("\nin the sets: {}", v.join(", "));
                }
                self.map.tip.push(tip);
                let du = du?;
                let id = w.title_ix.get(du).copied();
                Some(match k {
                    Some(i) => {
                        let x = &self.d.kingdoms[*i];
                        let c_ = x.color.map(|v| v.saturating_add(40));
                        if seats.contains(w.titles[*c as usize].key.as_str()) && x.seat == w.titles[*c as usize].key {
                            (format!("seat{i}"), String::new(), Color32::from_rgb(236, 214, 140), None)
                        } else {
                            (format!("k{i}"), x.name.clone(), Color32::from_rgb(c_[0], c_[1], c_[2]), id)
                        }
                    }
                    None => {
                        // shades of grey so that neighbours can be told apart; land in no set stands out if asked for
                        let h = du.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
                        let g = 74 + (h % 5) as u8 * 7;
                        let c = if self.free && sets.is_none() { Color32::from_rgb(g + 40, g + 26, g - 20) } else { Color32::from_rgb(g, g, g + 5) };
                        (du.clone(), String::new(), c, None)
                    }
                })
            })
            .collect();
    }

    fn touch(&mut self, s: &mut Shared, st: &Stock, c: u32, right: bool) {
        let w = &s.d.w;
        let Some(du) = st.of.get(&c).cloned() else { return s.bad("This county lies in no duchy of the ordinary layout.") };
        let has = self.d.holds(&du);
        let key = w.titles[c as usize].key.clone();
        if right {
            match has {
                Some(i) => {
                    s.ok(format!("{} is the seat of {}", w.name(&key), self.d.kingdoms[i].name));
                    self.d.kingdoms[i].seat = key;
                    self.sel = i;
                }
                None => s.bad("A seat has to lie in a kingdom. Give its duchy to one first."),
            }
            return;
        }
        if self.step != 1 {
            self.sel = has.unwrap_or(self.sel);
            return;
        }
        if self.d.kingdoms.is_empty() {
            return s.bad("Add a kingdom first.");
        }
        if has == Some(self.sel) {
            if self.map.painting {
                return;
            }
            // a click on its own land takes it out; the seat goes with it
            self.d.give(&du, None);
            let k = &mut self.d.kingdoms[self.sel];
            if st.land.get(&du).is_some_and(|v| v.iter().any(|c| w.titles[*c as usize].key == k.seat)) {
                k.seat.clear();
            }
        } else {
            if let Some(o) = has {
                let k = &mut self.d.kingdoms[o];
                if st.land.get(&du).is_some_and(|v| v.iter().any(|c| w.titles[*c as usize].key == k.seat)) {
                    k.seat.clear();
                }
            }
            self.d.give(&du, Some(self.sel));
        }
        self.d.seats(w, st);
    }

    // ---------- the steps

    fn idea(&mut self, ui: &mut Ui, s: &mut Shared, st: &Stock) {
        let mut open = None;
        egui::CollapsingHeader::new(RichText::new("Begin").color(GOLD)).default_open(self.d.kingdoms.is_empty()).show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Empty set").clicked() {
                    open = Some((Draft::default(), false));
                }
                ui.menu_button("Open a draft", |ui| {
                    if self.drafts.is_empty() {
                        ui.label(RichText::new("There are none yet").weak());
                    }
                    for (k, d) in &self.drafts {
                        if ui.button(format!("{}  ({k})", d.name)).clicked() {
                            open = Some((d.clone(), true));
                            ui.close();
                        }
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.file).hint_text("Path of a set file from a fan or a friend").desired_width(340.));
                if ui.button("Open").clicked() {
                    match std::fs::read(self.file.trim().trim_matches('"')).map_err(|e| e.to_string()).and_then(|b| setdraft::read_shared(&b)) {
                        Ok(d) => open = Some((d, false)),
                        Err(e) => s.bad(e),
                    }
                }
            });
            ui.label(RichText::new("Or from the library of historical decisions. Its borders are fitted to our duchies; check them against our timeline.").weak());
            ui.add(egui::TextEdit::singleline(&mut self.find).hint_text("Search the library").desired_width(340.));
            let q = self.find.to_lowercase();
            egui::ScrollArea::vertical().id_salt("library").max_height(260.).show(ui, |ui| {
                for e in self.library.iter().filter(|e| e.land.len() > 1 && (q.is_empty() || format!("{} {} {}", e.name, e.what, e.region).to_lowercase().contains(&q))) {
                    let year = |y: i32| if y < 0 { format!("{} BC", -y) } else { format!("{y} AD") };
                    ui.horizontal(|ui| {
                        if ui.button(&e.name).on_hover_ui(|ui| {
                            ui.set_max_width(420.);
                            for (n, t) in [("", &e.what), ("Source: ", &e.src), ("Use: ", &e.use_), ("Open: ", &e.care), ("Looked up: ", &e.check)] {
                                if !t.is_empty() {
                                    ui.label(format!("{n}{t}"));
                                }
                            }
                        }).clicked() {
                            open = Some((e.draft(), false));
                        }
                        ui.label(RichText::new(format!("{}, {} lands{}", year(e.from), e.land.len(), if e.status == "built" { ", in the mod" } else { "" })).weak());
                    });
                }
            });
        });
        if let Some((d, saved)) = open {
            self.open(d, s, saved);
            return;
        }
        ui.separator();
        let d = &mut self.d;
        egui::Grid::new("idea").num_columns(2).show(ui, |ui| {
            let old = slug(&d.name);
            let own = d.key.is_empty() || d.key == old;
            if edit(ui, "Name", &mut d.name, 320.).on_hover_text("Heading of its decisions, for example Lands of the Balts").changed() && own {
                d.key = slug(&d.name).chars().take(24).collect::<String>().trim_matches('_').into();
            }
            ui.end_row();
            edit(ui, "Key", &mut d.key, 200.).on_hover_text("Stands in every title: k_<key>_<kingdom>. Short is best; it cannot be changed once built.");
            ui.end_row();
            ui.label("Title group");
            ui.horizontal(|ui| {
                let g = st.groups.iter().map(|g| (g.0.clone(), g.1.clone()));
                if choose(ui, "group", &mut d.group, 130., "key", g) {
                    if let Some(g) = st.groups.iter().find(|g| g.0 == d.group) {
                        d.group_name = g.1.clone();
                    }
                }
                ui.add(egui::TextEdit::singleline(&mut d.group_name).desired_width(160.).hint_text("Name"));
            });
            ui.end_row();
            ui.label("Age");
            egui::ComboBox::from_id_salt("era").width(200.).selected_text(st.eras.iter().find(|e| e.0 == d.era).map_or(d.era.as_str(), |e| &e.1)).show_ui(ui, |ui| st.eras.iter().for_each(|e| drop(ui.selectable_value(&mut d.era, e.0.clone(), &e.1))));
            ui.end_row();
            edit(ui, "Opens on", &mut d.date, 100.).on_hover_text("The decisions show from this day on. Sets have no closing date.");
            ui.end_row();
            edit(ui, "Folder", &mut d.folder, 160.).on_hover_text("For its decisions, under 00_Culture");
            ui.end_row();
            ui.label("Decision picture");
            choose(ui, "picture", &mut d.picture, 240., "", st.pictures.iter().map(|p| (p.clone(), String::new())));
            ui.end_row();
            edit(ui, "Made by", &mut d.author, 200.);
            ui.end_row();
        });
        long(ui, "What it is, in one sentence", "The lands of the Baltic tribes, from the Vistula to the Daugava.", &mut d.about, 2);
        long(ui, "Sources", "Where the division is known from", &mut d.sources, 2);
        ui.horizontal(|ui| {
            if ui.button("Copy as a set file").on_hover_text("For others to open: names, land and lore").clicked() {
                ui.ctx().copy_text(serde_json::to_string_pretty(&d.shared()).unwrap_or_default());
                s.ok("The set file is on the clipboard.");
            }
        });
    }

    fn land(&mut self, ui: &mut Ui, s: &mut Shared, st: &Stock) {
        let w = &s.d.w;
        ui.label("Choose a kingdom, then click duchies on the map. A second click takes one out. Hold Shift and drag to paint. A right click sets the seat.");
        ui.horizontal(|ui| {
            if ui.button("Add a kingdom").clicked() {
                let i = self.d.kingdoms.len();
                self.d.kingdoms.push(Kingdom { color: setdraft::colour(i), ..Default::default() });
                self.sel = i;
            }
            if ui.checkbox(&mut self.free, "Show land in no set").changed() {
                self.seen = None;
            }
        });
        let (mut gone, mut up) = (None, None);
        for i in 0..self.d.kingdoms.len() {
            let n = st.counties(&self.d.kingdoms[i]).len();
            let k = &mut self.d.kingdoms[i];
            let on = self.sel == i;
            egui::Frame::group(ui.style()).fill(if on { Color32::from_rgb(52, 46, 32) } else { Color32::TRANSPARENT }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if ui.radio(on, "").clicked() {
                        self.sel = i;
                    }
                    colour_edit(ui, &mut k.color);
                    let old = slug(&k.name);
                    let own = k.key.is_empty() || k.key == old;
                    if ui.add(egui::TextEdit::singleline(&mut k.name).hint_text("Name, for example the Tatars").desired_width(190.)).changed() && own {
                        k.key = slug(&k.name);
                    }
                    ui.label(RichText::new(many(n, "county").replace("countys", "counties")).weak());
                    if ui.small_button("up").clicked() && i > 0 {
                        up = Some(i);
                    }
                    if ui.small_button("Remove").clicked() {
                        gone = Some(i);
                    }
                });
                if on {
                    ui.horizontal(|ui| {
                        ui.label("Key");
                        ui.add(egui::TextEdit::singleline(&mut k.key).desired_width(120.));
                        ui.label(format!("Seat: {}", if k.seat.is_empty() { "none".into() } else { w.name(&k.seat) }));
                    });
                    let mut out = None;
                    ui.horizontal_wrapped(|ui| {
                        for x in &k.duchies {
                            if ui.small_button(format!("{} x", w.name(x))).on_hover_text("Take it out").clicked() {
                                out = Some(x.clone());
                            }
                        }
                    });
                    if let Some(x) = out {
                        k.duchies.retain(|d| *d != x);
                    }
                }
            });
        }
        if let Some(i) = gone {
            let k = self.d.kingdoms.remove(i);
            self.d.need.retain(|n| *n != k.key);
            self.arms.clear();
            self.sel = self.sel.min(self.d.kingdoms.len().saturating_sub(1));
        }
        if let Some(i) = up {
            self.d.kingdoms.swap(i, i - 1);
            self.sel = i - 1;
            self.arms.clear();
        }
        self.noted(ui, 1);
    }

    fn noted(&self, ui: &mut Ui, step: usize) {
        ui.separator();
        for n in self.notes.iter().filter(|n| n.step == step) {
            ui.colored_label(if n.stop { RED } else { GOLD }, format!("{} {}", if n.stop { "Still to do:" } else { "Look at:" }, n.text));
        }
    }

    fn right(&mut self, ui: &mut Ui, s: &mut Shared, st: &Stock) {
        let w = &s.d.w;
        ui.label("Who may use the set without earning it. Others can earn the right in play, or write it into their own people's history.");
        if self.right_kind.is_empty() {
            self.right_kind = "heritage".into();
        }
        let mut gone = None;
        for (i, r) in self.d.right.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("x").clicked() {
                    gone = Some(i);
                }
                ui.label(r.replace(':', ": ").replace('_', " "));
            });
        }
        if let Some(i) = gone {
            self.d.right.remove(i);
        }
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("kind").width(90.).selected_text(cap(&self.right_kind)).show_ui(ui, |ui| ["heritage", "culture", "faith"].iter().for_each(|k| drop(ui.selectable_value(&mut self.right_kind, k.to_string(), cap(k)))));
            let all: Vec<(String, String)> = match self.right_kind.as_str() {
                "heritage" => st.heritages.iter().map(|h| (h.trim_start_matches("heritage_").to_string(), w.text(&format!("{h}_name")).unwrap_or_default())).collect(),
                "culture" => st.cultures.keys().map(|c| (c.clone(), w.text(c).unwrap_or_default())).collect(),
                _ => st.faiths.iter().map(|c| (c.clone(), w.text(c).unwrap_or_default())).collect(),
            };
            choose(ui, "rightkey", &mut self.right_key, 220., "Name or key", all.iter().cloned());
            if ui.add_enabled(all.iter().any(|x| x.0 == self.right_key), egui::Button::new("Add")).clicked() {
                let r = format!("{}:{}", self.right_kind, self.right_key);
                if !self.d.right.contains(&r) {
                    self.d.right.push(r);
                }
                self.right_key.clear();
            }
        });
        let may = self.d.may(Some(w));
        if !may.is_empty() {
            ui.label(RichText::new(may).italics());
        }
        ui.separator();
        ui.label(RichText::new("Words of its own").color(GOLD));
        ui.label(RichText::new("Left empty, the ordinary words stand. Names are yours to decide.").weak());
        egui::Grid::new("words").num_columns(2).show(ui, |ui| {
            for (i, n) in WORDS.iter().enumerate() {
                ui.label(*n);
                ui.add(egui::TextEdit::singleline(&mut self.d.words[i]).desired_width(200.).hint_text(["Kingdom, Land, Diocese ...", "", "", "", "", ""][i]));
                ui.end_row();
            }
        });
        self.noted(ui, 2);
    }

    fn crown(&mut self, ui: &mut Ui, s: &mut Shared, st: &Stock) {
        let w = &s.d.w;
        let mut old = !self.d.crown_title.is_empty();
        ui.label("The great kingdom over the set. A ruler with three of the kingdoms in his realm can take it.");
        if ui.checkbox(&mut old, "Use a great kingdom the mod has already").changed() {
            self.d.crown_title = if old { "e_".into() } else { String::new() };
        }
        egui::Grid::new("crown").num_columns(2).show(ui, |ui| {
            if old {
                ui.label("Title");
                let all: Vec<(String, String)> = w.title_ix.keys().filter(|k| k.starts_with("e_")).map(|k| (k.clone(), w.name(k))).collect();
                choose(ui, "crowntitle", &mut self.d.crown_title, 260., "", all.iter().cloned());
                ui.end_row();
                return;
            }
            edit(ui, "Name", &mut self.d.crown, 240.).on_hover_text("For example Aestia, or the Imazighen");
            ui.end_row();
            edit(ui, "Adjective", &mut self.d.crown_adjective, 200.);
            ui.end_row();
            ui.label("Colour");
            colour_edit(ui, &mut self.d.crown_color);
            ui.end_row();
            ui.label("Capital");
            egui::ComboBox::from_id_salt("crownseat").width(220.).selected_text(w.name(&self.d.crown_seat)).show_ui(ui, |ui| {
                for k in self.d.kingdoms.iter().filter(|k| !k.seat.is_empty()) {
                    ui.selectable_value(&mut self.d.crown_seat, k.seat.clone(), format!("{}, seat of {}", w.name(&k.seat), k.name));
                }
            });
            ui.end_row();
        });
        ui.separator();
        ui.label("One of these has to be among the three (none ticked: any three will do)");
        for k in &self.d.kingdoms {
            let mut on = self.d.need.contains(&k.key);
            if ui.checkbox(&mut on, &k.name).changed() {
                if on { self.d.need.push(k.key.clone()) } else { self.d.need.retain(|n| *n != k.key) }
            }
        }
        let _ = st;
        self.noted(ui, 3);
    }

    fn gift(&mut self, ui: &mut Ui, st: &Stock) {
        ui.label("What a restored kingdom gives its ruler for as long as it stands. It grows with every kingdom, up to a limit.");
        for g in GIFTS {
            let x = g.gift();
            if ui.radio(self.d.gift.modifiers == x.modifiers, g.about).clicked() {
                self.d.gift = Gift { name: std::mem::take(&mut self.d.gift.name), text: std::mem::take(&mut self.d.gift.text), ..x };
            }
        }
        ui.separator();
        ui.collapsing("Set it by hand", |ui| {
            let mut gone = None;
            let mut new = None;
            for (k, v) in &mut self.d.gift.modifiers {
                ui.horizontal(|ui| {
                    if ui.small_button("x").clicked() {
                        gone = Some(k.clone());
                    }
                    ui.label(k);
                    ui.add(egui::DragValue::new(v).speed(0.01));
                });
            }
            if let Some(k) = gone {
                self.d.gift.modifiers.remove(&k);
            }
            ui.horizontal(|ui| {
                let id = ui.id().with("modkey");
                let mut t: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
                let mut all: Vec<&String> = st.modifiers.iter().collect();
                all.sort();
                choose(ui, "modifier", &mut t, 300., "A modifier the mod uses", all.iter().map(|m| (m.to_string(), String::new())));
                if ui.add_enabled(st.modifiers.contains(&t), egui::Button::new("Add")).clicked() {
                    new = Some(std::mem::take(&mut t));
                }
                ui.data_mut(|d| d.insert_temp(id, t));
            });
            if let Some(k) = new {
                self.d.gift.modifiers.insert(k, 0.02);
            }
            ui.horizontal(|ui| {
                ui.label("Icon");
                let mut i: Vec<&String> = st.icons.iter().collect();
                i.sort();
                choose(ui, "icon", &mut self.d.gift.icon, 180., "", i.iter().map(|m| (m.to_string(), String::new())));
                ui.label("Kingdoms that count");
                ui.add(egui::DragValue::new(&mut self.d.gift.most).range(1..=12));
            });
            edit(ui, "In words", &mut self.d.gift.short, 380.);
        });
        self.noted(ui, 4);
    }

    fn heraldry(&mut self, ui: &mut Ui, st: &Stock) {
        ui.label("The set's sign on a band, the same for all its kingdoms, and each kingdom's own emblem below. Arms made by hand in another file win over these.");
        let a = &mut self.d.arms;
        egui::Grid::new("arms").num_columns(2).show(ui, |ui| {
            for (n, v) in [("Band", &mut a.band), ("Sign", &mut a.sign), ("Its second colour", &mut a.second)] {
                ui.label(n);
                egui::ComboBox::from_id_salt(n).selected_text(cap(v)).show_ui(ui, |ui| COLOURS.iter().for_each(|c| drop(ui.selectable_value(v, c.to_string(), cap(c)))));
                ui.end_row();
            }
            ui.label("Emblem");
            choose(ui, "sign", &mut a.emblem, 260., "eagle, sun, ce_, ps_, lux_ ...", st.emblems.keys().map(|k| (k.clone(), String::new())));
            ui.end_row();
            ui.label("Three times");
            let mut three = a.count == 3;
            if ui.checkbox(&mut three, "").changed() {
                a.count = if three { 3 } else { 1 };
            }
            ui.end_row();
        });
        ui.separator();
        self.arms.resize_with(self.d.kingdoms.len(), || None);
        for (k, t) in self.d.kingdoms.iter_mut().zip(&mut self.arms) {
            let now = format!("{:?} {} {:?}", self.d.arms, k.charge, k.color);
            let known = st.emblems.contains_key(&k.charge) || t.is_none();
            if t.as_ref().is_none_or(|t| t.0 != now) && known {
                let p = setdraft::arms_picture(st, &self.d.arms, k, 96);
                let im = egui::ColorImage::from_rgba_unmultiplied([p.w, p.h], p.v.as_flattened());
                *t = Some((now, ui.ctx().load_texture("arms", im, egui::TextureOptions::LINEAR)));
            }
            ui.horizontal(|ui| {
                if let Some((_, t)) = t {
                    ui.add(egui::Image::new(&*t).fit_to_exact_size(vec2(64., 64.)).corner_radius(4.));
                }
                ui.vertical(|ui| {
                    ui.label(RichText::new(&k.name).strong());
                    ui.horizontal(|ui| {
                        choose(ui, &format!("charge{}", k.key), &mut k.charge, 240., "Emblem", st.emblems.keys().map(|k| (k.clone(), String::new())));
                        colour_edit(ui, &mut k.color);
                    });
                });
            });
        }
        self.noted(ui, 5);
    }

    fn texts(&mut self, ui: &mut Ui) {
        ui.label("A serious chronicle in full sentences, with named people, dates and causes. A set is an order somebody could raise, not something that happened: claim no event our timeline lacks.");
        ui.horizontal(|ui| {
            if ui.button("Fill what is missing with plain sentences").on_hover_text("So that the set can be built and looked at; write them well later").clicked() {
                self.d.fill();
            }
            ui.checkbox(&mut self.wide, "Wider");
        });
        let d = &mut self.d;
        for k in &mut d.kingdoms {
            egui::CollapsingHeader::new(RichText::new(if k.name.is_empty() { "A kingdom" } else { &k.name }).strong()).id_salt(("text", &k.key)).default_open(false).show(ui, |ui| {
                ui.horizontal(|ui| drop(edit(ui, "Adjective", &mut k.adjective, 200.)));
                long(ui, "Lore, one sentence under the title", "Five hills with their forts stand in a row above the Neris at Kernavė, and the dukes of the Lithuanians are counted from there.", &mut k.lore, 2);
                long(ui, "First words of its decision", "Two or three sentences on the land and its people", &mut k.text, 3);
            });
        }
        egui::CollapsingHeader::new(RichText::new("The crown").strong()).default_open(true).show(ui, |ui| {
            egui::Grid::new("crowntexts").num_columns(2).show(ui, |ui| {
                edit(ui, "Heading", &mut d.throne, 300.).on_hover_text("Group of the crown decision, for example Throne of the Balts");
                ui.end_row();
                edit(ui, "Decision", &mut d.crown_decision, 300.).on_hover_text("For example Take the High Kingship of the Balts");
                ui.end_row();
                edit(ui, "Button", &mut d.crown_confirm, 300.);
                ui.end_row();
            });
            long(ui, "Its text", "Who ruled all this before, why it broke apart, and what three of its lands would mean", &mut d.crown_text, 4);
            long(ui, "When one realm holds the whole set", "", &mut d.done, 2);
        });
        egui::CollapsingHeader::new(RichText::new("Strangers and the gift").strong()).default_open(true).show(ui, |ui| {
            ui.horizontal(|ui| drop(edit(ui, "Its peoples", &mut d.peoples, 260.).on_hover_text("For example the Balts")));
            long(ui, "When a stranger earns the right", "", &mut d.join_text, 2);
            ui.horizontal(|ui| drop(edit(ui, "Name of the gift", &mut d.gift.name, 260.)));
            long(ui, "Its text", "", &mut d.gift.text, 2);
        });
        self.noted(ui, 6);
    }

    fn finish(&mut self, ui: &mut Ui, s: &mut Shared, st: &Arc<Stock>) {
        let stops = self.notes.iter().filter(|n| n.stop).count();
        ui.label(RichText::new(if stops == 0 { "Ready to build".into() } else { format!("{} still to do", many(stops, "thing")) }).size(16.).color(if stops == 0 { GREEN } else { RED }));
        let mut go = None;
        for n in &self.notes {
            ui.horizontal_wrapped(|ui| {
                if ui.link(STEPS[n.step]).clicked() {
                    go = Some(n.step);
                }
                ui.colored_label(if n.stop { RED } else { GOLD }, &n.text);
            });
        }
        if let Some(i) = go {
            self.step = i;
        }
        egui::CollapsingHeader::new(RichText::new("Who could restore its kingdoms").color(GOLD)).default_open(true).show(ui, |ui| {
            for r in &self.reach {
                ui.label(RichText::new(format!("{}: {} counties, {} and the seat needed", r.kingdom, r.counties, r.needed)).strong());
                for (start, who, n, can, right) in &r.at {
                    let t = format!("    {start}: {who}, {n}{}{}", if *can { ", at once" } else { "" }, if *right { "" } else { ", has no right" });
                    ui.label(if *can && *right { RichText::new(t).color(GREEN) } else { RichText::new(t).weak() });
                }
            }
        });
        ui.separator();
        ui.label("Building runs the tools that made the other sets, on two copies of the mod, and takes two to three minutes. It shows what the set changes; nothing is written yet.");
        if self.build.is_some() {
            let v = self.said.lock().unwrap().clone();
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("{}   ({} of about 20)", v.last().map_or("", |x| x), v.len()));
            });
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
            return;
        }
        if self.write.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Writing");
            });
            return;
        }
        if ui.add_enabled(stops == 0, egui::Button::new(RichText::new("Build on a copy").strong())).clicked() && self.keep(s) {
            self.said = Default::default();
            self.built = None;
            self.sure = false;
            let (d, st, x, said, ctx) = (s.d.clone(), st.clone(), self.d.clone(), self.said.clone(), ui.ctx().clone());
            self.build = job(ui.ctx(), move || {
                setbuild::build(&d.w, &st, &x, &|t| {
                    said.lock().unwrap().push(t);
                    ctx.request_repaint();
                })
            });
        }
        let Some((_, b)) = &self.built else { return };
        ui.separator();
        b.stops.iter().for_each(|x| drop(ui.colored_label(RED, format!("Stops it: {x}"))));
        b.notes.iter().for_each(|x| drop(ui.label(x)));
        let bad = b.new_faults.iter().filter(|i| i.level != "info").count();
        ui.colored_label(if bad > 0 { GOLD } else { GREEN }, many(bad, "new fault"));
        b.new_faults.iter().filter(|i| i.level != "info").take(30).for_each(|i| drop(ui.label(format!("    {} ({}) {}", i.key, i.kind.replace('_', " "), i.text))));
        let n = b.files.len();
        if b.stops.is_empty() && n > 0 {
            let p = s.d.w.project();
            ui.horizontal_wrapped(|ui| {
                if self.sure {
                    ui.label(RichText::new(format!("Write {} into {}{} and the workspace?", many(n, "file"), p.mod_path.file_name().unwrap_or_default().to_string_lossy(), Some(write::branch(p)).filter(|b| !b.is_empty()).map_or(String::new(), |b| format!(", branch {b}")))).strong());
                    if ui.button("No").clicked() {
                        self.sure = false;
                    }
                    if ui.button(RichText::new("Yes, write").color(GOLD)).clicked() {
                        self.sure = false;
                        let (d, (x, b)) = (s.d.clone(), self.built.take().unwrap());
                        self.write = job(ui.ctx(), move || setbuild::apply(d.w.project(), &x, &b));
                    }
                } else if ui.button(RichText::new("Write to the mod").strong()).clicked() {
                    self.sure = true;
                }
            });
        }
        let Some((_, b)) = &self.built else { return };
        egui::CollapsingHeader::new(many(b.files.len(), "file")).default_open(true).show(ui, |ui| {
            for f in &b.files {
                let (new, n) = (f.before.is_none(), f.after.len() as i64 - f.before.as_ref().map_or(0, |b| b.len() as i64));
                ui.label(RichText::new(format!("{} {}  ({}{} KB)", if new { "new" } else { "   " }, f.path, if n >= 0 { "+" } else { "" }, n / 1024)).monospace().size(11.));
            }
        });
        ui.label(RichText::new("After writing: one ck3-tiger run, the load order check, and a look in the game.").weak());
    }
}
