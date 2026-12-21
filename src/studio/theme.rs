use eframe::egui::*;
pub const STAGE: Color32 = RECESSED;
pub use ferrugo_chrome::{border, box_at, graphite::*, text, title};
#[cfg(windows)]
pub const FRAME: ferrugo_chrome::Palette = ferrugo_chrome::Palette::studio([BLUE, GOLD], false);
pub const PAPER: Color32 = Color32::from_rgb(246, 244, 237);
pub const INK: Color32 = Color32::from_rgb(33, 36, 44);
pub const BLUE: Color32 = Color32::from_rgb(90, 126, 230);
pub const GOLD: Color32 = Color32::from_rgb(230, 194, 90);
pub const ACC: [Color32; 2] = [Color32::from_rgb(151, 181, 255), GOLD];
pub const PIGMENT: [Color32; 2] = [
    Color32::from_rgb(48, 76, 151),
    Color32::from_rgb(141, 91, 14),
];
pub const LETTER: [&str; 2] = ["A", "B"];
pub const UV: Rect = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
pub fn fonts(ctx: &Context) {
    ferrugo_chrome::install_fonts(
        ctx,
        [
            include_bytes!("../../assets/fonts/inter.ttf"),
            include_bytes!("../../assets/fonts/jetbrainsmono.ttf"),
            include_bytes!("../../assets/fonts/cinzel.ttf"),
        ],
    );
    ctx.style_mut(|style| {
        style.visuals = Visuals::dark();
        style.visuals.window_fill = PANEL;
        style.visuals.panel_fill = PANEL;
        style.visuals.extreme_bg_color = STAGE;
        style.visuals.window_stroke = Stroke::new(1.0_f32, LINE);
        style.visuals.widgets.inactive.weak_bg_fill = SURFACE;
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACTIVE);
        style.visuals.override_text_color = Some(LIGHT);
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(14.));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
        style.spacing.interact_size.y = 30.;
        style.visuals.widgets.hovered.weak_bg_fill = HOVER;
        style.visuals.widgets.active.weak_bg_fill = SELECTED;
        style.visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACTIVE);
        style.visuals.selection.bg_fill = SELECTED;
        style.visuals.selection.stroke = Stroke::new(1.0_f32, LIGHT);
        style.spacing.button_padding = vec2(10., 5.);
        style.visuals.slider_trailing_fill = true;
        style.spacing.item_spacing = vec2(8., 8.);
    });
}

pub fn click(ui: &Ui, r: Rect, id: impl std::hash::Hash) -> Response {
    let target = ui.make_persistent_id(&id);
    #[cfg(test)]
    ui.ctx()
        .data_mut(|d| d.insert_temp(Id::new(("control", id)), target));
    let response = ui
        .interact(r, target, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if response.has_focus() {
        border(ui, r.expand(2.), ACTIVE);
    }
    response
}

pub fn mono(n: f32) -> FontId {
    FontId::monospace(n)
}
pub fn body(n: f32) -> FontId {
    FontId::proportional(n)
}
pub fn fit(ui: &Ui, rect: Rect, name: &str, font: FontId, color: Color32) {
    let mut job = epaint::text::LayoutJob::simple_singleline(name.to_owned(), font, color);
    job.wrap = epaint::text::TextWrapping::truncate_at_width(rect.width().max(1.));
    let g = ui.painter().layout_job(job);
    ui.painter()
        .galley(rect.left_center() - vec2(0., g.size().y / 2.), g, color);
}
pub fn pill(ui: &Ui, r: Rect, key: impl std::hash::Hash, name: &str, active: bool) -> Response {
    let resp = click(ui, r, key);
    ferrugo_chrome::segment(ui, r, active, resp.hovered(), [SURFACE, SELECTED], 5.);
    text(
        ui,
        r.center(),
        Align2::CENTER_CENTER,
        name,
        body(13.),
        if active || resp.hovered() { LIGHT } else { DIM },
    );
    resp
}
pub fn field(ui: &mut Ui, s: &mut String, hint: &str) -> Response {
    let w = ui.available_width();
    ui.add_sized(
        [w, 34.],
        TextEdit::singleline(s)
            .margin(Margin::symmetric(10, 2))
            .vertical_align(Align::Center)
            .hint_text(RichText::new(hint).color(DIM)),
    )
}
pub fn area(ui: &mut Ui, r: Rect, id: &str, content: impl FnOnce(&mut Ui)) {
    ui.scope_builder(
        UiBuilder::new()
            .id_salt(id)
            .max_rect(r)
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.set_clip_rect(r.intersect(ui.clip_rect()));
            ui.set_width(r.width());
            content(ui);
        },
    );
}
