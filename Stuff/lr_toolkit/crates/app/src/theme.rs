//! How the window looks: the gold, plaster and purple of Lux Renata's main menu, its lettering and the game's own text font.
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Mesh, Pos2, Rect, RichText, Stroke, TextStyle, Ui, pos2, vec2};
use std::sync::Arc;

pub const GOLD: Color32 = Color32::from_rgb(222, 180, 92);
pub const RED: Color32 = Color32::from_rgb(236, 112, 92);
pub const GREEN: Color32 = Color32::from_rgb(142, 190, 116);
const INK: Color32 = Color32::from_rgb(232, 221, 198);
const BRONZE: Color32 = Color32::from_rgb(98, 74, 42);

const FELL: &[u8] = include_bytes!("../../core/assets/IMFellEnglish_SC.ttf");
const MASTHEAD: &[u8] = include_bytes!("../assets/masthead.png");
const STONE: &[u8] = include_bytes!("../assets/stone.png");
const ICON: &[u8] = include_bytes!("../assets/icon.png");

/// The font file gives its depth below the line with the wrong sign, which would make every line half as high as its letters.
/// Table "hhea": ascent and descent are the numbers at 4 and 6.
fn fell_mended() -> Vec<u8> {
    let mut b = FELL.to_vec();
    let n = u16::from_be_bytes([b[4], b[5]]) as usize;
    if let Some(at) = (0..n).map(|i| 12 + i * 16).find(|&i| &b[i..i + 4] == b"hhea") {
        let t = u32::from_be_bytes([b[at + 8], b[at + 9], b[at + 10], b[at + 11]]) as usize;
        b[t + 4..t + 6].copy_from_slice(&900i16.to_be_bytes());
        b[t + 6..t + 8].copy_from_slice(&(-270i16).to_be_bytes());
    }
    b
}

fn fell() -> FontFamily {
    FontFamily::Name("fell".into())
}

/// The letters of the logo know Latin-1 alone. A name with a macron would be a patchwork of two fonts, so it keeps the text font.
fn carved(t: &str) -> bool {
    t.chars().all(|c| (c as u32) < 0x100 || "ŒœŠšŸŽž–—‘’‚“”„•…".contains(c))
}

pub fn font(t: &str, size: f32) -> FontId {
    if carved(t) { FontId::new(size * 1.22, fell()) } else { FontId::proportional(size) }
}

/// A heading: gold, in the lettering of the logo.
pub fn title(t: impl Into<String>, size: f32) -> RichText {
    let t = t.into();
    let f = font(&t, size);
    RichText::new(t).font(f).color(GOLD)
}

fn image(b: &[u8]) -> Option<egui::ColorImage> {
    let (w, h, n, v) = lrt_core::paint::decode_png(std::io::Cursor::new(b)).ok()?;
    match n {
        4 => Some(egui::ColorImage::from_rgba_unmultiplied([w, h], &v)),
        3 => Some(egui::ColorImage::from_rgb([w, h], &v)),
        _ => None,
    }
}

pub fn icon() -> Option<egui::IconData> {
    let (w, h, n, rgba) = lrt_core::paint::decode_png(std::io::Cursor::new(ICON)).ok()?;
    (n == 4).then_some(egui::IconData { rgba, width: w as u32, height: h as u32 })
}

pub struct Art {
    masthead: Option<egui::TextureHandle>,
    stone: Option<egui::TextureHandle>,
}

impl Art {
    pub fn load(ctx: &egui::Context) -> Art {
        let tile = egui::TextureOptions { wrap_mode: egui::TextureWrapMode::Repeat, ..egui::TextureOptions::LINEAR };
        Art {
            masthead: image(MASTHEAD).map(|i| ctx.load_texture("masthead", i, egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)))),
            stone: image(STONE).map(|i| ctx.load_texture("stone", i, tile)),
        }
    }
    /// The stone wall of the start screen, in the dark.
    pub fn wall(&self, ui: &Ui, r: Rect) {
        if let Some(t) = &self.stone {
            ui.painter().image(t.id(), r, Rect::from_min_size(Pos2::ZERO, r.size() / 512.), Color32::WHITE);
        }
        let x = r.right() - 0.5;
        ui.painter().vline(x, r.y_range(), Stroke::new(1., BRONZE));
    }
    pub fn masthead(&self, ui: &mut Ui) {
        let Some(t) = &self.masthead else { return };
        let w = ui.max_rect().width();
        let (r, _) = ui.allocate_exact_size(vec2(w, w * t.aspect_ratio().recip()), egui::Sense::hover());
        ui.painter().image(t.id(), r, Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)), Color32::WHITE);
    }
}

/// The sun between LVX and RENATA: eight rays, every second one short.
fn sun(p: &egui::Painter, c: Pos2, r: f32, col: Color32) {
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::TAU / 8.;
        let (d, n) = (egui::Vec2::angled(a), egui::Vec2::angled(a + std::f32::consts::FRAC_PI_2));
        let l = if i % 2 == 0 { r } else { r * 0.68 };
        p.add(egui::Shape::convex_polygon(vec![c + d * l, c + n * r * 0.13, c - n * r * 0.13], col, Stroke::NONE));
    }
    p.circle_filled(c, r * 0.3, col);
}

/// A line that fades out to both sides of a small sun.
pub fn rule(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 13.), egui::Sense::hover());
    let (c, far) = (r.left_center() + vec2(8., 0.), (r.width() - 24.).min(900.));
    let mut m = Mesh::default();
    for (x, k) in [(18., 1.), (18. + far, 0.)] {
        let col = GOLD.gamma_multiply(k * 0.75);
        m.colored_vertex(c + vec2(x, -0.6), col);
        m.colored_vertex(c + vec2(x, 0.6), col);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    ui.painter().add(m);
    sun(ui.painter(), c, 7., GOLD);
}

/// `game` is the folder of the installed game: its text font is read from there, never copied, because it is not ours to give on.
pub fn look(ctx: &egui::Context, game: Option<&std::path::Path>) {
    let mut f = FontDefinitions::default();
    let mut add = |n: &str, p: std::path::PathBuf| match std::fs::read(p) {
        Ok(b) => {
            f.font_data.insert(n.into(), Arc::new(FontData::from_owned(b)));
            true
        }
        Err(_) => false,
    };
    let gitan = game.is_some_and(|g| add("gitan", g.join("fonts/Gitan/GitanLatin-Regular.otf")));
    // the system's own fonts know the Greek, Arabic and Chinese transcriptions in title names
    let segoe = add("segoe", "C:/Windows/Fonts/segoeui.ttf".into());
    let yahei = add("yahei", "C:/Windows/Fonts/msyh.ttc".into());
    f.font_data.insert("fell".into(), Arc::new(FontData::from_owned(fell_mended())));
    let v = f.families.entry(FontFamily::Proportional).or_default();
    let first = [(gitan, "gitan"), (segoe, "segoe")].into_iter().filter(|x| x.0).map(|x| x.1.to_string());
    v.splice(0..0, first);
    v.extend(yahei.then(|| "yahei".to_string()));
    let all = std::iter::once("fell".to_string()).chain(v.iter().cloned()).collect();
    f.families.insert(fell(), all);
    ctx.set_fonts(f);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = vec2(8., 5.);
        s.spacing.button_padding = vec2(9., 3.);
        for (k, n) in [(TextStyle::Body, 14.), (TextStyle::Button, 14.), (TextStyle::Small, 11.)] {
            s.text_styles.insert(k, FontId::proportional(n));
        }
        s.text_styles.insert(TextStyle::Heading, FontId::new(22., fell()));
        let c = Color32::from_rgb;
        let v = &mut s.visuals;
        v.panel_fill = c(25, 20, 19);
        v.window_fill = c(33, 26, 24);
        v.window_stroke = Stroke::new(1., BRONZE);
        v.extreme_bg_color = c(15, 12, 11);
        v.code_bg_color = c(38, 30, 27);
        v.faint_bg_color = c(33, 27, 25);
        // the emperor's purple for what is chosen
        v.selection.bg_fill = c(88, 42, 82);
        v.selection.stroke = Stroke::new(1., c(252, 226, 164));
        v.hyperlink_color = c(226, 190, 112);
        v.override_text_color = Some(INK);
        v.weak_text_color = Some(c(166, 150, 126));
        v.warn_fg_color = c(240, 170, 80);
        v.error_fg_color = RED;
        v.menu_corner_radius = CornerRadius::same(2);
        v.window_corner_radius = CornerRadius::same(3);
        let w = &mut v.widgets;
        for (x, fill, line, text) in [
            (&mut w.noninteractive, c(25, 20, 19), c(66, 51, 36), INK),
            (&mut w.inactive, c(52, 41, 34), c(92, 71, 44), INK),
            (&mut w.hovered, c(74, 57, 41), c(190, 150, 76), c(255, 236, 190)),
            (&mut w.active, c(104, 76, 42), GOLD, c(255, 244, 214)),
            (&mut w.open, c(62, 48, 38), c(150, 116, 62), INK),
        ] {
            x.bg_fill = fill;
            x.weak_bg_fill = fill;
            x.bg_stroke = Stroke::new(1., line);
            x.fg_stroke = Stroke::new(1., text);
            x.corner_radius = CornerRadius::same(2);
            x.expansion = 0.;
        }
    });
}
