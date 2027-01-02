#![windows_subsystem = "windows"]
//! The Lux Renata toolkit's window. Reading and rules live in lrt-core; here is only what is seen and clicked.
mod gpu;
mod lorebook;
mod map;
mod marks;
mod painter;
mod pages;
mod tabs;
mod textbook;
mod theme;
mod wizard;

use eframe::{egui, egui_wgpu};
pub use theme::{GOLD, GREEN, RED};
use lrt_core::{drafts, errors, history::{Shift, State}, *};
use std::{path::PathBuf, sync::{Arc, mpsc}, time::Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Next,
    Map,
    Painter,
    Titles,
    Bookmarks,
    Marks,
    Tabs,
    Characters,
    Lore,
    Texts,
    Sets,
    Wizard,
    Checks,
    Errors,
    BaseGame,
    Monad,
    Calendar,
    Tools,
    Notes,
    Changes,
}
use Page::*;
const PAGES: &[(Page, &str)] = &[
    (Next, "What next"),
    (Map, "Map and borders"),
    (Painter, "Paint provinces"),
    (Titles, "Title history"),
    (Bookmarks, "Bookmarks"),
    (Marks, "Bookmark maps"),
    (Tabs, "Tabs and buttons"),
    (Characters, "Characters"),
    (Lore, "Timeline and lore"),
    (Texts, "Lore texts"),
    (Sets, "Title sets"),
    (Wizard, "Make a title set"),
    (Checks, "History faults"),
    (Errors, "CK3 errors"),
    (BaseGame, "Still base game"),
    (Monad, "Monad and porting"),
    (Calendar, "Calendar"),
    (Tools, "Your own tools"),
    (Notes, "Notes"),
    (Changes, "Changes to write"),
];

/// Everything worked out once after loading.
pub struct Data {
    pub w: World,
    pub map: Result<map::RasterBox, String>,
    pub issues: Vec<checks::Issue>,
    pub sets: sets::Report,
    pub layout: sets::Layout,
    pub vanilla: vanilla::Report,
    pub van_people: Set<u32>,
    pub lore: Vec<lore::Entry>,
    pub ideas: Vec<lore::Idea>,
    pub log: Result<(usize, Vec<errors::Group>), String>,
    pub tiger: Vec<PathBuf>,
    pub next: Vec<suggest::Suggestion>,
    pub used: [Vec<String>; 4],
    pub groups: Vec<String>,
    pub seconds: f64,
}

fn load(name: Option<String>) -> Result<Data, String> {
    let t = Instant::now();
    let p = Project::open(name.as_deref())?;
    let w = World::load(p.clone());
    let map = lrt_core::map::Raster::load(&w);
    let r = map.as_ref().ok();
    let mut issues = checks::run(&w);
    issues.extend(sets::issues(&w, r));
    let sets = sets::report(&w, r);
    let vanilla = vanilla::report(&w);
    let lore = lore::load(&w).unwrap_or_default();
    let ideas = lore::bookmark_ideas(&w, &lore, 12);
    let log = errors::read_log(&p.logs_path.join("error.log"));
    let next = suggest::run(&w, &suggest::Facts { issues: &issues, sets: &sets, vanilla: &vanilla, lore: &lore, ideas: &ideas, log: log.as_ref().map_or(&[], |l| &l.1) });
    let mut groups: Vec<String> = w.bookmarks.iter().map(|b| b.group.clone()).collect();
    groups.sort();
    groups.dedup();
    Ok(Data {
        layout: sets::layouts(&w).0,
        van_people: vanilla::vanilla_people(&w),
        used: drafts::in_use(&w),
        tiger: errors::tiger_runs(&p),
        map: map.map(Arc::new),
        issues,
        sets,
        vanilla,
        lore,
        ideas,
        log,
        next,
        groups,
        w,
        seconds: t.elapsed().as_secs_f64(),
    })
}

pub struct Shared {
    pub d: Arc<Data>,
    pub state: State,
    pub date: Date,
    pub shift: Shift,
    /// A short line at the foot: what just happened, and whether it went wrong.
    pub said: (bool, String),
    pub goto: Option<Page>,
    /// Title the map should show.
    pub show: Option<String>,
    pub dirty: bool,
    /// Changes waiting to be written, kept in drafts/changes.json. `turn` counts up with every change to the list.
    pub list: Vec<write::Change>,
    pub turn: u64,
    pub reload: bool,
}

impl Shared {
    pub fn ok(&mut self, s: impl Into<String>) {
        self.said = (true, s.into());
    }
    pub fn bad(&mut self, s: impl Into<String>) {
        self.said = (false, s.into());
    }
    pub fn save_list(&mut self) {
        self.turn += 1;
        if let Err(e) = write::save_list(self.d.w.project(), &self.list) {
            self.bad(e);
        }
    }
    pub fn queue(&mut self, c: impl IntoIterator<Item = write::Change>) {
        let mut n = 0;
        for c in c {
            write::add(&mut self.list, c);
            n += 1;
        }
        self.ok(format!("{n} put on the list; {} wait under 'Changes to write'", self.list.len()));
        self.save_list();
    }
    pub fn tell(&mut self, r: Result<PathBuf, String>) {
        match r {
            Ok(p) => self.ok(format!("Written to {}", p.display())),
            Err(e) => self.bad(e),
        }
    }
    pub fn set_date(&mut self, d: Date) {
        self.date = d;
        self.refresh();
    }
    pub fn refresh(&mut self) {
        self.state = State::with(&self.d.w, self.date, Some(&self.shift));
        self.dirty = true;
    }
    /// Opens a title on the map.
    pub fn open_title(&mut self, key: &str) {
        self.show = Some(key.into());
        self.goto = Some(Map);
    }
}

struct App {
    project: Option<String>,
    rx: Option<mpsc::Receiver<Result<Data, String>>>,
    fail: Option<String>,
    s: Option<Shared>,
    page: Page,
    map: map::MapView,
    art: theme::Art,
    p: pages::Pages,
    shots: Option<Shots>,
    acts: Option<Acts>,
    /// What a write or an undo said, kept over the reading that follows it.
    keep: Option<String>,
    /// --steady: draws every frame although another window is in front, to measure what that costs.
    steady: bool,
}

/// --act "click 500 400; right 500 400; type Gaul; key Enter; shot a.png": real input events, to test what clicking does.
struct Acts {
    todo: std::collections::VecDeque<Vec<String>>,
    frame: u32,
    file: PathBuf,
}

/// --shots <folder>: a picture of every page, to check a build without clicking.
struct Shots {
    dir: PathBuf,
    at: usize,
    wait: u32,
}

impl App {
    fn start(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let (c, n) = (ctx.clone(), self.project.clone());
        self.fail = None;
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(|| load(n)).unwrap_or_else(|_| Err("Loading stopped because of a fault in the toolkit.".into()));
            let _ = tx.send(r);
            c.request_repaint();
        });
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        let Some(a) = self.acts.as_mut().filter(|_| self.s.is_some()) else { return };
        raw.focused = true; // the window of a test run stands off the screen
        ctx.request_repaint();
        // the real mouse would mix with the one of the test
        raw.events.retain(|e| !matches!(e, egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. } | egui::Event::PointerGone | egui::Event::MouseWheel { .. }));
        a.frame += 1;
        let Some(x) = a.todo.front().cloned() else { return };
        let word = |i: usize| x.get(i).map_or("", |s| s.as_str());
        let pos = egui::pos2(word(1).parse().unwrap_or(0.), word(2).parse().unwrap_or(0.));
        let mods = egui::Modifiers::NONE;
        if word(0) == "wait" {
            // for pages that work beside the window: seconds
            std::thread::sleep(std::time::Duration::from_millis(20));
            if a.frame as f32 * 0.02 >= pos.x {
                a.frame = 0;
                a.todo.pop_front();
            }
            return;
        }
        if word(0) == "paint" {
            raw.modifiers.shift = a.frame % 10 < 8;
        }
        let end = egui::pos2(word(3).parse().unwrap_or(0.), word(4).parse().unwrap_or(0.));
        // one step takes ten frames: the pointer arrives, presses, lets go, and the window settles
        match (word(0), a.frame % 10) {
            ("drag" | "pan" | "paint", 1) => raw.events.push(egui::Event::PointerMoved(pos)),
            (w @ ("drag" | "pan" | "paint"), n @ (2 | 7)) => raw.events.push(egui::Event::PointerButton { pos: if n == 2 { pos } else { end }, button: if w == "pan" { egui::PointerButton::Secondary } else { egui::PointerButton::Primary }, pressed: n == 2, modifiers: mods }),
            ("drag" | "pan" | "paint", n @ 3..=6) => raw.events.push(egui::Event::PointerMoved(pos + (end - pos) * ((n - 2) as f32 / 4.))),
            // round a middle, four corners: for tools that follow the hand
            ("round", n @ 1..=7) => {
                let at = pos + end.x * egui::Vec2::angled(n.clamp(2, 7) as f32 * 1.25);
                raw.events.push(egui::Event::PointerMoved(at));
                if n == 2 || n == 7 {
                    raw.events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: n == 2, modifiers: mods });
                }
            }
            ("wheel", 1) => raw.events.push(egui::Event::PointerMoved(pos)),
            ("wheel", 3) => raw.events.push(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0., end.x), phase: egui::TouchPhase::Move, modifiers: mods }),
            ("click" | "right" | "move", 1) => raw.events.push(egui::Event::PointerMoved(pos)),
            (w @ ("click" | "right"), n @ (3 | 4)) => raw.events.push(egui::Event::PointerButton { pos, button: if w == "right" { egui::PointerButton::Secondary } else { egui::PointerButton::Primary }, pressed: n == 3, modifiers: mods }),
            ("type", 3) => raw.events.push(egui::Event::Text(x[1..].join(" "))),
            ("key", n @ (3 | 4)) => raw.events.extend(egui::Key::from_name(word(1)).map(|key| egui::Event::Key { key, physical_key: None, pressed: n == 3, repeat: false, modifiers: mods })),
            ("shot", 1) => {
                a.file = word(1).into();
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            ("shot", 2) if !raw.events.iter().any(|e| matches!(e, egui::Event::Screenshot { .. })) => a.frame -= 1,
            _ => {}
        }
        for e in &raw.events {
            if let egui::Event::Screenshot { image, .. } = e {
                save_png(&a.file, image);
            }
        }
        if a.frame % 10 == 0 {
            a.todo.pop_front();
            if a.todo.is_empty() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(r) = self.rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.rx = None;
            match r {
                Ok(d) => {
                    if let (Ok(m), Some(rs)) = (&d.map, frame.wgpu_render_state()) {
                        if let Err(e) = gpu::upload(rs, gpu::COUNTIES, (m.w, m.h), &m.px, m.counties.len() + 2) {
                            self.fail = Some(e);
                        }
                        self.map.srgb = rs.target_format.is_srgb();
                        self.p.wizard.map.srgb = self.map.srgb;
                        self.p.painter.srgb = self.map.srgb;
                    }
                    let d = Arc::new(d);
                    let (date, shift) = self.s.as_ref().map_or((d.w.project().main_start(), Shift { name: "my_borders".into(), ..Default::default() }), |s| (s.date, s.shift.clone()));
                    let state = State::with(&d.w, date, Some(&shift));
                    let said = (true, format!("Read {} titles and {} characters in {:.1} s", d.w.title_ix.len(), d.w.people.len(), d.seconds));
                    self.p.load(&d);
                    self.p.wizard.load();
                    self.p.painter.load();
                    let said = self.keep.take().map_or(said, |k| (true, k));
                    let list = write::load_list(d.w.project());
                    let said = self.p.tabs.load(&d).err().map_or(said, |e| (false, e));
                    let said = self.p.marks.load(&d).err().map_or(said, |e| (false, e));
                    let said = list.as_ref().err().map_or(said, |e| (false, e.clone()));
                    let turn = self.s.as_ref().map_or(1, |s| s.turn + 1);
                    self.s = Some(Shared { d, state, date, shift, said, goto: None, show: None, dirty: true, list: list.unwrap_or_default(), turn, reload: false });
                }
                Err(e) => self.fail = Some(e),
            }
        }
        // drawing only when something changes lets G-Sync swing the refresh rate, and an OLED screen then flickers in
        // brightness: in front of the user the window draws every frame, behind other windows it rests
        if self.steady || ctx.input(|i| i.viewport().focused == Some(true) && i.viewport().minimized != Some(true)) {
            ctx.request_repaint();
        }
        let busy = self.rx.is_some();
        if !busy && ctx.input(|i| i.key_pressed(egui::Key::F5)) {
            self.start(&ctx);
        }
        egui::Panel::left("nav").exact_size(206.).resizable(false).show_separator_line(false).frame(egui::Frame::NONE).show(ui, |ui| {
            self.art.wall(ui, ui.max_rect());
            self.art.masthead(ui);
            ui.spacing_mut().item_spacing.y = 1.;
            // a low window gets a tighter list
            let row = ((ui.available_height() - 48.) / PAGES.len() as f32 - 1.).clamp(19., 25.);
            let pad = std::mem::replace(&mut ui.spacing_mut().button_padding.y, 0.);
            for (p, n) in PAGES {
                let n = match (p, &self.s) {
                    (Checks, Some(s)) => format!("{n}  ({})", s.d.issues.iter().filter(|i| i.level == "error").count()),
                    (Changes, Some(s)) if !s.list.is_empty() => format!("{n}  ({})", s.list.len()),
                    _ => n.to_string(),
                };
                let n = egui::RichText::new(&n).font(theme::font(&n, 14f32.min(row * 0.58))).color(if self.page == *p { egui::Color32::from_rgb(255, 230, 170) } else { egui::Color32::from_rgb(214, 196, 160) });
                if ui.add_sized([ui.available_width(), row], egui::Button::selectable(self.page == *p, n).right_text("")).clicked() {
                    self.page = *p;
                }
            }
            ui.spacing_mut().button_padding.y = pad;
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    ui.add_space(10.);
                    if ui.add_enabled(!busy, egui::Button::new("Read the mod again (F5)")).clicked() {
                        self.start(&ctx);
                    }
                });
                if busy {
                    ui.horizontal(|ui| {
                        ui.add_space(10.);
                        ui.spinner();
                        ui.label("Reading the mod");
                    });
                }
            });
        });
        egui::Panel::bottom("foot").show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(e) = &self.fail {
                    ui.colored_label(RED, e);
                } else if let Some(s) = &self.s {
                    ui.colored_label(if s.said.0 { ui.visuals().weak_text_color() } else { RED }, &s.said.1);
                }
            });
        });
        let Some(s) = &mut self.s else {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.centered_and_justified(|ui| match &self.fail {
                    Some(e) => ui.colored_label(RED, format!("{e}\n\nCheck the folders in lr_toolkit/projects, then press F5.")),
                    None => ui.label("Reading the mod"),
                });
            });
            return;
        };
        if let Some(rs) = frame.wgpu_render_state() {
            self.p.painter.upload(rs);
        }
        match self.page {
            Map => self.map.ui(ui, s, &mut self.p),
            p => {
                egui::CentralPanel::default().show(ui, |ui| self.p.ui(ui, p, s));
            }
        }
        if let Some(p) = s.goto.take() {
            self.page = p;
        }
        if std::mem::take(&mut s.reload) && !busy {
            self.keep = Some(s.said.1.clone()).filter(|_| s.said.0);
            self.start(&ctx);
        }
        self.shoot(&ctx);
    }
}

impl App {
    fn shoot(&mut self, ctx: &egui::Context) {
        let Some(x) = &mut self.shots else { return };
        ctx.request_repaint();
        let got = ctx.input(|i| i.raw.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(im) = got {
            let f = x.dir.join(format!("{:02}_{:?}.png", x.at, PAGES[x.at].0));
            save_png(&f, &im);
            x.at += 1;
            x.wait = 0;
            if x.at == PAGES.len() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                self.shots = None;
                return;
            }
        }
        self.page = PAGES[x.at].0;
        x.wait += 1;
        if x.wait == 12 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
    }
}

fn save_png(f: &std::path::Path, im: &egui::ColorImage) -> Option<()> {
    std::fs::create_dir_all(f.parent()?).ok()?;
    let mut e = png::Encoder::new(std::fs::File::create(f).ok()?, im.size[0] as u32, im.size[1] as u32);
    e.set_color(png::ColorType::Rgba);
    e.write_header().ok()?.write_image_data(im.as_raw()).ok()
}

fn main() -> eframe::Result {
    let a: Vec<String> = std::env::args().collect();
    let opt = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1).cloned());
    let shots = opt("--shots").map(|d| Shots { dir: d.into(), at: 0, wait: 0 });
    let mut o = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([1600., 950.]).with_min_inner_size([1000., 640.]), ..Default::default() };
    o.viewport.icon = theme::icon().map(Arc::new);
    // a test must not get in the way of whoever works at the PC: its window opens beyond every monitor, takes no focus and
    // shows nothing in the taskbar. --at x,y puts it somewhere it can be watched.
    if shots.is_some() || a.iter().any(|x| x == "--act" || x == "--steady") {
        let at: Vec<f32> = opt("--at").iter().flat_map(|s| s.split(',')).filter_map(|x| x.trim().parse().ok()).collect();
        let at = if let [x, y] = at[..] { [x, y] } else { [-20000., -20000.] };
        // --size w,h: how it looks in a small window
        let size: Vec<f32> = opt("--size").iter().flat_map(|s| s.split(',')).filter_map(|x| x.trim().parse().ok()).collect();
        if let [w, h] = size[..] {
            o.viewport = o.viewport.with_inner_size([w, h]);
        }
        o.viewport = o.viewport.with_position(at).with_active(false).with_taskbar(false);
    }
    if let egui_wgpu::WgpuSetup::CreateNew(c) = &mut o.wgpu_options.wgpu_setup {
        c.power_preference = egui_wgpu::wgpu::PowerPreference::HighPerformance;
        let base = c.device_descriptor.clone();
        // the province picture is wider than the 8192 points a card promises by default
        c.device_descriptor = Arc::new(move |ad| {
            let mut d = base(ad);
            d.required_limits.max_texture_dimension_2d = ad.limits().max_texture_dimension_2d;
            d
        });
    }
    let project = opt("--project");
    let acts = opt("--act").map(|s| Acts { todo: s.split(';').map(|x| x.split_whitespace().map(String::from).collect()).collect(), frame: 0, file: PathBuf::new() });
    eframe::run_native(
        "Lux Renata Toolkit",
        o,
        Box::new(move |cc| {
            theme::look(&cc.egui_ctx, Project::open(project.as_deref()).ok().map(|p| p.game_path).as_deref());
            let mut app = App { project, rx: None, fail: None, s: None, page: if shots.is_some() { Next } else { Map }, map: Default::default(), art: theme::Art::load(&cc.egui_ctx), p: Default::default(), shots, acts, keep: None, steady: a.iter().any(|x| x == "--steady") };
            app.start(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}
