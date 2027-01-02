//! Every page but the map.
use crate::{Data, GOLD, GREEN, Page, RED, Shared};
use eframe::egui;
use egui::{RichText, Ui, vec2};
use egui_extras::{Column, TableBuilder};
use lrt_core::{calendar, checks, drafts, errors, history::State, notes, port, project, sets, tools, world::tier, write, *};
use std::{path::{Path, PathBuf}, process::Command, sync::mpsc};

pub type Job<T> = Option<mpsc::Receiver<Result<T, String>>>;

/// Runs something slow beside the window.
pub fn job<T: Send + 'static>(ctx: &egui::Context, f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Job<T> {
    let (tx, rx) = mpsc::channel();
    let c = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(f());
        c.request_repaint();
    });
    Some(rx)
}

#[derive(Default)]
pub struct Pages {
    mark: drafts::Bookmark,
    mark_pick: String,
    person: drafts::Person,
    find_person: String,
    set_sel: Option<String>,
    set_near: bool,
    kind: Option<(&'static str, &'static str)>,
    check_find: String,
    err_tab: usize,
    err_find: String,
    err_sel: Option<usize>,
    tiger: Option<(PathBuf, usize, Vec<errors::Group>)>,
    tiger_old: Option<PathBuf>,
    tiger_diff: Option<(Vec<errors::Group>, Vec<errors::Group>)>,
    van_start: bool,
    monad: Option<port::Status>,
    monad_job: Job<port::Status>,
    port_src: String,
    port_out: String,
    port_rep: Option<port::PortReport>,
    port_job: Job<port::PortReport>,
    port_hand: bool,
    cal: String,
    cal_in: String,
    cal_out: String,
    cal_by: i32,
    tool: tools::Tool,
    tool_list: Vec<tools::Tool>,
    tool_bad: Vec<String>,
    tool_out: Option<Result<tools::Table, String>>,
    notes: Vec<notes::Note>,
    note: notes::Note,
    note_about: String,
    note_done: bool,
    title: String,
    title_find: String,
    ed_date: String,
    ed_field: String,
    ed_value: String,
    ed_note: String,
    /// The character whose field is being changed, with field, value and note.
    who: Option<(String, String, String, String)>,
    plan: Option<write::Plan>,
    plan_job: Job<write::Plan>,
    plan_turn: u64,
    sure: bool,
    sure_undo: Option<PathBuf>,
    records: Vec<write::Record>,
    pub marks: crate::marks::Marks,
    pub tabs: crate::tabs::Tabs,
    pub wizard: crate::wizard::Wizard,
    pub painter: crate::painter::Painter,
    pub lore: crate::lorebook::Lore,
    pub texts: crate::textbook::Book,
}

pub fn head(ui: &mut Ui, t: &str, about: &str) {
    ui.label(RichText::new(t).size(22.).color(GOLD));
    ui.label(RichText::new(about).weak());
    ui.add_space(6.);
}

/// Shows a place in the mod: a click opens it in VS Code.
pub fn place(ui: &mut Ui, s: &Shared, p: &str) {
    if p.is_empty() {
        return;
    }
    if ui.link(p).on_hover_text("Open in VS Code").clicked() {
        let full = s.d.w.project().mod_path.join(p);
        // code is a .cmd file, so it has to go through cmd; a file name cannot hold any of its special marks but & and ^
        if !p.contains(['&', '^', '%', '|', '"']) {
            let _ = Command::new("cmd").args(["/C", "code", "-g", &full.to_string_lossy()]).spawn();
        }
    }
}

fn open_folder(p: &Path) {
    let _ = Command::new("explorer").arg(p).spawn();
}

/// A plain table. `cell` draws one cell and may react to clicks.
pub fn table(ui: &mut Ui, id: &str, cols: &[(&str, f32)], rows: usize, mut cell: impl FnMut(&mut Ui, usize, usize)) {
    ui.push_id(id, |ui| {
        egui::ScrollArea::horizontal().show(ui, |ui| {
            let mut t = TableBuilder::new(ui).striped(true).resizable(true).auto_shrink(false).cell_layout(egui::Layout::left_to_right(egui::Align::Center));
            for (i, (_, w)) in cols.iter().enumerate() {
                t = t.column(if i + 1 == cols.len() { Column::remainder().at_least(*w).clip(true) } else { Column::initial(*w).at_least(30.).clip(true) });
            }
            t.header(22., |mut h| {
                for (n, _) in cols {
                    h.col(|ui| drop(ui.label(RichText::new(*n).strong())));
                }
            })
            .body(|b| {
                b.rows(21., rows, |mut r| {
                    let i = r.index();
                    for c in 0..cols.len() {
                        r.col(|ui| cell(ui, i, c));
                    }
                });
            });
        });
    });
}

pub fn edit(ui: &mut Ui, label: &str, v: &mut String, w: f32) -> egui::Response {
    ui.label(label);
    ui.add(egui::TextEdit::singleline(v).desired_width(w))
}

/// A text field that offers what is in use already.
fn pick(ui: &mut Ui, label: &str, v: &mut String, from: &[String]) {
    ui.label(label);
    let r = ui.add(egui::TextEdit::singleline(v).desired_width(260.));
    let q = v.to_lowercase();
    egui::Popup::from_response(&r).open(r.has_focus() && !q.is_empty() && !from.contains(v)).show(|ui| {
        ui.set_min_width(260.);
        for x in from.iter().filter(|x| x.to_lowercase().contains(&q)).take(10) {
            // pressed, not clicked: the field loses the focus first and the list would be gone
            if ui.selectable_label(false, x).is_pointer_button_down_on() {
                *v = x.clone();
            }
        }
    });
}

fn findings(ui: &mut Ui, v: &[(bool, String)]) {
    for (stop, t) in v {
        ui.colored_label(if *stop { RED } else { GOLD }, format!("{} {t}", if *stop { "Stops it:" } else { "Look at:" }));
    }
    if v.is_empty() {
        ui.colored_label(GREEN, "Nothing wrong found.");
    }
}

impl Pages {
    pub fn load(&mut self, d: &Data) {
        let home = &d.w.project().home;
        (self.tool_list, self.tool_bad) = tools::load_all(home);
        self.notes = notes::load(home).0;
        if self.tool.from.is_empty() {
            self.tool = self.tool_list.first().cloned().unwrap_or(tools::Tool { from: "titles".into(), ..Default::default() });
        }
        if self.mark.key.is_empty() {
            self.mark = drafts::Bookmark { key: "bm_new".into(), date: d.w.project().main_start().to_string(), weight: 100, ..Default::default() };
        }
        if self.person.birth.is_empty() {
            self.person.birth = format!("{}.1.1", d.w.project().main_start().0 - 30);
        }
        if self.cal.is_empty() {
            self.cal = d.w.project().main_start().to_string();
            self.cal_by = d.w.project().calendar.offset;
        }
        self.records = write::records(d.w.project());
        self.plan = None;
        self.plan_job = None;
        self.plan_turn = 0;
        self.tiger = None;
        self.monad = None;
        self.err_sel = None;
        self.lore.load(d);
        self.texts.load(d.w.project());
    }
    pub fn find_person(&mut self, k: &str) {
        self.find_person = k.into();
    }
    pub fn edit_title(&mut self, k: &str, d: Date) {
        self.title = k.into();
        self.ed_date = d.to_string();
        if self.ed_field.is_empty() {
            self.ed_field = "holder".into();
        }
        self.ed_value.clear();
    }
    pub fn add_ruler(&mut self, w: &World, s: &State, title: &str) -> Result<String, String> {
        let r = drafts::Bookmark::ruler(w, s, title)?;
        if self.mark.rulers.iter().any(|x| x.person == r.person) {
            return Err("That ruler is in the draft already.".into());
        }
        if self.mark.rulers.is_empty() {
            self.mark.date = s.date.to_string();
        }
        let n = w.person_name(&r.person);
        self.mark.rulers.push(r);
        Ok(n)
    }
    pub fn new_note(&mut self, about: Vec<String>) {
        self.note = notes::Note::default();
        self.note_about = about.join(", ");
    }

    pub fn ui(&mut self, ui: &mut Ui, p: Page, s: &mut Shared) {
        self.person_window(ui, s);
        match p {
            Page::Next => self.next(ui, s),
            Page::Bookmarks => self.bookmarks(ui, s),
            Page::Characters => self.characters(ui, s),
            Page::Lore => {
                self.lore.ui(ui, s);
                if let Some((about, title)) = self.lore.note.take() {
                    self.new_note(about);
                    self.note.title = title;
                }
                if let Some(k) = self.lore.text.take() {
                    self.texts.open(k);
                    s.goto = Some(Page::Texts);
                }
            }
            Page::Texts => {
                self.texts.ui(ui, s);
                if let Some(e) = self.texts.entry.take() {
                    self.lore.open(e);
                    s.goto = Some(Page::Lore);
                }
            }
            Page::Sets => self.sets(ui, s),
            Page::Checks => self.checks(ui, s),
            Page::Errors => self.errors(ui, s),
            Page::BaseGame => self.base_game(ui, s),
            Page::Monad => self.monad(ui, s),
            Page::Calendar => self.calendar(ui, s),
            Page::Tools => self.tools(ui, s),
            Page::Notes => self.notes(ui, s),
            Page::Titles => self.titles(ui, s),
            Page::Changes => self.changes(ui, s),
            Page::Marks => self.marks.ui(ui, s),
            Page::Tabs => self.tabs.ui(ui, s),
            Page::Wizard => self.wizard.ui(ui, s),
            Page::Painter => self.painter.ui(ui, s),
            Page::Map => {}
        }
    }

    fn next(&mut self, ui: &mut Ui, s: &mut Shared) {
        head(ui, "What next", "Worked out from the history, the lore, the title sets and the last error log. Click a line to go there.");
        let d = s.d.clone();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for x in &d.next {
                ui.horizontal(|ui| {
                    ui.add_sized([90., 20.], egui::Label::new(RichText::new(x.area).color([GREEN, GREEN, GOLD, RED][x.urgency as usize])));
                    ui.vertical(|ui| {
                        if ui.link(RichText::new(&x.text).size(15.)).clicked() {
                            match x.area {
                                "Title sets" if d.w.title(&x.go).is_some() => s.open_title(&x.go),
                                "Title sets" => {
                                    self.set_sel = Some(x.go.clone());
                                    s.goto = Some(Page::Sets);
                                }
                                "Bookmarks" => {
                                    s.set_date(Date::parse(&x.go).unwrap_or(s.date));
                                    s.goto = Some(Page::Map);
                                }
                                "Base game" => s.goto = Some(Page::BaseGame),
                                "Lore" => {
                                    self.lore.untold = true;
                                    self.lore.find = x.go.clone();
                                    s.goto = Some(Page::Lore);
                                }
                                "Errors" => s.goto = Some(Page::Errors),
                                _ => {
                                    if let Some(k) = checks::KINDS.iter().find(|k| k.0 == x.go) {
                                        self.kind = Some(("error", k.0));
                                        s.goto = Some(Page::Checks);
                                    } else {
                                        s.goto = Some(Page::BaseGame);
                                    }
                                }
                            }
                        }
                        ui.label(RichText::new(&x.because).weak());
                    });
                });
                ui.add_space(6.);
            }
        });
    }

    fn bookmarks(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        let w = &d.w;
        head(ui, "Bookmarks", "Left: a draft. Add rulers by title here or from the map. Right: dates the lore and the history would carry.");
        egui::Panel::right("ideas").default_size(520.).show(ui, |ui| {
            ui.label(RichText::new("Dates that would make a start").size(16.).color(GOLD));
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                for i in &d.ideas {
                    let made = i.made_up * 100 / i.held.max(1);
                    egui::CollapsingHeader::new(RichText::new(format!("{}   {}", i.label, i.events.iter().max_by(|a, b| lore::weight(&a.source).total_cmp(&lore::weight(&b.source))).map_or("", |e| &e.title)))).id_salt(&i.date).show(ui, |ui| {
                        ui.label(RichText::new(format!("{}. {made}% of the holders are made-up lords.", i.why)).weak());
                        ui.label(format!("Largest realms: {}", i.realms.iter().map(|r| format!("{} {}", w.name(&r.1), r.2)).collect::<Vec<_>>().join(", ")));
                        ui.horizontal(|ui| {
                            if ui.button("Show on the map").clicked() {
                                s.set_date(Date::parse(&i.date).unwrap_or(s.date));
                                s.goto = Some(Page::Map);
                            }
                            if ui.button("Start a draft with these rulers").clicked() {
                                let at = Date::parse(&i.date).unwrap_or(s.date);
                                let st = State::at(w, at);
                                self.mark = drafts::Bookmark { key: format!("bm_{}", at.0), date: i.date.clone(), weight: 100, ..Default::default() };
                                for r in &i.realms {
                                    let _ = self.add_ruler(w, &st, &r.1);
                                }
                            }
                        });
                        for e in &i.events {
                            ui.label(format!("{}  {}", e.label, e.title)).on_hover_text(&e.summary);
                        }
                    });
                }
            });
        });
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            egui::Grid::new("bm").num_columns(2).show(ui, |ui| {
                edit(ui, "Key", &mut self.mark.key, 300.);
                ui.end_row();
                pick(ui, "Group", &mut self.mark.group, &d.groups);
                ui.end_row();
                edit(ui, "Date", &mut self.mark.date, 120.);
                ui.end_row();
                edit(ui, "Name", &mut self.mark.name, 300.);
                ui.end_row();
                ui.label("Text");
                ui.add(egui::TextEdit::multiline(&mut self.mark.text).desired_width(480.).desired_rows(3));
                ui.end_row();
            });
            ui.separator();
            ui.horizontal(|ui| {
                let r = edit(ui, "Add the holder of", &mut self.mark_pick, 240.).on_hover_text("A title key, for example k_warlord_dumnonia");
                if ui.button("Add").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                    match Date::parse(&self.mark.date) {
                        Some(at) => {
                            let t = self.mark_pick.trim().to_string();
                            match self.add_ruler(w, &State::at(w, at), &t) {
                                Ok(_) => self.mark_pick.clear(),
                                Err(e) => s.bad(e),
                            }
                        }
                        None => s.bad("The date is not written as year.month.day."),
                    }
                }
            });
            let mut gone = None;
            for (i, r) in self.mark.rulers.iter_mut().enumerate() {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(w.person_name(&r.person)).size(16.).color(GOLD));
                        ui.label(format!("{} ({})", w.name(&r.title), r.title));
                        if ui.small_button("Remove").clicked() {
                            gone = Some(i);
                        }
                    });
                    ui.horizontal(|ui| {
                        edit(ui, "Government", &mut r.government, 260.);
                        egui::ComboBox::from_id_salt(("dif", i)).selected_text(&r.difficulty).show_ui(ui, |ui| drafts::DIFFICULTY.iter().for_each(|x| drop(ui.selectable_value(&mut r.difficulty, x.to_string(), *x))));
                    });
                    ui.add(egui::TextEdit::multiline(&mut r.text).hint_text("What the card says").desired_width(560.).desired_rows(2));
                });
            }
            if let Some(i) = gone {
                self.mark.rulers.remove(i);
            }
            ui.separator();
            findings(ui, &self.mark.check(w));
            ui.horizontal(|ui| {
                if ui.button("Write the draft").on_hover_text("Script, text and JSON in lr_toolkit/drafts/bookmarks. The mod itself is not touched.").clicked() {
                    s.tell(self.mark.write(w));
                }
                if ui.add_enabled(!self.mark.check(w).iter().any(|x| x.0), egui::Button::new("To the changes")).on_hover_text("Puts the bookmark on the list of changes to write").clicked() {
                    s.queue([write::Change::NewBookmark { draft: self.mark.clone() }]);
                }
                ui.menu_button("Open a draft", |ui| {
                    for (n, x) in drafts::load::<drafts::Bookmark>(&w.project().home, "bookmarks") {
                        if ui.button(n).clicked() {
                            self.mark = x;
                            ui.close();
                        }
                    }
                });
                if ui.button("Folder").clicked() {
                    open_folder(&w.project().home.join("drafts"));
                }
            });
            ui.horizontal(|ui| {
                if ui.button("See its map").on_hover_text("Draws the map of this draft; nothing is written").clicked() {
                    match lrt_core::cards::of_draft(&self.mark).filter(|c| !c.rulers.is_empty()) {
                        Some(c) => {
                            self.marks.show_draft(c);
                            s.goto = Some(Page::Marks);
                        }
                        None => s.bad("It needs a date and at least one ruler."),
                    }
                }
            });
            ui.label(RichText::new("Once the bookmark is in the mod, its map and portraits are made on the page 'Bookmark maps'.").weak());
            ui.label(RichText::new("Its tab and Start button get their pictures on the page 'Tabs and buttons'.").weak());
        });
    }

    fn characters(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        let w = &d.w;
        head(ui, "Characters", "Left: make a character. Right: find one, and take them as father, mother or spouse.");
        egui::Panel::right("people").default_size(560.).show(ui, |ui| {
            ui.add(egui::TextEdit::singleline(&mut self.find_person).hint_text("Name, key or dynasty").desired_width(f32::INFINITY));
            let q = self.find_person.to_lowercase();
            if q.len() < 3 {
                ui.label(RichText::new("Three letters or more.").weak());
                return;
            }
            let hit: Vec<&world::Person> = w.people.iter().filter(|p| p.key.to_lowercase().contains(&q) || p.name.to_lowercase().contains(&q) || p.house.contains(&q)).take(400).collect();
            egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, 64., hit.len(), |ui, r| {
                for p in &hit[r] {
                    ui.push_id(&p.key, |ui| {
                        let life = format!("{} to {}", p.birth.map_or("?".into(), |x| x.to_string()), p.death.map_or("?".into(), |x| x.to_string()));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(w.person_name(&p.key)).color(GOLD));
                            ui.label(life);
                            let n = crate::map::count_realm(w, &s.state, &p.key);
                            if n > 0 {
                                ui.label(format!("{n} counties on {}", s.date));
                            }
                        });
                        ui.label(RichText::new(format!("{}   {}, {}", p.key, p.culture, p.faith)).weak());
                        ui.horizontal(|ui| {
                            if ui.small_button(if p.female { "As mother" } else { "As father" }).clicked() {
                                if p.female {
                                    self.person.mother = p.key.clone();
                                } else {
                                    self.person.father = p.key.clone();
                                    self.person.dynasty = p.dynasty.clone();
                                    self.person.house = p.house.clone();
                                    self.person.culture = p.culture.clone();
                                    self.person.faith = p.faith.clone();
                                }
                            }
                            if ui.small_button("As spouse").clicked() {
                                self.person.spouse = p.key.clone();
                            }
                            if ui.small_button("Copy key").clicked() {
                                ui.ctx().copy_text(p.key.clone());
                            }
                            if ui.small_button("Change").clicked() {
                                self.who = Some((p.key.clone(), "birth".into(), String::new(), String::new()));
                            }
                            place(ui, s, &w.at(p.file, p.line));
                        });
                    });
                }
            });
        });
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let p = &mut self.person;
            let [cultures, faiths, traits, families] = &d.used;
            egui::Grid::new("person").num_columns(2).show(ui, |ui| {
                edit(ui, "Name", &mut p.name, 260.);
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut p.female, "Woman");
                ui.end_row();
                pick(ui, "Dynasty", &mut p.dynasty, families);
                ui.end_row();
                pick(ui, "House (instead)", &mut p.house, families);
                ui.end_row();
                pick(ui, "Culture", &mut p.culture, cultures);
                ui.end_row();
                pick(ui, "Rite", &mut p.faith, faiths);
                ui.end_row();
                edit(ui, "Father", &mut p.father, 420.);
                ui.end_row();
                edit(ui, "Mother", &mut p.mother, 420.);
                ui.end_row();
                edit(ui, "Born", &mut p.birth, 110.);
                ui.end_row();
                edit(ui, "Died", &mut p.death, 110.);
                ui.end_row();
                edit(ui, "Spouse", &mut p.spouse, 420.);
                ui.end_row();
                edit(ui, "Married", &mut p.married, 110.);
                ui.end_row();
                ui.label("Skills");
                ui.horizontal(|ui| {
                    for (n, v) in drafts::SKILLS.iter().zip(&mut p.skills) {
                        ui.add(egui::DragValue::new(v).range(0..=30)).on_hover_text(format!("{n}; 0 leaves it to the game"));
                    }
                });
                ui.end_row();
                ui.label("Traits");
                ui.horizontal_wrapped(|ui| {
                    ui.set_max_width(440.);
                    let mut gone = None;
                    for (i, t) in p.traits.iter().enumerate() {
                        if ui.small_button(format!("{t} x")).clicked() {
                            gone = Some(i);
                        }
                    }
                    gone.map(|i| p.traits.remove(i));
                    ui.menu_button("Add", |ui| {
                        egui::ScrollArea::vertical().max_height(360.).show(ui, |ui| {
                            for t in traits {
                                if ui.button(t).clicked() {
                                    p.traits.push(t.clone());
                                    ui.close();
                                }
                            }
                        });
                    });
                });
                ui.end_row();
                ui.label("Holds");
                let mut h = p.holds.join("\n");
                if ui.add(egui::TextEdit::multiline(&mut h).hint_text("c_tuscolo 6060.1.1").desired_width(300.).desired_rows(2)).changed() {
                    p.holds = h.lines().map(String::from).collect();
                }
                ui.end_row();
                ui.label("Comment");
                ui.add(egui::TextEdit::multiline(&mut p.note).hint_text("# LR date: what and why").desired_width(440.).desired_rows(2));
                ui.end_row();
            });
            let mut clean = p.clone();
            clean.holds.retain(|x| !x.trim().is_empty());
            findings(ui, &clean.check(w));
            ui.horizontal(|ui| {
                if ui.button("Write the draft").clicked() {
                    s.tell(clean.write(w));
                }
                if ui.add_enabled(!clean.check(w).iter().any(|x| x.0), egui::Button::new("To the changes")).on_hover_text("Puts the character, and what they hold, on the list of changes to write").clicked() {
                    s.queue([write::Change::NewPerson { draft: clean.clone() }]);
                }
                if ui.button("Copy the script").clicked() {
                    ui.ctx().copy_text(clean.script());
                    s.ok("Copied");
                }
                if ui.button("Start over").clicked() {
                    *p = drafts::Person { birth: p.birth.clone(), ..Default::default() };
                }
                ui.menu_button("Open a draft", |ui| {
                    for (n, x) in drafts::load::<drafts::Person>(&w.project().home, "characters") {
                        if ui.button(n).clicked() {
                            *p = x;
                            ui.close();
                        }
                    }
                });
            });
            ui.add_space(6.);
            ui.label(RichText::new(clean.script()).monospace().weak());
        });
    }

    fn sets(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        let r = &d.sets;
        head(
            ui,
            "Title sets",
            &format!("{} of {} counties lie in a set ({:.1}%). Copies are titles with exactly the land of a title of the same rank in another set or in the start's own borders.", r.in_any_set, r.land, r.in_any_set as f32 * 100. / r.land.max(1) as f32),
        );
        let bad: Map<&str, usize> = d.issues.iter().filter(|i| i.kind.starts_with("set_") && !matches!(i.kind, "set_no_arms" | "set_split")).fold(Map::default(), |mut m, i| {
            *m.entry(i.place.as_str()).or_default() += 1;
            m
        });
        egui::Panel::bottom("set_one").default_size(330.).resizable(true).show(ui, |ui| {
            let Some(k) = self.set_sel.clone() else {
                ui.label(RichText::new("Click a set for its copies and faults").weak());
                return;
            };
            ui.add_space(4.);
            ui.horizontal(|ui| {
                ui.label(RichText::new(r.sets.iter().find(|x| x.key == k).map_or(&k, |x| &x.name)).size(17.).color(GOLD));
                ui.checkbox(&mut self.set_near, "Also nine tenths alike");
            });
            let cl: Vec<&sets::Clone_> = r.clones.iter().filter(|c| c.set == k && (self.set_near || c.overlap > 0.9999)).collect();
            let is: Vec<&checks::Issue> = d.issues.iter().filter(|i| i.place == k && i.kind.starts_with("set_") && i.kind != "set_no_arms").collect();
            ui.columns(2, |u| {
                table(&mut u[0], "clones", &[("Copy", 190.), ("of", 190.), ("in", 110.), ("counties", 60.)], cl.len(), |ui, i, c| {
                    let x = cl[i];
                    match c {
                        0 => {
                            if ui.link(d.w.name(&x.title)).on_hover_text(&x.title).clicked() {
                                s.open_title(&x.title)
                            }
                        }
                        1 => drop(ui.label(d.w.name(&x.same_as)).on_hover_text(&x.same_as)),
                        2 => drop(ui.label(if x.overlap > 0.9999 { x.other_set.clone() } else { format!("{} {:.0}%", x.other_set, x.overlap * 100.) })),
                        _ => drop(ui.label(x.counties.to_string())),
                    }
                });
                table(&mut u[1], "set_issues", &[("Title", 180.), ("Fault", 130.), ("", 260.)], is.len(), |ui, i, c| match c {
                    0 => {
                        if ui.link(d.w.name(&is[i].key)).on_hover_text(&is[i].key).clicked() {
                            s.open_title(&is[i].key)
                        }
                    }
                    1 => drop(ui.label(is[i].kind.trim_start_matches("set_").replace('_', " ")).on_hover_text(checks::about(is[i].kind))),
                    _ => drop(ui.label(&is[i].text)),
                });
            });
        });
        let cols = [("Set", 210.), ("Counties", 70.), ("Map", 60.), ("Area", 60.), ("Duchies", 64.), ("Kingdoms", 70.), ("Above", 54.), ("Copies", 60.), ("Alike", 50.), ("Names", 56.), ("Arms", 50.), ("Lore", 50.), ("Complete", 120.), ("Faults", 60.)];
        table(ui, "sets", &cols, r.sets.len(), |ui, i, c| {
            let x = &r.sets[i];
            let n: usize = x.titles.iter().sum();
            let pc = |v: usize| format!("{}%", v * 100 / n.max(1));
            match c {
                0 => {
                    if ui.selectable_label(self.set_sel.as_ref() == Some(&x.key), &x.name).on_hover_text(&x.key).clicked() {
                        self.set_sel = Some(x.key.clone());
                    }
                }
                1 => drop(ui.label(x.counties.to_string())),
                2 => drop(ui.label(format!("{:.1}%", x.map_percent))),
                3 => drop(ui.label(format!("{:.1}%", x.area_percent))),
                4 => drop(ui.label(x.titles[2].to_string())),
                5 => drop(ui.label(x.titles[3].to_string())),
                6 => drop(ui.label((x.titles[4] + x.titles[5]).to_string())),
                7 => drop(ui.label(format!("{}", x.clones)).on_hover_text(pc(x.clones))),
                8 => drop(ui.label(x.near_clones.to_string())),
                9 => drop(ui.label(pc(x.with_name))),
                10 => drop(ui.label(pc(x.with_arms))),
                11 => drop(ui.label(pc(x.with_lore))),
                12 => drop(ui.add(egui::ProgressBar::new(x.complete_percent / 100.).text(format!("{:.0}%", x.complete_percent)).desired_width(110.))),
                _ => drop(ui.label(bad.get(x.key.as_str()).map_or(String::new(), |n| n.to_string()))),
            }
        });
    }

    fn checks(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        head(ui, "History faults", "Red is wrong in the game, gold is probably wrong, the rest is worth a look. Click a title to see it on the map, a file to open it.");
        let mut n: std::collections::BTreeMap<(u8, &'static str, &'static str), usize> = Default::default();
        for i in &d.issues {
            *n.entry((["error", "warning", "info"].iter().position(|x| *x == i.level).unwrap_or(2) as u8, i.level, i.kind)).or_default() += 1;
        }
        egui::Panel::left("kinds").default_size(300.).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                for ((l, level, k), c) in &n {
                    let t = RichText::new(format!("{c:>5}  {}", k.replace('_', " "))).color([RED, GOLD, ui.visuals().text_color()][*l as usize]);
                    if ui.selectable_label(self.kind == Some((level, k)), t).on_hover_text(checks::about(k)).clicked() {
                        self.kind = Some((level, k));
                    }
                }
            });
        });
        let Some((l, k)) = self.kind.or(n.keys().next().map(|x| (x.1, x.2))) else {
            ui.colored_label(GREEN, "No faults found.");
            return;
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(checks::about(k)).strong());
            ui.add(egui::TextEdit::singleline(&mut self.check_find).hint_text("Filter").desired_width(200.));
        });
        let q = self.check_find.to_lowercase();
        let v: Vec<&checks::Issue> = d.issues.iter().filter(|i| i.level == l && i.kind == k && (q.is_empty() || format!("{} {} {}", i.key, i.text, i.place).to_lowercase().contains(&q))).collect();
        table(ui, "issues", &[("", 40.), ("Title or character", 290.), ("Date", 80.), ("What", 400.), ("Where", 420.)], v.len(), |ui, i, c| {
            let x = v[i];
            match c {
                0 => {
                    let title = d.w.title(&x.key).is_some();
                    if (title || d.w.person(&x.key).is_some()) && ui.link("edit").clicked() {
                        if title {
                            self.edit_title(&x.key, Date::parse(&x.date).unwrap_or(s.date));
                            s.goto = Some(Page::Titles);
                        } else {
                            self.who = Some((x.key.clone(), if x.text.contains("mother") { "mother" } else if x.text.contains("father") { "father" } else { "birth" }.into(), String::new(), String::new()));
                        }
                    }
                }
                1 => {
                    if d.w.title(&x.key).is_some() {
                        if ui.link(&x.key).on_hover_text(d.w.name(&x.key)).clicked() {
                            if let Some(t) = Date::parse(&x.date) {
                                s.set_date(t);
                            }
                            s.open_title(&x.key);
                        }
                    } else if ui.link(&x.key).clicked() {
                        self.find_person = x.key.clone();
                        s.goto = Some(Page::Characters);
                    }
                }
                2 => drop(ui.label(&x.date)),
                3 => drop(ui.label(&x.text).on_hover_text(&x.text)),
                _ => place(ui, s, &x.place),
            }
        });
    }

    fn errors(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        head(ui, "CK3 errors", "The game's own log and ck3-tiger's reports, one line for each cause. Tiger is not started from here: one run for each change, never in a loop.");
        ui.horizontal(|ui| {
            for (i, n) in ["Error log", "Tiger report", "Tiger: what changed"].iter().enumerate() {
                if ui.selectable_label(self.err_tab == i, *n).clicked() {
                    self.err_tab = i;
                    self.err_sel = None;
                }
            }
            ui.add(egui::TextEdit::singleline(&mut self.err_find).hint_text("Filter").desired_width(220.));
        });
        let name = |p: &PathBuf| p.file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
        if self.err_tab > 0 {
            if d.tiger.is_empty() {
                ui.label("No tiger reports in the project's folder.");
                return;
            }
            if self.tiger.is_none() {
                match errors::read_tiger(&d.tiger[0]) {
                    Ok((n, g)) => self.tiger = Some((d.tiger[0].clone(), n, g)),
                    Err(e) => {
                        ui.colored_label(RED, e);
                        return;
                    }
                }
            }
            let mut now = self.tiger.as_ref().unwrap().0.clone();
            // the run before it of the same copy: a Dev run says little against one of the beta
            let copy = |p: &PathBuf| name(p).split('_').take(2).collect::<Vec<_>>().join("_");
            let mut old = self.tiger_old.clone().or_else(|| d.tiger.iter().skip_while(|p| **p != now).skip(1).find(|p| copy(p) == copy(&now)).cloned());
            let was = (now.clone(), self.tiger_old.clone());
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("tnew").width(330.).selected_text(name(&now)).show_ui(ui, |ui| d.tiger.iter().take(60).for_each(|p| drop(ui.selectable_value(&mut now, p.clone(), name(p)))));
                if self.err_tab == 2 {
                    ui.label("against");
                    egui::ComboBox::from_id_salt("told").width(330.).selected_text(old.as_ref().map(name).unwrap_or_default()).show_ui(ui, |ui| d.tiger.iter().take(60).for_each(|p| drop(ui.selectable_value(&mut old, Some(p.clone()), name(p)))));
                }
            });
            if now != was.0 {
                match errors::read_tiger(&now) {
                    Ok((n, g)) => self.tiger = Some((now.clone(), n, g)),
                    Err(e) => s.bad(e),
                }
                self.tiger_diff = None;
            }
            if old != was.1 {
                self.tiger_old = old.clone();
                self.tiger_diff = None;
            }
            if self.err_tab == 2 && self.tiger_diff.is_none() {
                match old.map(|o| errors::compare_tiger(&o, &now)) {
                    Some(Ok(x)) => self.tiger_diff = Some(x),
                    Some(Err(e)) => s.bad(e),
                    None => {}
                }
            }
        }
        let empty = vec![];
        let (note, g): (String, &Vec<errors::Group>) = match self.err_tab {
            0 => match &d.log {
                Ok((n, g)) => (format!("{n} messages, {} causes", g.len()), g),
                Err(e) => (e.clone(), &empty),
            },
            1 => self.tiger.as_ref().map(|t| (format!("{} reports, {} causes", t.1, t.2.len()), &t.2)).unwrap(),
            _ => self.tiger_diff.as_ref().map_or((String::new(), &empty), |x| (format!("{} new, {} gone. The new ones:", x.0.iter().map(|g| g.count).sum::<usize>(), x.1.iter().map(|g| g.count).sum::<usize>()), &x.0)),
        };
        ui.label(RichText::new(note).weak());
        let q = self.err_find.to_lowercase();
        let v: Vec<usize> = (0..g.len()).filter(|i| q.is_empty() || g[*i].first.to_lowercase().contains(&q) || g[*i].kind.contains(&q) || g[*i].places.iter().any(|p| p.to_lowercase().contains(&q))).collect();
        egui::Panel::bottom("err_one").default_size(230.).resizable(true).show(ui, |ui| {
            let Some(x) = self.err_sel.and_then(|i| g.get(i)) else {
                ui.label(RichText::new("Click a cause for its places").weak());
                return;
            };
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.label(&x.first);
                x.places.iter().for_each(|p| place(ui, s, p));
            });
        });
        table(ui, "errs", &[("Times", 60.), ("Level", 70.), ("Kind", 190.), ("First message", 700.)], v.len(), |ui, r, c| {
            let x = &g[v[r]];
            match c {
                0 => drop(ui.label(x.count.to_string())),
                1 => drop(ui.colored_label(match x.level.as_str() { "error" | "fatal" => RED, "warning" => GOLD, _ => ui.visuals().text_color() }, &x.level)),
                2 => drop(ui.label(&x.kind)),
                _ => {
                    if ui.selectable_label(self.err_sel == Some(v[r]), x.first.replace('\n', " ").chars().take(220).collect::<String>()).clicked() {
                        self.err_sel = Some(v[r]);
                    }
                }
            }
        });
    }

    fn base_game(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        let v = &d.vanilla;
        head(ui, "Still base game", "History taken over from the base game: same name and same birth, once the calendar is added. On the map, choose 'Base game, own or made-up'.");
        egui::Panel::right("cent").default_size(470.).show(ui, |ui| {
            ui.label(RichText::new("The starts").size(16.).color(GOLD));
            for (n, all, b, m, none) in &v.starts {
                ui.label(format!("{n}: {}% base game, {}% made-up lords, {}% our own{}", b * 100 / all, m * 100 / all, (all - b - m - none) * 100 / all, if *none > 0 { format!(", {none} empty") } else { String::new() }));
            }
            ui.add_space(8.);
            ui.label(RichText::new("Every century: who holds the counties").size(16.).color(GOLD));
            ui.horizontal(|ui| {
                for (c, n) in [(egui::Color32::from_rgb(196, 160, 82), "our own"), (egui::Color32::from_rgb(120, 112, 100), "made-up"), (egui::Color32::from_rgb(78, 118, 168), "base game")] {
                    ui.colored_label(c, "■");
                    ui.label(n);
                }
            });
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                for (y, held, made, base) in v.centuries.iter().rev() {
                    ui.horizontal(|ui| {
                        if ui.add_sized([72., 16.], egui::Button::new(d.w.project().calendar.label(*y)).small()).clicked() {
                            s.set_date(Date(*y, 1, 1));
                            s.goto = Some(Page::Map);
                        }
                        let (r, resp) = ui.allocate_exact_size(vec2(340., 14.), egui::Sense::hover());
                        ui.painter().rect_filled(r, 2., egui::Color32::from_rgb(40, 42, 47));
                        let mut x = r.left();
                        for (n, c) in [(held - made - base, egui::Color32::from_rgb(196, 160, 82)), (*made, egui::Color32::from_rgb(120, 112, 100)), (*base, egui::Color32::from_rgb(78, 118, 168))] {
                            let w = r.width() * n as f32 / d.sets.land.max(1) as f32;
                            ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(x, r.top()), vec2(w, r.height())), 0., c);
                            x += w;
                        }
                        resp.on_hover_text(format!("{held} of {} counties held: {} our own, {made} made-up, {base} base game", d.sets.land, held - made - base));
                    });
                }
            });
        });
        ui.checkbox(&mut self.van_start, "Only those held by a base game character at the main start");
        let rows: Vec<&vanilla::Row> = v.rows.iter().filter(|r| !self.van_start || r.at_start).collect();
        ui.label(RichText::new(format!("{} titles; {} of {} characters are the base game's", rows.len(), v.vanilla_people, v.people)).weak());
        table(ui, "van", &[("Title", 200.), ("Rank", 44.), ("Base game", 80.), ("Changes", 70.), ("Holder at the start", 260.)], rows.len(), |ui, i, c| {
            let r = rows[i];
            match c {
                0 => {
                    if ui.link(&r.name).on_hover_text(&r.title).clicked() {
                        s.open_title(&r.title);
                    }
                }
                1 => drop(ui.label(["", "c", "d", "k", "e", "h"][tier(&r.title)])),
                2 => drop(ui.label(format!("{:.0}%", r.percent))),
                3 => drop(ui.label(format!("{} of {}", r.vanilla, r.changes))),
                _ => drop(ui.label(if r.holder.is_empty() { String::new() } else { d.w.person_name(&r.holder) + if r.at_start { "  (base game)" } else { "" } })),
            }
        });
    }

    fn monad(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        let p = d.w.project().clone();
        head(ui, "Monad and porting", "Above: whether the sealed base knows every file of the installed game. Below: what another mod needs to run on top of it.");
        if self.monad.is_none() && self.monad_job.is_none() {
            let q = p.clone();
            self.monad_job = job(ui.ctx(), move || port::status(&q));
        }
        if let Some(r) = self.monad_job.as_ref().and_then(|r| r.try_recv().ok()) {
            self.monad_job = None;
            match r {
                Ok(x) => self.monad = Some(x),
                Err(e) => {
                    s.bad(e);
                    self.monad = Some(Default::default());
                }
            }
        }
        match &self.monad {
            None => drop(ui.spinner()),
            Some(m) => {
                let fresh = m.new.is_empty() && m.gone.is_empty() && m.changed.is_empty() && m.missing.is_empty();
                ui.colored_label(if fresh { GREEN } else { GOLD }, if fresh { format!("Up to date with {}", m.version) } else { format!("Not in step with the game (base: {})", m.version) });
                ui.label(m.by_state.iter().map(|(k, n)| format!("{n} {k}")).collect::<Vec<_>>().join(", "));
                for (t, v) in [("New in the game, not decided", &m.new), ("Gone from the game", &m.gone), ("Changed by the game since the base was made", &m.changed), ("Marked as our copy, but missing", &m.missing)] {
                    if !v.is_empty() {
                        ui.collapsing(format!("{t}: {}", v.len()), |ui| v.iter().take(300).for_each(|f| drop(ui.label(f))));
                    }
                }
            }
        }
        ui.separator();
        ui.label(RichText::new("Port a mod").size(16.).color(GOLD));
        ui.horizontal(|ui| {
            edit(ui, "Folder of the mod", &mut self.port_src, 560.).on_hover_text("Workshop mods lie in steamapps/workshop/content/1158310/<number>");
        });
        ui.horizontal(|ui| {
            edit(ui, "New folder for the copy", &mut self.port_out, 540.).on_hover_text("Leave empty to look only. The mod itself is never changed.");
        });
        ui.horizontal(|ui| {
            let busy = self.port_job.is_some();
            let go = ui.add_enabled(!busy && !self.port_src.trim().is_empty(), egui::Button::new(if self.port_out.trim().is_empty() { "Look at it" } else { "Write the converted copy" })).clicked();
            if busy {
                ui.spinner();
            }
            ui.label(RichText::new("Renames titles, faiths and rites, moves dates, and merges changes to game files into the base's copies.").weak());
            if go {
                let clean = |x: &str| PathBuf::from(x.trim().trim_matches('"'));
                let (d, a, b) = (d.clone(), clean(&self.port_src), clean(&self.port_out));
                self.port_job = job(ui.ctx(), move || port::port(&d.w, &a, Some(b.as_path()).filter(|b| !b.as_os_str().is_empty())));
            }
        });
        if let Some(r) = self.port_job.as_ref().and_then(|r| r.try_recv().ok()) {
            self.port_job = None;
            match r {
                Ok(x) => {
                    if !x.out.is_empty() {
                        s.ok(format!("Written to {}", x.out));
                    }
                    self.port_rep = Some(x)
                }
                Err(e) => s.bad(e),
            }
        }
        let Some(r) = &self.port_rep else { return };
        ui.label(RichText::new(&r.from).strong());
        ui.label(format!("{} to add, {} merged, {} by hand, {} switched off by the base, {} pictures and sounds", r.count("add"), r.count("merge"), r.count("by hand"), r.count("off"), r.count("asset")));
        r.notes.iter().for_each(|n| drop(ui.colored_label(GOLD, n)));
        ui.checkbox(&mut self.port_hand, "Only what needs a person");
        let v: Vec<&port::PortFile> = r.files.iter().filter(|f| f.action != "asset" && (!self.port_hand || f.action == "by hand" || !f.also_ours.is_empty() || !f.unknown.is_empty())).collect();
        table(ui, "port", &[("File", 420.), ("Do", 70.), ("Dates", 50.), ("Renamed", 70.), ("Why, and what to look at", 500.)], v.len(), |ui, i, c| {
            let f = v[i];
            match c {
                0 => drop(ui.label(&f.path)),
                1 => drop(ui.colored_label(if f.action == "by hand" { GOLD } else { GREEN }, f.action)),
                2 => drop(ui.label(f.dates.to_string())),
                3 => drop(ui.label(f.renamed.len().to_string()).on_hover_text(f.renamed.iter().take(40).map(|(a, b)| format!("{a} -> {b}")).collect::<Vec<_>>().join("\n"))),
                _ => {
                    let mut t = vec![f.why.clone()];
                    if !f.also_ours.is_empty() {
                        t.push(format!("defined in the base too: {}", f.also_ours.join(", ")));
                    }
                    if !f.unknown.is_empty() {
                        t.push(format!("not in the base: {}", f.unknown.join(", ")));
                    }
                    t.retain(|x| !x.is_empty());
                    let t = t.join("; ");
                    ui.label(&t).on_hover_text(&t);
                }
            }
        });
    }

    fn calendar(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        let c = &d.w.project().calendar;
        head(ui, "Calendar", &format!("The mod counts {} years more than the real calendar. There is no year 0. Offset and eras are set in lr_toolkit/projects.", c.offset));
        ui.horizontal(|ui| {
            edit(ui, "Any date", &mut self.cal, 160.).on_hover_text("6066.1.1, 1066 AD or 44 BC");
        });
        match c.read(&self.cal) {
            Some(x) => {
                egui::Grid::new("cal").show(ui, |ui| {
                    for (a, b) in c.all(x.0) {
                        ui.label(a);
                        ui.label(RichText::new(b).size(16.).color(GOLD));
                        ui.end_row();
                    }
                });
                if ui.button("Map at this date").clicked() {
                    s.set_date(x);
                    s.goto = Some(Page::Map);
                }
            }
            None => drop(ui.colored_label(RED, "Not a date. Write 6066.1.1, 1066 AD or 44 BC.")),
        }
        ui.separator();
        ui.label(RichText::new("Move the dates of a script file").size(16.).color(GOLD));
        ui.label(RichText::new("Comments and quoted text stay. Dates that are moved already are left alone, so a second run does no harm.").weak());
        egui::Grid::new("shift").num_columns(2).show(ui, |ui| {
            edit(ui, "File", &mut self.cal_in, 620.);
            ui.end_row();
            edit(ui, "New file", &mut self.cal_out, 620.);
            ui.end_row();
            ui.label("Years");
            ui.add(egui::DragValue::new(&mut self.cal_by));
            ui.end_row();
        });
        if ui.button("Write the new file").clicked() {
            let (i, o) = (PathBuf::from(self.cal_in.trim().trim_matches('"')), PathBuf::from(self.cal_out.trim().trim_matches('"')));
            let by = self.cal_by;
            let r = if o.as_os_str().is_empty() || o.exists() {
                Err("The new file needs a name that is not taken.".to_string())
            } else if o.starts_with(&d.w.project().mod_path) {
                Err("Write it outside the mod, look at it, then copy it over.".into())
            } else {
                std::fs::read_to_string(&i).map_err(|e| format!("{}: {e}", i.display())).and_then(|t| {
                    let (from, to) = if by > 0 { (-4000, 1999) } else { (c.offset - 4000, 9999) };
                    let (t, n) = calendar::shift_script(&t, by, from, to);
                    project::save(&o, &t).map(|_| n)
                })
            };
            match r {
                Ok(n) => s.ok(format!("{n} dates moved, written to {}", o.display())),
                Err(e) => s.bad(e),
            }
        }
    }

    fn tools(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        head(ui, "Your own tools", "A tool is a question to the mod, kept as a small JSON file in lr_toolkit/tools. Fill in the form, run it, save it. No programming, and the file can be shared.");
        egui::Panel::left("tool_list").default_size(250.).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                for t in self.tool_list.clone() {
                    if ui.selectable_label(self.tool.file == t.file, &t.name).on_hover_text(&t.about).clicked() {
                        self.tool = t;
                        self.tool_out = None;
                    }
                }
                self.tool_bad.iter().for_each(|b| drop(ui.colored_label(RED, b)));
                ui.add_space(8.);
                if ui.button("New tool").clicked() {
                    self.tool = tools::Tool { name: "New tool".into(), from: "titles".into(), show: vec!["key".into(), "name".into()], ..Default::default() };
                    self.tool_out = None;
                }
            });
        });
        let t = &mut self.tool;
        ui.horizontal(|ui| {
            edit(ui, "Name", &mut t.name, 260.);
            edit(ui, "What it is for", &mut t.about, 420.);
        });
        ui.horizontal(|ui| {
            ui.label("Look through");
            let was = t.from.clone();
            egui::ComboBox::from_id_salt("from").selected_text(&t.from).show_ui(ui, |ui| tools::SOURCES.iter().for_each(|x| drop(ui.selectable_value(&mut t.from, x.0.to_string(), x.0))));
            if was != t.from {
                let f = tools::fields(&t.from);
                t.show.retain(|x| f.contains(&x.as_str()));
                t.tests.retain(|x| x.first().is_some_and(|x| f.contains(&x.as_str())));
                t.count_by.clear();
            }
            if t.from == "files" {
                edit(ui, "Folder", &mut t.folder, 180.);
                edit(ui, "Lines that match", &mut t.pattern, 300.);
            } else if t.from != "lore" && t.from != "issues" {
                edit(ui, "At", &mut t.at, 90.).on_hover_text("Empty: the main start");
            }
        });
        let fields = tools::fields(&t.from);
        let mut gone = None;
        for (i, x) in t.tests.iter_mut().enumerate() {
            x.resize(3, String::new());
            ui.horizontal(|ui| {
                ui.label(if i == 0 { "where" } else { "and" });
                egui::ComboBox::from_id_salt(("f", i)).width(140.).selected_text(&x[0]).show_ui(ui, |ui| fields.iter().for_each(|f| drop(ui.selectable_value(&mut x[0], f.to_string(), *f))));
                egui::ComboBox::from_id_salt(("o", i)).width(90.).selected_text(&x[1]).show_ui(ui, |ui| tools::OPS.iter().for_each(|f| drop(ui.selectable_value(&mut x[1], f.to_string(), *f))));
                if !matches!(x[1].as_str(), "present" | "missing") {
                    ui.add(egui::TextEdit::singleline(&mut x[2]).desired_width(220.));
                }
                if ui.small_button("x").clicked() {
                    gone = Some(i);
                }
            });
        }
        gone.map(|i| t.tests.remove(i));
        ui.horizontal(|ui| {
            if ui.button("Add a condition").clicked() {
                t.tests.push(vec![fields.first().unwrap_or(&"").to_string(), "has".into(), String::new()]);
            }
            ui.menu_button(format!("Columns: {}", t.show.join(", ")), |ui| {
                for f in fields {
                    let mut on = t.show.iter().any(|x| x == f);
                    if ui.checkbox(&mut on, *f).changed() {
                        if on { t.show.push(f.to_string()) } else { t.show.retain(|x| x != f) }
                    }
                }
            });
            egui::ComboBox::from_id_salt("count").selected_text(if t.count_by.is_empty() { "List them".into() } else { format!("Count by {}", t.count_by) }).show_ui(ui, |ui| {
                ui.selectable_value(&mut t.count_by, String::new(), "List them");
                fields.iter().for_each(|f| drop(ui.selectable_value(&mut t.count_by, f.to_string(), format!("Count by {f}"))));
            });
        });
        ui.horizontal(|ui| {
            if ui.button(RichText::new("Run").strong()).clicked() {
                self.tool_out = Some(tools::run(&d.w, t, &|| d.issues.clone()));
            }
            if ui.button("Save tool").clicked() {
                if t.file.is_empty() {
                    t.file = format!("{}.json", project::safe_name(&t.name).to_lowercase());
                }
                let home = &d.w.project().home;
                let r = serde_json::to_string_pretty(t).map_err(|e| e.to_string()).and_then(|x| project::save(&home.join("tools").join(&t.file), &x));
                match r {
                    Ok(_) => s.ok(format!("Saved as tools/{}", t.file)),
                    Err(e) => s.bad(e),
                }
                (self.tool_list, self.tool_bad) = tools::load_all(home);
            }
            if let Some(Ok(x)) = &self.tool_out {
                if ui.button("Save the list as CSV").clicked() {
                    let f = d.w.project().home.join("drafts/lists").join(format!("{}.csv", project::safe_name(&t.name)));
                    s.tell(project::save(&f, &x.csv()).map(|_| f));
                }
                ui.label(format!("{} rows", x.rows.len()));
            }
        });
        ui.separator();
        match &self.tool_out {
            Some(Err(e)) => drop(ui.colored_label(RED, e)),
            Some(Ok(x)) => {
                let cols: Vec<(&str, f32)> = x.columns.iter().map(|c| (c.as_str(), if matches!(c.as_str(), "text" | "summary" | "titles") { 420. } else { 180. })).collect();
                let keys: Vec<bool> = x.columns.iter().map(|c| matches!(c.as_str(), "key" | "duchy" | "kingdom" | "empire" | "liege" | "de_jure" | "top_title")).collect();
                table(ui, &format!("out{}", x.columns.join("")), &cols, x.rows.len(), |ui, r, c| {
                    let v = &x.rows[r][c];
                    if keys[c] && d.w.title(v).is_some() {
                        if ui.link(v).clicked() {
                            s.open_title(v)
                        }
                    } else {
                        ui.label(v);
                    }
                });
            }
            None => {}
        }
    }

    fn notes(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        let home = &d.w.project().home;
        head(ui, "Notes", "One small file each in lr_toolkit/notes, so they travel with the workspace repository. Link a note to titles, characters or dates.");
        egui::Panel::left("note_list").default_size(330.).show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("New note").clicked() {
                    self.new_note(vec![]);
                }
                ui.checkbox(&mut self.note_done, "Show done");
            });
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                for n in self.notes.iter().filter(|n| self.note_done || !n.done) {
                    let t = RichText::new(&n.title);
                    if ui.selectable_label(self.note.file == n.file, if n.done { t.weak().strikethrough() } else { t }).on_hover_text(n.about.join(", ")).clicked() {
                        self.note = n.clone();
                        self.note_about = n.about.join(", ");
                    }
                }
            });
        });
        let n = &mut self.note;
        ui.add(egui::TextEdit::singleline(&mut n.title).hint_text("Title").desired_width(560.));
        ui.horizontal(|ui| {
            edit(ui, "About", &mut self.note_about, 500.).on_hover_text("k_warlord_dumnonia, 6066.1.1, a character key");
        });
        let about: Vec<String> = self.note_about.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
        ui.horizontal_wrapped(|ui| {
            for a in &about {
                if d.w.title(a).is_some() {
                    if ui.link(d.w.name(a)).clicked() {
                        s.open_title(a);
                    }
                } else if d.w.person(a).is_some() {
                    if ui.link(d.w.person_name(a)).clicked() {
                        self.find_person = a.clone();
                        s.goto = Some(Page::Characters);
                    }
                } else if let Some(x) = Date::key(a) {
                    if ui.link(d.w.project().calendar.label(x.0)).clicked() {
                        s.set_date(x);
                        s.goto = Some(Page::Map);
                    }
                }
            }
        });
        ui.add(egui::TextEdit::multiline(&mut n.body).desired_width(760.).desired_rows(18));
        ui.horizontal(|ui| {
            ui.checkbox(&mut n.done, "Done");
            if ui.add_enabled(!n.title.trim().is_empty(), egui::Button::new("Save")).clicked() {
                n.about = about;
                match notes::store(home, n) {
                    Ok(_) => s.ok(format!("Saved as notes/{}", n.file)),
                    Err(e) => s.bad(e),
                }
                self.notes = notes::load(home).0;
            }
        });
    }

    fn titles(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        let w = &d.w;
        head(ui, "Title history", "Every entry of a title. Click one to take it into the form below, change it, and put it on the list. Nothing is written until you write the list.");
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.title_find).hint_text("Find a title").desired_width(300.));
            if let Some(t) = w.title(&self.title) {
                ui.label(RichText::new(w.name(&t.key)).size(18.).color(GOLD));
                ui.label(RichText::new(&t.key).weak());
                if ui.button("On the map").clicked() {
                    s.open_title(&t.key);
                }
            }
        });
        if self.title_find.len() > 2 {
            let q = self.title_find.to_lowercase();
            let mut hit: Vec<(usize, &String, String)> = w
                .title_ix
                .iter()
                .filter(|(k, _)| !k.starts_with("b_"))
                .filter_map(|(k, i)| {
                    let n = w.name(k);
                    let l = n.to_lowercase();
                    (l.contains(&q) || k.contains(&q)).then(|| ((l != q && *k != q) as usize * 100 + s.state.holder[*i as usize].is_none() as usize * 10 + 5 - tier(k), k, n))
                })
                .collect();
            hit.sort();
            let pick = hit.iter().take(8).find(|(_, k, n)| ui.link(format!("{n}  ({k})")).clicked()).map(|x| x.1.clone());
            if let Some(k) = pick {
                self.edit_title(&k, s.date);
                self.title_find.clear();
            }
        }
        let Some(&t) = w.title_ix.get(&self.title) else { return };
        let es = &w.hist[t as usize];
        egui::Panel::bottom("title_edit").default_size(210.).show(ui, |ui| {
            ui.add_space(8.);
            egui::Grid::new("ted").num_columns(2).show(ui, |ui| {
                edit(ui, "Date", &mut self.ed_date, 110.).on_hover_text("6066.1.1, 1066 AD or 44 BC");
                ui.end_row();
                ui.label("Field");
                egui::ComboBox::from_id_salt("tf").selected_text(self.ed_field.replace('_', " ")).show_ui(ui, |ui| write::TITLE_FIELDS.iter().for_each(|f| drop(ui.selectable_value(&mut self.ed_field, f.to_string(), f.replace('_', " ")))));
                ui.end_row();
                ui.label("Value");
                ui.horizontal(|ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut self.ed_value).desired_width(440.));
                    let v = self.ed_value.trim();
                    let known = match self.ed_field.as_str() {
                        "holder" => w.person(v).map(|_| w.person_name(v)),
                        "government" => None,
                        _ => w.title(v).map(|_| w.name(v)),
                    };
                    if let Some(n) = &known {
                        ui.colored_label(GREEN, n);
                    }
                    let q = v.to_lowercase();
                    if r.has_focus() && known.is_none() && q.len() > 2 {
                        let offer: Vec<(String, String)> = if self.ed_field == "holder" {
                            w.people.iter().filter(|p| p.key.to_lowercase().contains(&q) || p.name.to_lowercase().contains(&q)).take(10).map(|p| (p.key.clone(), format!("{}, born {}", w.person_name(&p.key), p.birth.map_or("?".into(), |b| b.to_string())))).collect()
                        } else if self.ed_field == "government" {
                            let g: std::collections::BTreeSet<&String> = w.hist.iter().flatten().filter_map(|e| e.government.as_ref()).filter(|g| g.contains(&q)).collect();
                            g.into_iter().take(10).map(|g| (g.clone(), String::new())).collect()
                        } else {
                            let mut v: Vec<&String> = w.title_ix.keys().filter(|k| tier(k) > tier(&self.title) && (k.contains(&q) || w.name(k).to_lowercase().contains(&q))).collect();
                            v.sort_by_key(|k| (tier(k), k.len(), k.to_string()));
                            v.into_iter().take(10).map(|k| (k.clone(), w.name(k))).collect()
                        };
                        egui::Popup::from_response(&r).open(!offer.is_empty()).show(|ui| {
                            for (k, n) in offer {
                                if ui.selectable_label(false, format!("{k}   {n}")).is_pointer_button_down_on() {
                                    self.ed_value = k;
                                }
                            }
                        });
                    }
                });
                ui.end_row();
                edit(ui, "Why", &mut self.ed_note, 440.).on_hover_text("Goes into the file as a comment with today's date");
                ui.end_row();
            });
            ui.horizontal(|ui| {
                let at = w.project().calendar.read(&self.ed_date);
                let mut put = |s: &mut Shared, value: Option<String>| match at {
                    Some(x) => {
                        s.queue([write::Change::Title { title: self.title.clone(), date: x.to_string(), field: self.ed_field.clone(), value, note: self.ed_note.trim().to_string() }]);
                        self.ed_note.clear();
                    }
                    None => s.bad("This is not a date."),
                };
                if ui.add_enabled(!self.ed_value.trim().is_empty(), egui::Button::new("Put on the list")).clicked() {
                    put(s, Some(self.ed_value.trim().to_string()));
                }
                let there = at.is_some_and(|x| es.iter().any(|e| e.date == x && field_of(e, &self.ed_field).is_some()));
                if ui.add_enabled(there, egui::Button::new("Take this entry out")).on_hover_text("The entry before it then goes on").clicked() {
                    put(s, None);
                }
            });
            // what waits for this title already
            for c in s.list.iter().filter(|c| matches!(c, write::Change::Title { title, .. } if *title == self.title)) {
                ui.colored_label(GOLD, format!("Waiting: {}", c.say(w)));
            }
        });
        let cols = [("Date", 90.), ("Year", 80.), ("Holder", 300.), ("Liege", 210.), ("De jure liege", 210.), ("Government", 220.), ("Where", 320.)];
        let mut take = None;
        table(ui, "hist", &cols, es.len(), |ui, i, c| {
            let e = &es[i];
            let mut cell = |ui: &mut Ui, f: &'static str, shown: String, v: &Option<String>| {
                if let Some(v) = v {
                    if ui.selectable_label(self.ed_field == f && self.ed_date == e.date.to_string(), shown).on_hover_text(v).clicked() {
                        take = Some((e.date, f, v.clone()));
                    }
                }
            };
            let title = |v: &Option<String>| v.as_ref().map(|v| if v == "0" { "nobody".into() } else { w.name(v) }).unwrap_or_default();
            match c {
                0 => drop(ui.label(e.date.to_string())),
                1 => drop(ui.label(w.project().calendar.label(e.date.0))),
                2 => cell(ui, "holder", e.holder.as_ref().map(|h| if h == "0" { "nobody".into() } else { w.person_name(h) }).unwrap_or_default(), &e.holder),
                3 => cell(ui, "liege", title(&e.liege), &e.liege),
                4 => cell(ui, "de_jure_liege", title(&e.de_jure), &e.de_jure),
                5 => cell(ui, "government", e.government.clone().unwrap_or_default(), &e.government),
                _ => place(ui, s, &w.at(e.file, e.line)),
            }
        });
        if let Some((at, f, v)) = take {
            self.ed_date = at.to_string();
            self.ed_field = f.into();
            self.ed_value = v;
        }
    }

    fn person_window(&mut self, ui: &mut Ui, s: &mut Shared) {
        let Some((k, mut f, mut v, mut note)) = self.who.clone() else { return };
        let d = s.d.clone();
        let w = &d.w;
        let Some(p) = w.person(&k) else {
            self.who = None;
            return;
        };
        let (mut open, mut done) = (true, false);
        egui::Window::new(format!("Change {}", w.person_name(&k))).id(egui::Id::new("person_change")).open(&mut open).collapsible(false).default_pos([500., 260.]).show(ui.ctx(), |ui| {
            ui.label(RichText::new(&k).weak());
            let now = |f: &str| match f {
                "name" => p.name.clone(),
                "birth" => p.birth.map_or(String::new(), |x| x.to_string()),
                "death" => p.death.map_or(String::new(), |x| x.to_string()),
                "father" => p.father.clone(),
                "mother" => p.mother.clone(),
                "dynasty" => p.dynasty.clone(),
                "dynasty_house" => p.house.clone(),
                "culture" => p.culture.clone(),
                "rite" => p.faith.clone(),
                "female" => if p.female { "yes".into() } else { String::new() },
                _ => String::new(),
            };
            egui::Grid::new("pw").num_columns(2).show(ui, |ui| {
                ui.label("Field");
                egui::ComboBox::from_id_salt("pf").selected_text(f.replace('_', " ")).show_ui(ui, |ui| write::PERSON_FIELDS[..10].iter().for_each(|x| drop(ui.selectable_value(&mut f, x.to_string(), x.replace('_', " ")))));
                ui.end_row();
                ui.label("Now");
                ui.label(if now(&f).is_empty() { "(nothing)".into() } else { now(&f) });
                ui.end_row();
                edit(ui, "New", &mut v, 380.);
                ui.end_row();
                edit(ui, "Why", &mut note, 380.);
                ui.end_row();
            });
            ui.horizontal(|ui| {
                let mut put = |value| {
                    s.queue([write::Change::Person { person: k.clone(), field: f.clone(), value, note: note.trim().into() }]);
                    done = true;
                };
                if ui.add_enabled(!v.trim().is_empty(), egui::Button::new("Put on the list")).clicked() {
                    put(Some(v.trim().to_string()));
                }
                if ui.add_enabled(!now(&f).is_empty() && !matches!(f.as_str(), "name" | "birth" | "culture" | "rite"), egui::Button::new("Take it out")).clicked() {
                    put(None);
                }
            });
        });
        self.who = (open && !done).then_some((k, f, v, note));
    }

    fn changes(&mut self, ui: &mut Ui, s: &mut Shared) {
        let d = s.d.clone();
        let w = &d.w;
        let p = w.project();
        head(ui, "Changes to write", "What waits, and what it does to the files. The whole mod is checked with the changes before anything is written, and every write can be undone.");
        // the preview follows the list by itself
        if self.plan_turn != s.turn && self.plan_job.is_none() {
            self.plan_turn = s.turn;
            self.sure = false;
            self.plan = None;
            if !s.list.is_empty() {
                let (d, l) = (d.clone(), s.list.clone());
                self.plan_job = job(ui.ctx(), move || Ok(write::plan(&d.w, &l)));
            }
        }
        if let Some(r) = self.plan_job.as_ref().and_then(|r| r.try_recv().ok()) {
            self.plan_job = None;
            self.plan = r.ok();
        }
        egui::Panel::right("writes").default_size(330.).show(ui, |ui| {
            ui.label(RichText::new("Written so far").size(16.).color(GOLD));
            if self.records.is_empty() {
                ui.label(RichText::new("Nothing yet").weak());
            }
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                for r in &self.records {
                    ui.group(|ui| {
                        ui.set_width(ui.available_width());
                        ui.label(format!("{}  {}", r.made, r.branch));
                        ui.label(if r.what.is_empty() { format!("{} in {}", many(r.changes.len(), "change"), many(r.files.len(), "file")) } else { format!("{}, {}", r.what, many(r.files.len(), "file")) }).on_hover_text(r.changes.iter().take(25).map(|c| c.say(w)).collect::<Vec<_>>().join("\n"));
                        ui.horizontal(|ui| {
                            if r.undone {
                                ui.label(RichText::new("Undone").weak());
                            } else if self.sure_undo.as_ref() == Some(&r.folder) {
                                if ui.button(RichText::new("Yes, put the files back").color(RED)).clicked() {
                                    match write::undo(p, r) {
                                        Ok(_) => {
                                            // nothing is lost: the changes go back on the list
                                            let mut l = r.changes.clone();
                                            s.list.drain(..).for_each(|c| write::add(&mut l, c));
                                            s.list = l;
                                            s.save_list();
                                            s.ok(if r.what.is_empty() { "Undone. The changes are back on the list." } else { "Undone. The files are as they were." });
                                            s.reload = true;
                                        }
                                        Err(e) => s.bad(e),
                                    }
                                    self.sure_undo = None;
                                }
                                if ui.button("No").clicked() {
                                    self.sure_undo = None;
                                }
                            } else if ui.button("Undo").clicked() {
                                self.sure_undo = Some(r.folder.clone());
                            }
                            if ui.button("Backup").clicked() {
                                open_folder(&r.folder);
                            }
                        });
                    });
                }
            });
        });
        if s.list.is_empty() {
            ui.label("Nothing waits. Changes come here from the map, from Title history, from History faults, from Characters and from Bookmarks.");
            return;
        }
        let mut gone = None;
        egui::ScrollArea::vertical().id_salt("list").max_height(190.).show(ui, |ui| {
            for (i, c) in s.list.iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui.small_button("x").on_hover_text("Take it off the list").clicked() {
                        gone = Some(i);
                    }
                    ui.label(c.say(w));
                });
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Empty the list").clicked() {
                s.list.clear();
                s.save_list();
            }
            if ui.button("Check again").on_hover_text("After you changed files by hand: reads the mod and works the preview out anew").clicked() {
                s.reload = true;
            }
        });
        if let Some(i) = gone {
            s.list.remove(i);
            s.save_list();
        }
        ui.separator();
        let Some(pl) = &self.plan else {
            if !s.list.is_empty() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Trying it on the whole mod");
                });
            }
            return;
        };
        for x in &pl.stops {
            ui.colored_label(RED, format!("Stops it: {x}"));
        }
        if pl.stops.is_empty() && pl.files.is_empty() {
            ui.colored_label(GOLD, "The mod says all this already. There is nothing to write.");
        }
        let mut write_now = false;
        if pl.ready() {
            ui.horizontal(|ui| {
                let (n, g) = (pl.new_faults.len(), pl.gone_faults.len());
                ui.colored_label(if n > 0 { RED } else { GREEN }, format!("{}, {g} fewer", many(n, "new fault")));
                let to = p.mod_path.file_name().unwrap_or_default().to_string_lossy();
                if self.sure {
                    let b = if pl.branch.is_empty() { String::new() } else { format!(", branch {}", pl.branch) };
                    ui.label(RichText::new(format!("Write {} into {to}{b}?", many(pl.files.len(), "file"))).strong());
                    write_now = ui.button(RichText::new("Yes, write").color(GOLD)).clicked();
                    if ui.button("No").clicked() {
                        self.sure = false;
                    }
                } else if ui.button(RichText::new("Write to the mod").strong()).clicked() {
                    self.sure = true;
                }
            });
        }
        egui::ScrollArea::vertical().id_salt("plan").auto_shrink(false).show(ui, |ui| {
            for i in pl.new_faults.iter().take(60) {
                ui.colored_label(if i.level == "error" { RED } else { GOLD }, format!("New fault: {} ({}) {}", i.key, i.kind.replace('_', " "), i.text));
            }
            pl.warnings.iter().for_each(|x| drop(ui.colored_label(GOLD, format!("Look at: {x}"))));
            pl.after.iter().for_each(|x| drop(ui.label(format!("Afterwards: {x}"))));
            for f in &pl.files {
                let n = |c: char| f.diff.iter().filter(|l| l.0 == c).count();
                egui::CollapsingHeader::new(format!("{}{}   +{} -{}", f.path, if f.new { "  (new)" } else { "" }, n('+'), n('-'))).default_open(pl.files.len() < 8).show(ui, |ui| {
                    for (c, l, t) in f.diff.iter().take(400) {
                        let col = match c { '+' => GREEN, '-' => RED, _ => ui.visuals().weak_text_color() };
                        ui.label(RichText::new(format!("{c}{l:>6}  {}", t.replace('\t', "    "))).monospace().color(col));
                    }
                });
            }
        });
        if write_now {
            match write::apply(p, pl) {
                Ok(r) => {
                    s.list.clear();
                    s.save_list();
                    s.ok(format!("{} written. Backup: {}", many(r.files.len(), "file"), r.folder.display()));
                    s.reload = true;
                }
                Err(e) => s.bad(e),
            }
            self.sure = false;
        }
    }
}

pub fn many(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

fn field_of<'a>(e: &'a world::Entry, f: &str) -> Option<&'a String> {
    match f {
        "holder" => e.holder.as_ref(),
        "liege" => e.liege.as_ref(),
        "de_jure_liege" => e.de_jure.as_ref(),
        _ => e.government.as_ref(),
    }
}
