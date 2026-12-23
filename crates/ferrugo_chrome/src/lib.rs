//! FERRUGO desktop frame and small studio controls. Each host owns its fonts.
pub mod chromatica;
#[cfg(feature = "desktop")]
use eframe::egui::*;
#[cfg(all(windows, feature = "desktop"))]
pub mod chrome;
#[cfg(feature = "desktop")]
pub const fn color(swatch: u32) -> Color32 {
    let [r, g, b] = chromatica::rgb(swatch);
    Color32::from_rgb(r, g, b)
}

#[cfg(feature = "desktop")]
pub fn scrim(alpha: u8) -> Color32 {
    let [r, g, b] = chromatica::rgb(chromatica::STYGIAN);
    Color32::from_rgba_unmultiplied(r, g, b, alpha)
}

#[cfg(feature = "desktop")]
pub mod graphite {
    use super::{Color32, chromatica as c, color};
    pub const PANEL: Color32 = color(c::EIGENGRAU);
    pub const SURFACE: Color32 = color(c::UMBRA);
    pub const LINE: Color32 = color(c::OBOLUS);
    pub const LIGHT: Color32 = color(c::PRUINA);
    pub const DIM: Color32 = color(c::ASPHODEL);
    pub const ACTIVE: Color32 = color(c::ARGILLA);
    pub const RECESSED: Color32 = color(c::VELUM);
    pub const SELECTED: Color32 = color(c::ANIMA_FORNAX);
    pub const HOVER: Color32 = color(c::PROFUNDUS);
    pub const HEADING: Color32 = color(c::ARGILLA);
}

#[cfg(feature = "desktop")]
pub fn dark_visuals(stage: Color32) -> Visuals {
    use chromatica as c;
    use graphite::*;
    let mut visuals = Visuals::dark();
    visuals.override_text_color = Some(LIGHT);
    visuals.weak_text_color = Some(DIM);
    visuals.window_fill = PANEL;
    visuals.panel_fill = PANEL;
    visuals.window_stroke.color = LINE;
    visuals.window_shadow.color = scrim(visuals.window_shadow.color.a());
    visuals.popup_shadow.color = scrim(visuals.popup_shadow.color.a());
    visuals.faint_bg_color = SURFACE;
    visuals.extreme_bg_color = stage;
    visuals.code_bg_color = RECESSED;
    visuals.hyperlink_color = color(c::STASIS);
    visuals.warn_fg_color = color(c::OPHANIM);
    visuals.error_fg_color = color(c::CALCINATIO);
    visuals.selection.bg_fill = color(c::ACHERON);
    visuals.selection.stroke = Stroke::new(1.0_f32, LIGHT);
    visuals.text_cursor.stroke.color = ACTIVE;
    let widgets = &mut visuals.widgets;
    for (widget, fill, border, ink) in [
        (&mut widgets.noninteractive, PANEL, LINE, DIM),
        (&mut widgets.inactive, SURFACE, LINE, LIGHT),
        (&mut widgets.hovered, HOVER, ACTIVE, LIGHT),
        (&mut widgets.active, SELECTED, ACTIVE, LIGHT),
        (&mut widgets.open, SELECTED, ACTIVE, LIGHT),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke.color = border;
        widget.fg_stroke.color = ink;
    }
    visuals
}

#[cfg(feature = "desktop")]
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
#[cfg(feature = "desktop")]
impl Palette {
    pub const fn studio(pigments: [Color32; 2], diamond: bool) -> Self {
        use graphite::*;
        Self {
            pigments,
            diamond,
            light: LIGHT,
            active: ACTIVE,
            line: LINE,
            copper: color(chromatica::FORNAX),
            bar: RECESSED,
            edge: LINE,
            hover: SELECTED,
            motto: color(chromatica::ARGILLA),
        }
    }
}
#[cfg(feature = "desktop")]
pub fn section(ui: &Ui, position: Pos2, name: &str) -> f32 {
    heading(
        ui,
        position,
        &name.to_uppercase(),
        title(13.),
        graphite::HEADING,
    )
}
#[cfg(feature = "desktop")]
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
#[cfg(feature = "desktop")]
pub fn title(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("title".into()))
}

#[cfg(feature = "desktop")]
pub fn text(ui: &Ui, pos: Pos2, align: Align2, label: impl ToString, font: FontId, color: Color32) {
    ui.painter()
        .text(pos, align, label.to_string(), font, color);
}

#[cfg(feature = "desktop")]
pub fn box_at(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

#[cfg(feature = "desktop")]
pub fn border(ui: &Ui, r: Rect, color: Color32) {
    ui.painter()
        .rect_stroke(r, 4., (1., color), StrokeKind::Inside);
}

#[cfg(feature = "desktop")]
pub fn lozenge(p: &Painter, c: Pos2, r: f32, ink: Color32) {
    let a = vec2(r, 0.);
    let b = vec2(0., r);
    p.add(Shape::convex_polygon(
        vec![c - a, c - b, c + a, c + b],
        ink,
        Stroke::NONE,
    ));
}
#[cfg(feature = "desktop")]
pub fn primary(ui: &Ui, rect: Rect, hot: bool, base: Color32, highlight: Color32, radius: f32) {
    ui.painter()
        .rect_filled(rect, radius, if hot { highlight } else { base });
}
#[cfg(feature = "desktop")]
pub fn segment(ui: &Ui, rect: Rect, selected: bool, hot: bool, colors: [Color32; 2], radius: f32) {
    if selected || hot {
        ui.painter()
            .rect_filled(rect, radius, colors[usize::from(selected)]);
    }
}
#[cfg(feature = "desktop")]
pub fn heading(ui: &Ui, pos: Pos2, name: &str, font: FontId, ink: Color32) -> f32 {
    ui.painter()
        .text(pos, Align2::LEFT_CENTER, name, font, ink)
        .right()
}
#[cfg(feature = "desktop")]
pub fn notice(message: &Option<(String, std::time::Instant)>) -> Option<&str> {
    message
        .as_ref()
        .filter(|(_, at)| at.elapsed().as_secs() < 5)
        .map(|(s, _)| s.as_str())
}
