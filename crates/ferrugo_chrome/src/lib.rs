//! FERRUGO desktop frame and small studio controls. Each host owns its fonts.
use eframe::egui::*;
#[cfg(windows)]
pub mod chrome;
pub mod graphite {
    use super::Color32;
    pub const PANEL: Color32 = Color32::from_rgb(23, 22, 28);
    pub const SURFACE: Color32 = Color32::from_rgb(33, 33, 40);
    pub const LINE: Color32 = Color32::from_rgb(64, 62, 70);
    pub const LIGHT: Color32 = Color32::from_rgb(228, 223, 218);
    pub const DIM: Color32 = Color32::from_rgb(188, 178, 175);
    pub const ACTIVE: Color32 = Color32::from_rgb(226, 168, 131);
    pub const RECESSED: Color32 = Color32::from_rgb(20, 19, 24);
    pub const SELECTED: Color32 = Color32::from_rgb(78, 53, 46);
    pub const HOVER: Color32 = Color32::from_rgb(63, 48, 48);
    pub const HEADING: Color32 = Color32::from_rgb(214, 172, 139);
}
#[derive(Clone, Copy)]
pub struct Palette {
    pub pigments: [Color32; 2],
    pub diamond: bool,
    pub copper: Color32,
    pub bar: Color32,
    pub edge: Color32,
    pub hover: Color32,
    pub motto: Color32,
    pub light: Color32,
    pub active: Color32,
    pub line: Color32,
}
impl Palette {
    pub const fn studio(pigments: [Color32; 2], diamond: bool) -> Self {
        use graphite::*;
        Self {
            pigments,
            diamond,
            light: LIGHT,
            active: ACTIVE,
            line: LINE,
            copper: Color32::from_rgb(208, 146, 107),
            bar: Color32::from_rgb(13, 13, 18),
            edge: Color32::from_rgb(57, 48, 46),
            hover: Color32::from_rgb(44, 33, 30),
            motto: Color32::from_rgb(163, 136, 113),
        }
    }
}
pub fn section(ui: &Ui, position: Pos2, name: &str) -> f32 {
    heading(
        ui,
        position,
        &name.to_uppercase(),
        title(13.),
        graphite::HEADING,
    )
}
pub fn install_fonts(ctx: &Context, fonts: [&'static [u8]; 3]) {
    let [inter, jetbrains, cinzel] = fonts;
    let mut fonts = FontDefinitions::default();
    let families: [(&str, FontFamily, &[u8]); 3] = [
        ("inter", FontFamily::Proportional, inter),
        ("jetbrains", FontFamily::Monospace, jetbrains),
        ("cinzel", FontFamily::Name("title".into()), cinzel),
    ];
    for (name, family, bytes) in families {
        fonts
            .font_data
            .insert(name.into(), FontData::from_static(bytes).into());
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, name.into());
    }
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("WINDIR")
        && let Ok(bytes) = std::fs::read(std::path::PathBuf::from(root).join("Fonts/msyh.ttc"))
    {
        fonts
            .font_data
            .insert("yahei".into(), FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("yahei".into());
    }
    ctx.set_fonts(fonts);

    ctx.set_theme(Theme::Dark);
}
pub fn title(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("title".into()))
}

pub fn text(ui: &Ui, pos: Pos2, align: Align2, label: impl ToString, font: FontId, color: Color32) {
    ui.painter()
        .text(pos, align, label.to_string(), font, color);
}

pub fn box_at(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

pub fn border(ui: &Ui, r: Rect, color: Color32) {
    ui.painter()
        .rect_stroke(r, 4., (1., color), StrokeKind::Inside);
}

pub fn lozenge(p: &Painter, c: Pos2, r: f32, ink: Color32) {
    let a = vec2(r, 0.);
    let b = vec2(0., r);
    p.add(Shape::convex_polygon(
        vec![c - a, c - b, c + a, c + b],
        ink,
        Stroke::NONE,
    ));
}
pub fn primary(ui: &Ui, rect: Rect, hot: bool, base: Color32, highlight: Color32, radius: f32) {
    ui.painter()
        .rect_filled(rect, radius, if hot { highlight } else { base });
}
pub fn segment(ui: &Ui, rect: Rect, selected: bool, hot: bool, colors: [Color32; 2], radius: f32) {
    if selected || hot {
        ui.painter()
            .rect_filled(rect, radius, colors[usize::from(selected)]);
    }
}
pub fn heading(ui: &Ui, pos: Pos2, name: &str, font: FontId, ink: Color32) -> f32 {
    ui.painter()
        .text(pos, Align2::LEFT_CENTER, name, font, ink)
        .right()
}
pub fn notice(message: &Option<(String, std::time::Instant)>) -> Option<&str> {
    message
        .as_ref()
        .filter(|(_, at)| at.elapsed().as_secs() < 5)
        .map(|(s, _)| s.as_str())
}
