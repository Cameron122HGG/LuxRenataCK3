//! The page "Timeline and lore": reading the timeline, and changing it. What is changed waits in drafts/lore.json until it is written.
use crate::{Data, GOLD, GREEN, Page, RED, Shared, pages::{Job, head, job, many, place, table}};
use eframe::egui;
use egui::{RichText, Ui};
use lrt_core::{lore::Entry, loreedit::*, write, *};
use std::sync::Arc;

#[derive(Default)]
pub struct Lore {
    pub find: String,
    pub untold: bool,
    source: String,
    /// Show what was set aside.
    out: bool,
    sel: Option<String>,
    book: Option<Arc<Book>>,
    fail: Option<String>,
    edits: Vec<Edit>,
    /// What others changed under a waiting change.
    others: Vec<Note>,
    notes: Vec<Note>,
    editing: bool,
    /// The year as it is being typed, and for which entry.
    year: (String, String),
    places: Option<Arc<Places>>,
    places_job: Job<Places>,
    kind: String,
    key: String,
    hits: (String, Vec<(String, String)>),
    rep: String,
    region: String,
    from: String,
    /// The waiting changes stand where the table stood.
    review: bool,
    diff: Option<Result<Vec<Diff>, String>>,
    build: Job<Built>,
    built: Option<Built>,
    write: Job<write::Record>,
    sure: bool,
    sure_drop: bool,
    /// A note the reader wants to write: about, title.
    pub note: Option<(Vec<String>, String)>,
    /// A text of the game the reader wants to change.
    pub text: Option<String>,
}
/// A kind of place in the mod, in words.
fn says(kind: &str) -> String {
    if kind == "loc" { "text".into() } else { kind.replace('_', " ") }
}

/// What the document says, with room for long passages.
fn wording(ui: &mut Ui, e: &Entry) {
    egui::ScrollArea::vertical().id_salt("lore_doc").max_height(190.).show(ui, |ui| {
        ui.add(egui::Label::new(RichText::new(&e.text).italics()).selectable(true));
    });
}

type Diff = (String, Vec<(char, usize, String)>);

impl Lore {
    pub fn load(&mut self, d: &Data) {
        let p = d.w.project();
        (self.book, self.fail) = match Book::load(p) {
            Ok(b) => (Some(Arc::new(b)), None),
            Err(e) => (None, Some(e)),
        };
        match load_drafts(p) {
            Ok(v) => self.edits = v,
            Err(e) => self.fail = Some(e),
        }
        self.places = None;
        self.places_job = None;
        self.others = self.book.clone().map_or(vec![], |b| b.rebase(&mut self.edits));
        self.changed();
        self.review &= !self.edits.is_empty();
    }

    fn changed(&mut self) {
        self.notes = self.book.as_ref().map_or(vec![], |b| b.check(&self.edits, None));
        (self.built, self.diff, self.sure, self.build) = (None, None, false, None);
        self.year.0.clear();
    }

    fn keep(&mut self, s: &mut Shared, x: Edit) {
        keep(&mut self.edits, x);
        self.changed();
        if let Err(e) = save_drafts(s.d.w.project(), &self.edits) {
            s.bad(e);
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, s: &mut Shared) {
        if let Some(r) = self.build.as_ref().and_then(|r| r.try_recv().ok()) {
            self.build = None;
            match r {
                Ok(b) if b.files.is_empty() => s.ok(format!("{}. The timeline says all this already.", b.count)),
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
        if let Some(Ok(p)) = self.places_job.as_ref().and_then(|r| r.try_recv().ok()) {
            (self.places, self.places_job) = (Some(Arc::new(p)), None);
        }
        let Some(b) = self.book.clone() else {
            head(ui, "Timeline and lore", "");
            ui.colored_label(RED, self.fail.as_deref().unwrap_or("There is no timeline."));
            return;
        };
        let told = b.entries.iter().filter(|e| !e.untold && !e.out()).count();
        head(ui, "Timeline and lore", &format!("{} entries; {told} are told somewhere in the mod. Click one to read or change it.", b.entries.len()));
        if let Some(e) = &self.fail {
            ui.colored_label(RED, e);
        }
        let busy = self.build.is_some() || self.write.is_some();
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.find).hint_text("Words, a region, an age or a year").desired_width(260.));
            egui::ComboBox::from_id_salt("lore_source").selected_text(if self.source.is_empty() { "Every source" } else { b.source_name(&self.source) }).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.source, String::new(), "Every source");
                for x in &b.sources {
                    ui.selectable_value(&mut self.source, x.id.clone(), &x.name);
                }
            });
            ui.checkbox(&mut self.untold, "Only what the mod does not tell");
            ui.checkbox(&mut self.out, "Also what was set aside");
        });
        ui.horizontal_wrapped(|ui| {
            let open = b.shut.is_none();
            if self.from.is_empty() {
                self.from = TEAM.0.into();
            }
            if ui.add_enabled(open, egui::Button::new("New entry")).on_hover_text("An entry that stands in none of the documents").clicked() {
                let y = self.sel.as_ref().and_then(|i| b.now(&self.edits, i)).map_or_else(|| s.d.w.project().calendar.to_real(s.date.0), |f| f.year);
                let x = b.new_entry(&self.edits, &self.from, y);
                (self.sel, self.editing, self.review) = (Some(x.id.clone()), true, false);
                self.keep(s, x);
            }
            egui::ComboBox::from_id_salt("lore_from").selected_text(format!("for: {}", b.source_name(&self.from))).show_ui(ui, |ui| {
                for x in &b.open {
                    ui.selectable_value(&mut self.from, x.clone(), b.source_name(x));
                }
            });
            ui.separator();
            let n = self.edits.len();
            let t = if n == 0 { RichText::new("No changes waiting") } else { RichText::new(format!("{} waiting", many(n, "change"))).color(GOLD) };
            if ui.add_enabled(n > 0 || self.review, egui::Button::new(t).selected(self.review)).on_hover_text("See them, and write them").clicked() {
                self.review = !self.review;
            }
            ui.separator();
            if ui.add_enabled(!busy && n == 0, egui::Button::new("Look through the mod again")).on_hover_text("Finds anew which texts, titles and events tell each entry. About ten seconds.").on_disabled_hover_text("Writing the changes does this too").clicked() {
                self.start(ui, s);
            }
            if busy {
                ui.spinner();
                ui.label(if self.write.is_some() { "Writing" } else { "The timeline's builder runs on a copy, about ten seconds" });
            }
        });
        if let Some(t) = &b.shut {
            ui.colored_label(GOLD, t);
        }
        if self.edits.is_empty() && self.built.is_some() {
            self.ask(ui, s);
        }
        egui::Panel::right("lore_one").default_size(500.).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.add_space(8.);
                ui.set_max_width(ui.available_width() - 12.);
                match self.sel.clone() {
                    Some(i) => self.one(ui, s, &b, &i),
                    None => drop(ui.label(RichText::new("Nothing chosen").weak())),
                }
            });
        });
        if self.review { self.waiting(ui, s, &b) } else { self.list(ui, s, &b) }
    }

    fn list(&mut self, ui: &mut Ui, s: &Shared, b: &Book) {
        let q = self.find.to_lowercase();
        let cal = &s.d.w.project().calendar;
        let mut v: Vec<(Form, Option<&Entry>, &str)> = b.entries.iter().map(|e| (b.now(&self.edits, &e.id).unwrap_or_else(|| Form::of(e)), Some(e), e.id.as_str())).collect();
        v.extend(self.edits.iter().filter(|x| x.was.is_none()).filter_map(|x| Some((x.now.clone()?, None, x.id.as_str()))));
        v.retain(|(f, e, id)| {
            let mine = self.edits.iter().any(|x| x.id == *id);
            let out = !f.aside.is_empty() || e.is_some_and(|e| e.out());
            let words = || format!("{id} {} {} {} {} {}", f.title, f.summary, cal.label(cal.to_game(f.year)), e.map_or("", |e| &e.era), f.regions.join(" ")).to_lowercase();
            mine || ((self.out || !out) && (!self.untold || e.is_some_and(|e| e.untold)) && (self.source.is_empty() || f.source == self.source) && (q.is_empty() || words().contains(&q) || e.is_some_and(|e| e.text.to_lowercase().contains(&q))))
        });
        v.sort_by_key(|x| x.0.year);
        let mut pick = None;
        table(ui, "lore", &[("Year", 80.), ("Told", 44.), ("Entry", 500.), ("Region", 130.)], v.len(), |ui, r, c| {
            let (f, e, id) = &v[r];
            let change = self.edits.iter().find(|x| x.id == *id);
            let out = !f.aside.is_empty() || e.is_some_and(|e| e.out());
            match c {
                0 => drop(ui.label(cal.label(cal.to_game(f.year)))),
                1 => drop(ui.label(if e.is_none_or(|e| e.found.is_empty()) { "" } else { "yes" })),
                2 => {
                    let t = if f.title.is_empty() { "(no title yet)" } else { &f.title };
                    let mut t = RichText::new(t);
                    if change.is_some() {
                        t = t.color(GOLD);
                    } else if out {
                        t = t.weak();
                    }
                    if out || change.is_some_and(|x| x.now.is_none()) {
                        t = t.strikethrough();
                    }
                    if ui.selectable_label(self.sel.as_deref() == Some(*id), t).clicked() {
                        pick = Some(id.to_string());
                    }
                }
                _ => drop(ui.label(f.regions.join(", "))),
            }
        });
        if let Some(i) = pick {
            self.choose(i);
        }
    }
    pub fn open(&mut self, i: String) {
        (self.review, self.editing) = (false, false);
        self.choose(i);
    }
    fn choose(&mut self, i: String) {
        if self.sel.as_ref() != Some(&i) {
            self.year.0.clear();
            self.rep.clear();
        }
        self.sel = Some(i);
    }

    /// One entry, to read or to change.
    fn one(&mut self, ui: &mut Ui, s: &mut Shared, b: &Book, id: &str) {
        let e = b.entry(id);
        let Some(x) = self.edits.iter().find(|x| x.id == id).cloned().or_else(|| b.edit(id)) else {
            self.sel = None;
            return;
        };
        let cal = s.d.w.project().calendar.clone();
        let waits = x.was != x.now;
        let own = e.is_none_or(|e| e.text.is_empty());
        let Some(f) = &x.now else {
            ui.label(RichText::new(x.was.as_ref().map_or("", |f| &f.title)).size(18.).strikethrough());
            ui.label("This entry will be taken out.");
            if ui.button("Keep it after all").clicked() {
                let was = x.was.clone();
                self.keep(s, Edit { now: was, ..x });
            }
            return;
        };
        let game = cal.to_game(f.year);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(if f.title.is_empty() { "(no title yet)" } else { &f.title }).size(18.).color(GOLD));
        });
        ui.label(format!("{}, year {game} in the mod   ({id})", cal.label(game)));
        let mut next = None;
        ui.horizontal_wrapped(|ui| {
            let t = if self.editing { "Done" } else { "Change this entry" };
            if ui.add_enabled(b.shut.is_none(), egui::Button::new(t)).clicked() {
                self.editing = !self.editing;
            }
            if waits && ui.button(if x.was.is_none() { "Throw this entry away" } else { "Forget my changes" }).clicked() {
                next = Some(Edit { now: x.was.clone(), ..x.clone() });
            }
            if self.editing && own && x.was.is_some() && ui.button("Take it out").clicked() {
                next = Some(Edit { now: None, ..x.clone() });
            }
            if ui.button("Map at this date").clicked() {
                s.set_date(Date(game, 1, 1));
                s.goto = Some(Page::Map);
            }
            if ui.button("Note").clicked() {
                self.note = Some((vec![id.into(), cal.label(game)], f.title.clone()));
                s.goto = Some(Page::Notes);
            }
        });
        if !self.editing {
            self.said(ui, id);
        }
        ui.add_space(6.);
        if let Some(n) = next {
            self.keep(s, n);
            return;
        }
        if self.editing && b.shut.is_none() {
            let mut y = x.clone();
            self.fields(ui, s, b, e, id, y.now.as_mut().unwrap(), own);
            if y != x {
                let keep_year = std::mem::take(&mut self.year);
                self.keep(s, y);
                self.year = keep_year;
            }
        } else {
            ui.label(&f.summary);
            ui.add_space(6.);
            ui.label(RichText::new(format!("{}{}", b.source_name(&f.source), e.filter(|e| !e.section.is_empty()).map_or(String::new(), |e| format!(", {}", e.section)))).weak());
            ui.label(RichText::new(f.regions.join(", ")).weak());
            if !f.aside.is_empty() {
                ui.colored_label(GOLD, format!("Set aside: {}", f.aside));
            }
            if f.draft {
                ui.colored_label(GOLD, "A draft: the lore team has not looked at it yet");
            }
            let mut go = None;
            let mut links = |ui: &mut Ui, t: &str, v: &[String]| {
                if !v.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(t);
                        for r in v {
                            if ui.link(r).on_hover_text(b.entry(r).map_or("", |e| &e.title)).clicked() {
                                go = Some(r.clone());
                            }
                        }
                    });
                }
            };
            links(ui, "Replaces", f.replaces.as_deref().unwrap_or_default());
            if let Some(e) = e {
                if f.replaces.is_none() {
                    links(ui, "May change (a guess: same year, same names)", &e.replaces);
                }
                links(ui, "Replaced by", &e.replaced_by);
                if e.found.is_empty() && !e.out() {
                    ui.colored_label(GOLD, "Told nowhere in the mod");
                }
                for t in &e.found {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("In the mod: {} {}", says(&t.kind), if t.label.is_empty() { &t.key } else { &t.label }));
                        place(ui, s, &if t.line > 0 { format!("{}:{}", t.file, t.line) } else { t.file.clone() });
                        if let Some(k) = t.texts.first()
                            && ui.link("its text").on_hover_text(k).clicked()
                        {
                            self.text = Some(k.clone());
                        }
                    });
                }
            }
            if let Some(g) = go {
                self.choose(g);
                self.out = true;
            }
        }
        if let Some(e) = e.filter(|e| !self.editing && !e.text.is_empty()) {
            ui.add_space(6.);
            ui.collapsing("What the document says", |ui| wording(ui, e));
        }
    }

    fn said(&self, ui: &mut Ui, id: &str) {
        for n in self.notes.iter().chain(&self.others).filter(|n| n.id == id) {
            ui.colored_label(if n.stop { RED } else { GOLD }, format!("{} {}", if n.stop { "Still to do:" } else { "Look at:" }, n.text));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fields(&mut self, ui: &mut Ui, s: &Shared, b: &Book, e: Option<&Entry>, id: &str, f: &mut Form, own: bool) {
        let p = s.d.w.project();
        let gold = |ui: &mut Ui, t: &str| drop(ui.label(RichText::new(t).color(GOLD)));
        let back = |ui: &mut Ui, differs: bool| differs && ui.small_button("As in the document").clicked();
        // without an original the entry still says what the document says, apart from what waits here
        let doc = e.filter(|e| !e.text.is_empty()).map(|e| e.original.clone().unwrap_or(lore::Original { year: e.real, title: e.title.clone(), summary: e.summary.clone(), regions: e.regions.clone() }));
        if self.year.0 != id || (year_of(&p.calendar, &self.year.1) != Some(f.year) && !ui.memory(|m| m.has_focus(egui::Id::new("lore_year")))) {
            self.year = (id.into(), p.calendar.label(p.calendar.to_game(f.year)));
        }
        ui.horizontal(|ui| {
            gold(ui, "Year");
            ui.add(egui::TextEdit::singleline(&mut self.year.1).id(egui::Id::new("lore_year")).desired_width(110.)).on_hover_text("1019, 44 BC, or the mod's own 6019");
            match year_of(&p.calendar, &self.year.1) {
                Some(y) => f.year = y,
                None => drop(ui.colored_label(RED, "Not a year. Write 1019 or 44 BC.")),
            }
            if let Some(d) = &doc
                && back(ui, d.year != f.year)
            {
                f.year = d.year;
                self.year.0.clear();
            }
        });
        ui.horizontal(|ui| {
            gold(ui, "Title");
            let n = f.title.chars().count();
            ui.label(RichText::new(format!("{n} of 90")).weak().color(if n > 90 { GOLD } else { ui.visuals().weak_text_color() }));
            if let Some(d) = &doc
                && back(ui, d.title != f.title)
            {
                f.title = d.title.clone();
            }
        });
        ui.add(egui::TextEdit::singleline(&mut f.title).id(egui::Id::new("lore_title")).desired_width(f32::INFINITY));
        ui.horizontal(|ui| {
            gold(ui, "Text");
            ui.label(RichText::new("two or three sentences").weak());
            if let Some(d) = &doc
                && back(ui, d.summary != f.summary)
            {
                f.summary = d.summary.clone();
            }
        });
        ui.add(egui::TextEdit::multiline(&mut f.summary).id(egui::Id::new("lore_text")).desired_width(f32::INFINITY).desired_rows(5));
        self.said(ui, id); // below what is being typed, so that nothing jumps
        if let Some(e) = e.filter(|e| !e.text.is_empty()) {
            egui::CollapsingHeader::new("What the document says").id_salt("lore_doc_form").default_open(true).show(ui, |ui| wording(ui, e));
        }

        ui.horizontal(|ui| {
            gold(ui, "Regions");
            if let Some(d) = &doc
                && back(ui, d.regions != f.regions)
            {
                f.regions = d.regions.clone();
            }
        });
        ui.horizontal_wrapped(|ui| {
            for r in b.regions.iter().chain(f.regions.clone().iter().filter(|r| !b.regions.contains(r))) {
                let on = f.regions.contains(r);
                if ui.selectable_label(on, r).clicked() {
                    if on { f.regions.retain(|x| x != r) } else { f.regions.push(r.clone()) }
                }
            }
            ui.add(egui::TextEdit::singleline(&mut self.region).hint_text("another").desired_width(90.));
            if !self.region.trim().is_empty() && ui.button("Add").clicked() {
                let r = std::mem::take(&mut self.region).trim().to_string();
                if !f.regions.contains(&r) {
                    f.regions.push(r);
                }
            }
        });

        ui.add_space(4.);
        gold(ui, "Takes the place of");
        if f.replaces.is_none() {
            let guess = e.map(|e| e.replaces.clone()).unwrap_or_default();
            if guess.is_empty() {
                ui.label(RichText::new("No other entry").weak());
            } else {
                ui.label(RichText::new("The builder guesses, from the year and shared names. Nothing is set aside on a guess:").weak());
                guess.iter().for_each(|r| drop(ui.label(format!("    {r}  {}", b.entry(r).map_or("", |e| &e.title)))));
                ui.horizontal(|ui| {
                    if ui.button("That is right").clicked() {
                        f.replaces = Some(guess.clone());
                    }
                    if ui.button("It replaces nothing").clicked() {
                        f.replaces = Some(vec![]);
                    }
                });
            }
        }
        let mut gone = None;
        for r in f.replaces.iter().flatten() {
            ui.horizontal(|ui| {
                if ui.small_button("x").on_hover_text("No longer").clicked() {
                    gone = Some(r.clone());
                }
                ui.label(format!("{r}  {}", b.now(&self.edits, r).map_or(String::new(), |f| f.title)));
            });
        }
        if let Some(g) = gone {
            f.replaces.as_mut().unwrap().retain(|x| *x != g);
        }
        ui.add(egui::TextEdit::singleline(&mut self.rep).hint_text("Look for an entry by number, year or words").desired_width(330.));
        let q = self.rep.trim().to_lowercase();
        if !q.is_empty() {
            let hit: Vec<&Entry> = b.entries.iter().filter(|x| x.id != id && f.replaces.as_ref().is_none_or(|r| !r.contains(&x.id)) && format!("{} {} {}", x.id, x.label, x.title).to_lowercase().contains(&q)).take(8).collect();
            for x in hit {
                if ui.link(format!("{}  {}  {}", x.id, x.label, x.title)).clicked() {
                    f.replaces.get_or_insert_default().push(x.id.clone());
                    self.rep.clear();
                }
            }
        }

        ui.add_space(4.);
        gold(ui, "Set aside");
        ui.add(egui::TextEdit::singleline(&mut f.aside).id(egui::Id::new("lore_aside")).hint_text("Why it no longer counts; empty: it counts").desired_width(f32::INFINITY));
        if own {
            ui.checkbox(&mut f.draft, "A draft: the lore team has not looked at it yet");
        }

        ui.add_space(4.);
        gold(ui, "Told in the mod");
        for t in e.iter().flat_map(|e| &e.found).filter(|t| t.how != "manual") {
            let l = [t.kind.clone(), t.key.clone()];
            let mut yes = !f.not.contains(&l);
            let name = if t.label.is_empty() { &t.key } else { &t.label };
            if ui.checkbox(&mut yes, format!("{} {name}", says(&t.kind))).on_hover_text(format!("{}\nFound by: {}\nTake the tick away if it has nothing to do with this entry.", t.key, t.terms.join(", "))).changed() {
                if yes { f.not.retain(|x| *x != l) } else { f.not.push(l) }
            }
        }
        // refused ones that the last look therefore left out
        for l in f.not.clone().iter().filter(|l| e.is_none_or(|e| !e.found.iter().any(|t| t.kind == l[0] && t.key == l[1]))) {
            let mut yes = false;
            if ui.checkbox(&mut yes, RichText::new(format!("{} {}", says(&l[0]), l[1])).weak()).on_hover_text("Refused by hand").changed() {
                f.not.retain(|x| x != l);
            }
        }
        for l in f.links.clone() {
            ui.horizontal(|ui| {
                if ui.small_button("x").on_hover_text("Take this link away").clicked() {
                    f.links.retain(|x| *x != l);
                }
                ui.label(format!("{} {}  (by hand)", says(&l[0]), l[1]));
            });
        }
        if self.kind.is_empty() {
            self.kind = "title".into();
        }
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("lore_kind").selected_text(says(&self.kind)).width(110.).show_ui(ui, |ui| {
                for k in KINDS.iter().filter(|k| !["artifact", "battlefield"].contains(k)) {
                    ui.selectable_value(&mut self.kind, k.to_string(), says(k));
                }
            });
            ui.add(egui::TextEdit::singleline(&mut self.key).id(egui::Id::new("lore_key")).hint_text("Name or key of what tells it").desired_width(260.));
        });
        if !self.key.trim().is_empty() {
            let Some(pl) = self.places.clone() else {
                if self.places_job.is_none() {
                    let d = s.d.clone();
                    self.places_job = job(ui.ctx(), move || Ok(Places::load(&d.w)));
                }
                ui.spinner();
                return;
            };
            let q = format!("{} {}", self.kind, self.key);
            if self.hits.0 != q {
                self.hits = (q, pl.find(&s.d.w, &self.kind, &self.key, 12));
            }
            if self.hits.1.is_empty() {
                ui.label(RichText::new("Nothing of that name").weak());
            }
            for (k, n) in self.hits.1.clone() {
                let l = [self.kind.clone(), k.clone()];
                if ui.add_enabled(!f.links.contains(&l), egui::Button::new(if n.is_empty() { k.clone() } else { format!("{n}   ({k})") }).frame(false).truncate()).clicked() {
                    f.links.push(l);
                    self.key.clear();
                }
            }
        }
    }

    fn start(&mut self, ui: &Ui, s: &Shared) {
        let (d, v) = (s.d.clone(), self.edits.clone());
        (self.built, self.sure) = (None, false);
        self.build = job(ui.ctx(), move || build(&d.w, &v));
    }

    /// The last question before writing.
    fn ask(&mut self, ui: &mut Ui, s: &Shared) {
        let Some(b) = &self.built else { return };
        ui.label(format!("{}.", b.count));
        b.said.iter().for_each(|t| drop(ui.colored_label(GOLD, format!("Look at: {t}"))));
        let n = many(b.files.len(), "file");
        ui.horizontal(|ui| {
            if !self.sure {
                if ui.button(RichText::new("Write to the timeline").strong()).clicked() {
                    self.sure = true;
                }
                return;
            }
            ui.label(RichText::new(format!("Write {} in {}? The mod itself is not touched.", n, s.d.w.project().lore.rsplit_once('/').map_or("the workspace", |x| x.0))).strong());
            if ui.button("No").clicked() {
                self.sure = false;
            }
            if ui.button(RichText::new("Yes, write").color(GOLD)).clicked() {
                self.sure = false;
                let (d, b) = (s.d.clone(), self.built.take().unwrap());
                self.write = job(ui.ctx(), move || apply(d.w.project(), &b));
            }
        });
    }

    fn waiting(&mut self, ui: &mut Ui, s: &mut Shared, b: &Book) {
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let cal = s.d.w.project().calendar.clone();
            let mut pick = None;
            for x in &self.edits {
                let f = x.now.as_ref().or(x.was.as_ref());
                let t = f.map_or(String::new(), |f| format!("{}  {}", cal.label(cal.to_game(f.year)), if f.title.is_empty() { "(no title yet)" } else { &f.title }));
                let what = match (&x.was, &x.now) { (None, _) => "new", (_, None) => "goes", _ => "changed" };
                if ui.selectable_label(self.sel.as_ref() == Some(&x.id), format!("{what:<8} {t}")).clicked() {
                    pick = Some(x.id.clone());
                }
                for n in self.notes.iter().chain(&self.others).filter(|n| n.id == x.id) {
                    ui.colored_label(if n.stop { RED } else { GOLD }, format!("        {} {}", if n.stop { "Still to do:" } else { "Look at:" }, n.text));
                }
            }
            if let Some(i) = pick {
                self.choose(i);
            }
            ui.separator();
            let stops = self.notes.iter().chain(&self.others).filter(|n| n.stop).count();
            let busy = self.build.is_some() || self.write.is_some();
            let mut drop_all = false;
            ui.horizontal(|ui| {
                if ui.add_enabled(stops == 0 && !busy && !self.edits.is_empty(), egui::Button::new(RichText::new("Try it on a copy").strong())).on_hover_text("Runs the timeline's builder with the changes in it, about ten seconds").clicked() {
                    self.start(ui, s);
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
                self.changed();
                if let Err(e) = save_drafts(s.d.w.project(), &[]) {
                    s.bad(e);
                }
                return;
            }
            if self.built.is_some() {
                ui.colored_label(GREEN, "The builder took every change as it stands here.");
                self.ask(ui, s);
            }
            if b.shut.is_some() {
                return;
            }
            match self.diff.get_or_insert_with(|| preview(s.d.w.project(), &self.edits)) {
                Err(e) => drop(ui.colored_label(RED, e.as_str())),
                Ok(v) => {
                    for (f, d) in v {
                        let n = |c: char| d.iter().filter(|l| l.0 == c).count();
                        ui.add_space(6.);
                        ui.label(RichText::new(format!("{f}  +{} -{}", n('+'), n('-'))).strong());
                        for (c, l, t) in d.iter().filter(|l| l.0 != ' ').take(300) {
                            ui.label(RichText::new(format!("{l:>5} {c} {t}")).monospace().size(11.).color(if *c == '+' { GREEN } else { RED }));
                        }
                    }
                    ui.label(RichText::new("The timeline itself and its page in the browser are made anew from these.").weak());
                }
            }
        });
    }
}
