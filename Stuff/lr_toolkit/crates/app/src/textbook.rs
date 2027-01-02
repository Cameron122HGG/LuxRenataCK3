//! The page "Lore texts": what the game itself tells, to read and to change. What is changed waits in drafts/texts.json.
use crate::{GOLD, GREEN, RED, Shared, pages::{Job, head, job, many, place, table}};
use eframe::egui;
use egui::{RichText, Ui};
use lrt_core::{loreedit::Note, loretext::*, write, *};
use std::sync::Arc;

#[derive(Default)]
pub struct Book {
    texts: Option<Arc<Texts>>,
    job: Job<Texts>,
    fail: Option<String>,
    find: String,
    /// Which kind; none: all but the rest.
    kind: Option<usize>,
    missing: bool,
    /// What is missing: for which kind and date, and the list.
    gaps: Option<(usize, Date, Vec<(String, String, String)>)>,
    hits: Option<(String, Vec<usize>)>,
    pub sel: Option<String>,
    /// The field, and whose text stands in it.
    field: (String, String),
    edits: Vec<Edit>,
    notes: Vec<Note>,
    others: Vec<Note>,
    review: bool,
    build: Job<Built>,
    built: Option<Built>,
    write: Job<write::Record>,
    sure: bool,
    sure_drop: bool,
    /// A timeline entry the reader wants to see.
    pub entry: Option<String>,
}

impl Book {
    pub fn load(&mut self, s: &Project) {
        (self.texts, self.job, self.fail, self.hits, self.gaps) = (None, None, None, None, None);
        match load_drafts(s) {
            Ok(v) => self.edits = v,
            Err(e) => self.fail = Some(e),
        }
        self.review &= !self.edits.is_empty();
        self.field.0.clear();
        (self.built, self.build, self.sure) = (None, None, false);
    }
    pub fn open(&mut self, key: String) {
        (self.sel, self.review) = (Some(key), false);
    }

    fn changed(&mut self, s: &mut Shared) {
        if let Some(t) = &self.texts {
            self.notes = t.check(&s.d.w, &self.edits);
        }
        (self.built, self.build, self.sure) = (None, None, false);
        if let Err(e) = save_drafts(s.d.w.project(), &self.edits) {
            s.bad(e);
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, s: &mut Shared) {
        if self.texts.is_none() && self.job.is_none() && self.fail.is_none() {
            let d = s.d.clone();
            self.job = job(ui.ctx(), move || Texts::load(&d.w));
        }
        if let Some(r) = self.job.as_ref().and_then(|r| r.try_recv().ok()) {
            self.job = None;
            match r {
                Ok(t) => {
                    self.others = t.rebase(&mut self.edits);
                    self.texts = Some(Arc::new(t));
                    self.changed(s);
                }
                Err(e) => self.fail = Some(e),
            }
        }
        if let Some(r) = self.build.as_ref().and_then(|r| r.try_recv().ok()) {
            self.build = None;
            match r {
                Ok(b) => self.built = Some(b),
                Err(e) => s.bad(e),
            }
        }
        if let Some(r) = self.write.as_ref().and_then(|r| r.try_recv().ok()) {
            self.write = None;
            match r {
                Ok(r) => {
                    s.ok(format!("{} written. Backup: {}", many(r.files.len(), "file"), r.folder.display()));
                    (self.review, s.reload) = (false, true);
                }
                Err(e) => s.bad(e),
            }
        }
        head(ui, "Lore texts", "What the game tells about titles, peoples, rulers and places. A change goes into the mod and into the tool that wrote the text.");
        if let Some(e) = &self.fail {
            ui.colored_label(RED, e);
        }
        let Some(t) = self.texts.clone() else {
            if self.fail.is_none() {
                ui.spinner();
            }
            return;
        };
        ui.horizontal_wrapped(|ui| {
            let old = (self.kind, self.missing);
            egui::ComboBox::from_id_salt("text_kind").selected_text(self.kind.map_or("Every kind", |k| &t.kinds[k].name)).width(230.).height(460.).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.kind, None, "Every kind");
                for (i, k) in t.kinds.iter().enumerate() {
                    ui.selectable_value(&mut self.kind, Some(i), &k.name).on_hover_text(&k.seen);
                }
            });
            if ui.add(egui::TextEdit::singleline(&mut self.find).id(egui::Id::new("text_find")).hint_text("Words, a name or a key").desired_width(260.)).changed() {
                self.hits = None;
            }
            let open = self.kind.is_some_and(|k| !t.kinds[k].wired.is_empty());
            self.missing &= open;
            ui.add_enabled(open, egui::Checkbox::new(&mut self.missing, "Those without one yet")).on_hover_text("Great kingdoms, empires and peoples of the chosen date that have no text of this kind").on_disabled_hover_text("For title lines, long histories and peoples: only those can be added");
            if old != (self.kind, self.missing) {
                self.hits = None;
            }
            ui.separator();
            let n = self.edits.len();
            let w = if n == 0 { RichText::new("No changes waiting") } else { RichText::new(format!("{} waiting", many(n, "change"))).color(GOLD) };
            if ui.add_enabled(n > 0 || self.review, egui::Button::new(w).selected(self.review)).on_hover_text("See them, and write them").clicked() {
                self.review = !self.review;
            }
            if self.build.is_some() || self.write.is_some() {
                ui.spinner();
            }
        });
        egui::Panel::right("text_one").default_size(560.).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.add_space(8.);
                ui.set_max_width(ui.available_width() - 12.);
                match self.sel.clone() {
                    Some(k) => self.one(ui, s, &t, &k),
                    None => drop(ui.label(RichText::new("Nothing chosen").weak())),
                }
            });
        });
        if self.review { self.waiting(ui, s, &t) } else { self.list(ui, s, &t) }
    }

    fn list(&mut self, ui: &mut Ui, s: &Shared, t: &Texts) {
        let q: Vec<String> = self.find.to_lowercase().split_whitespace().map(String::from).collect();
        let mut pick = None;
        if let Some(k) = self.kind.filter(|_| self.missing) {
            if self.gaps.as_ref().is_none_or(|g| (g.0, g.1) != (k, s.date)) {
                self.gaps = Some((k, s.date, t.missing(&s.d.w, &s.state, k)));
            }
            let v: Vec<_> = self.gaps.as_ref().unwrap().2.iter().filter(|g| { let x = format!("{} {}", g.0, g.1).to_lowercase(); q.iter().all(|q| x.contains(q)) }).collect();
            ui.label(RichText::new(format!("{} at {} without one, the largest first. Click one to write it.", v.len(), s.date)).weak());
            table(ui, "text_gaps", &[("Name", 230.), ("Key", 260.), ("", 300.)], v.len(), |ui, r, c| {
                let (key, name, why) = v[r];
                match c {
                    0 => {
                        let mut x = RichText::new(name);
                        if self.edits.iter().any(|e| e.key == *key) {
                            x = x.color(GOLD);
                        }
                        if ui.selectable_label(self.sel.as_ref() == Some(key), x).clicked() {
                            pick = Some(key.clone());
                        }
                    }
                    1 => drop(ui.label(RichText::new(key).weak())),
                    _ => drop(ui.label(why)),
                }
            });
        } else {
            let id = self.find.clone();
            if self.hits.as_ref().is_none_or(|h| h.0 != id) {
                let fits = |x: &Text| {
                    let y = format!("{} {} {}", x.key, x.label, x.raw).to_lowercase();
                    q.iter().all(|q| y.contains(q))
                };
                let v = (0..t.all.len()).filter(|i| { let x = &t.all[*i]; self.kind.map_or(!t.kinds[x.kind].rest, |k| x.kind == k) && fits(x) }).collect();
                self.hits = Some((id, v));
            }
            let v = &self.hits.as_ref().unwrap().1;
            let new: Vec<&Edit> = self.edits.iter().filter(|e| t.get(&e.key).is_none() && (self.kind.is_none() || t.kind_of(&e.key) == self.kind)).collect();
            ui.label(RichText::new(many(v.len(), "text")).weak());
            table(ui, "texts", &[("About", 200.), ("Kind", 150.), ("Text", 400.)], v.len() + new.len(), |ui, r, c| {
                let (key, label, kind) = if r < new.len() { (&new[r].key, t.subject(&s.d.w, &new[r].key), t.kind_of(&new[r].key)) } else { let x = &t.all[v[r - new.len()]]; (&x.key, x.label.clone(), Some(x.kind)) };
                let change = self.edits.iter().find(|e| e.key == *key);
                match c {
                    0 => {
                        let mut x = RichText::new(label);
                        if let Some(e) = change {
                            x = x.color(GOLD);
                            if e.now.is_empty() {
                                x = x.strikethrough();
                            }
                        }
                        if ui.selectable_label(self.sel.as_ref() == Some(key), x).on_hover_text(key).clicked() {
                            pick = Some(key.clone());
                        }
                    }
                    1 => drop(ui.label(RichText::new(kind.map_or("", |k| &t.kinds[k].name)).weak())),
                    _ => drop(ui.add(egui::Label::new(shown(&s.d.w, t.now(&self.edits, key)).replace('\n', " ").chars().take(260).collect::<String>()).truncate())),
                }
            });
        }
        if pick.is_some() {
            self.sel = pick;
        }
    }

    fn one(&mut self, ui: &mut Ui, s: &mut Shared, t: &Texts, key: &str) {
        let x = t.get(key);
        let Some(kind) = t.kind_of(key) else {
            ui.label(format!("{key} is none of the lore texts."));
            return;
        };
        let k = &t.kinds[kind];
        ui.label(RichText::new(t.subject(&s.d.w, key)).size(18.).color(GOLD));
        ui.label(&k.name);
        ui.label(RichText::new(&k.seen).weak());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(key).weak().monospace());
            if let Some(x) = x {
                place(ui, s, &format!("{}:{}", x.file, x.line));
            }
        });
        // the other texts of the same title or people
        let subject = about(key, &k.wired);
        ui.horizontal_wrapped(|ui| {
            for (o, name) in subject.iter().flat_map(|a| [(format!("{a}_lore"), "the line"), (format!("{a}_lore_long"), "the long history"), (format!("LR_lore_{a}_short"), "the short line"), (format!("LR_lore_{a}_long"), "the long text")]).filter(|(o, _)| o != key && (o.starts_with("LR_lore_") == key.starts_with("LR_lore_"))) {
                let there = !t.now(&self.edits, &o).is_empty();
                if (there || (about(&o, "title_line").is_none() || s.d.w.title(subject.as_ref().unwrap()).is_some())) && ui.link(if there { format!("See {name}") } else { format!("Write {name}") }).clicked() {
                    self.sel = Some(o);
                }
            }
        });
        for e in s.d.lore.iter().filter(|e| !e.out() && e.found.iter().any(|f| f.texts.iter().any(|x| x == key))).take(6) {
            if ui.link(format!("In the timeline: {}, {}", e.label, e.title)).clicked() {
                self.entry = Some(e.id.clone());
            }
        }
        ui.add_space(6.);
        let now = t.now(&self.edits, key).to_string();
        let change = self.edits.iter().position(|e| e.key == key);
        if self.field.0 != key || t.edit(key, &self.field.1).now != now {
            self.field = (key.into(), to_eye(&now));
        }
        let goes = change.is_some() && now.is_empty();
        if goes {
            ui.colored_label(GOLD, "This text will be taken out.");
        } else if x.is_none() && now.is_empty() {
            ui.colored_label(GOLD, "There is no such text yet. Write it here.");
        }
        let rows = if k.wired == "title_line" || key.ends_with("_short") { 3 } else { 10 };
        let mut next = None;
        if ui.add(egui::TextEdit::multiline(&mut self.field.1).id(egui::Id::new("text_field")).desired_width(f32::INFINITY).desired_rows(rows)).changed() {
            next = Some(t.edit(key, &self.field.1));
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} letters", now.chars().count())).weak());
            if change.is_some() && ui.button(if x.is_none() { "Throw it away" } else { "Forget my changes" }).clicked() {
                let was = x.map_or(String::new(), |x| x.raw.clone());
                next = Some(Edit { key: key.into(), was: was.clone(), now: was });
                self.field.0.clear();
            }
            if x.is_some() && !goes && !k.wired.is_empty() && ui.button("Take it out").on_hover_text("The window then shows nothing in its place").clicked() {
                next = Some(t.edit(key, ""));
                self.field.0.clear();
            }
        });
        for n in self.notes.iter().chain(&self.others).filter(|n| n.id == key) {
            ui.colored_label(if n.stop { RED } else { GOLD }, format!("{} {}", if n.stop { "Still to do:" } else { "Look at:" }, n.text));
        }
        if now.contains(['[', '$', '#', '@']) {
            ui.label(RichText::new("[...], $...$ and # marks are names, links and lettering the game fills in. Leave them as they are, or move them whole.").weak());
        }
        if !now.is_empty() {
            ui.add_space(6.);
            ui.label(RichText::new("As the player reads it").color(GOLD));
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(shown(&s.d.w, &now)).selectable(true));
            });
        }
        if let Some(x) = x.filter(|x| change.is_some() && x.raw != now) {
            ui.add_space(6.);
            ui.collapsing("What it says now in the mod", |ui| ui.add(egui::Label::new(to_eye(&x.raw)).selectable(true)));
        }
        if let Some(e) = next {
            keep(&mut self.edits, e);
            self.changed(s);
        }
    }

    fn waiting(&mut self, ui: &mut Ui, s: &mut Shared, t: &Arc<Texts>) {
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let stops = self.notes.iter().chain(&self.others).filter(|n| n.stop).count();
            let busy = self.build.is_some() || self.write.is_some();
            let mut drop_all = false;
            ui.horizontal(|ui| {
                if ui.add_enabled(stops == 0 && !busy && !self.edits.is_empty(), egui::Button::new(RichText::new("See what it changes").strong())).on_hover_text("In the mod, and in the tools that wrote the texts").clicked() {
                    let (d, t, v) = (s.d.clone(), t.clone(), self.edits.clone());
                    (self.built, self.sure) = (None, false);
                    self.build = job(ui.ctx(), move || build(&d.w, &t, &v));
                }
                if self.sure_drop {
                    ui.label("Forget all of them?");
                    if ui.button("No").clicked() {
                        self.sure_drop = false;
                    }
                    drop_all = ui.button(RichText::new("Yes, forget").color(GOLD)).clicked();
                } else if ui.add_enabled(!busy, egui::Button::new("Forget all")).clicked() {
                    self.sure_drop = true;
                }
            });
            if drop_all {
                (self.edits, self.sure_drop, self.review) = (vec![], false, false);
                self.changed(s);
                return;
            }
            if let Some(b) = &self.built {
                let n = many(b.files.len(), "file");
                for x in b.notes.iter().filter(|x| !self.notes.contains(x)) {
                    ui.colored_label(GOLD, format!("Look at: {}: {}", x.id, x.text));
                }
                let mut go = false;
                ui.horizontal_wrapped(|ui| {
                    if !self.sure {
                        self.sure = ui.button(RichText::new("Write to the mod").strong()).clicked();
                        return;
                    }
                    let p = s.d.w.project();
                    let br = Some(write::branch(p)).filter(|b| !b.is_empty()).map_or(String::new(), |b| format!(", branch {b}"));
                    ui.label(RichText::new(format!("Write {n} into {}{br} and the workspace?", p.mod_path.file_name().unwrap_or_default().to_string_lossy())).strong());
                    if ui.button("No").clicked() {
                        self.sure = false;
                    }
                    go = ui.button(RichText::new("Yes, write").color(GOLD)).clicked();
                });
                for f in &b.files {
                    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
                    let d = write::diff(&f.before.as_deref().map(text).unwrap_or_default(), &text(&f.after));
                    let n = |c: char| d.iter().filter(|l| l.0 == c).count();
                    let (path, tool) = f.path.strip_prefix(write::WORKSPACE).map_or((f.path.as_str(), false), |p| (p, true));
                    ui.collapsing(format!("{}{path}  +{} -{}", if tool { "tool: " } else { "" }, n('+'), n('-')), |ui| {
                        for (c, l, t) in d.iter().filter(|l| l.0 != ' ').take(120) {
                            ui.label(RichText::new(format!("{l:>5} {c} {}", t.trim_end())).monospace().size(11.).color(if *c == '+' { GREEN } else { RED }));
                        }
                    });
                }
                if go {
                    self.sure = false;
                    let (d, b) = (s.d.clone(), self.built.take().unwrap());
                    self.write = job(ui.ctx(), move || apply(d.w.project(), &b));
                }
                ui.separator();
            }
            let mut pick = None;
            for x in &self.edits {
                ui.add_space(4.);
                let what = if x.was.is_empty() { "new" } else if x.now.is_empty() { "goes" } else { "changed" };
                if ui.selectable_label(self.sel.as_ref() == Some(&x.key), RichText::new(format!("{}  ({}, {what})", t.subject(&s.d.w, &x.key), t.kind_of(&x.key).map_or("", |k| &t.kinds[k].name))).color(GOLD)).on_hover_text(&x.key).clicked() {
                    pick = Some(x.key.clone());
                }
                let mut j = egui::text::LayoutJob::default();
                j.wrap.max_width = ui.available_width() - 10.;
                let font = egui::TextStyle::Body.resolve(ui.style());
                for (c, w) in words(&to_eye(&x.was), &to_eye(&x.now)) {
                    let color = match c { '+' => GREEN, '-' => RED, _ => ui.visuals().text_color() };
                    let strike = if c == '-' { egui::Stroke::new(1., RED) } else { egui::Stroke::NONE };
                    j.append(&w, 0., egui::TextFormat { font_id: font.clone(), color, strikethrough: strike, ..Default::default() });
                }
                ui.label(j);
                for n in self.notes.iter().chain(&self.others).filter(|n| n.id == x.key) {
                    ui.colored_label(if n.stop { RED } else { GOLD }, format!("    {} {}", if n.stop { "Still to do:" } else { "Look at:" }, n.text));
                }
            }
            if pick.is_some() {
                self.sel = pick;
            }
            ui.add_space(8.);
            ui.label(RichText::new("The game must be closed to write. Names and links that are new need one ck3-tiger run or a look in the game.").weak());
        });
    }
}
