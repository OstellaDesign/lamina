//! FERRUGO window frame. The caption and native hit test share one layout.
//! Other platforms retain their own system decorations.
use super::*;

const HEIGHT: f32 = 34.;
const BUTTON: f32 = 46.;
const BUTTONS: f32 = 3. * BUTTON;
mod windows;

// ARMISTICE's barred iron sign for FERRUGO. Draw the strike explicitly
// so its position does not depend on a font's combining marks.
fn ferrugo(p: &Painter, c: Pos2, metal: Color32) {
    let ring = c + vec2(-2., 2.);
    let tip = c + vec2(6., -6.);
    let stroke = Stroke::new(1.25_f32, metal);
    p.circle_stroke(ring, 4.7, stroke);
    p.line_segment([ring + vec2(3.3, -3.3), tip], stroke);
    p.add(Shape::line(
        vec![tip - vec2(5., 0.), tip, tip + vec2(0., 5.)],
        stroke,
    ));
    p.line_segment([ring - vec2(7., 0.), ring + vec2(7., 0.)], stroke);
}

fn motto(ui: &Ui, center: Pos2, compare: bool, palette: Palette) {
    // Dissolve the inscription into the studio's two inks as the
    // comparison opens. Close it to return to a single metal.
    let amount = ui.ctx().animate_bool(ui.id().with("solve"), compare);
    let copper = palette.motto;
    let gap = 12. + amount * 8.;
    let ink =
        |color: Color32| copper.lerp_to_gamma(color.lerp_to_gamma(palette.light, 0.35), amount);
    // The short inlaid rules part with the two halves of the motto.
    for (sign, pigment) in [(-1., palette.pigments[0]), (1., palette.pigments[1])] {
        let start = center + vec2(sign * (gap + 58.) + 8., 0.);
        let color = ink(pigment);
        if palette.diamond {
            lozenge(ui.painter(), start, 2.25, color.gamma_multiply(0.82));
        } else {
            ui.painter().circle_filled(start, 1.55, color);
        }
        for i in 0..8 {
            let t = i as f32;
            let a = start + vec2(sign * (5. + 5. * t), 0.);
            ui.painter().line_segment(
                [a, a + vec2(sign * 5., 0.)],
                (1., color.gamma_multiply(0.47 - 0.05 * t)),
            );
        }
    }
    text(
        ui,
        center - vec2(gap, 0.),
        Align2::RIGHT_CENTER,
        "Solve",
        title(11.5),
        ink(palette.pigments[0]),
    );
    text(ui, center, Align2::CENTER_CENTER, "et", title(9.), copper);
    text(
        ui,
        center + vec2(gap, 0.),
        Align2::LEFT_CENTER,
        "Coagula",
        title(11.5),
        ink(palette.pigments[1]),
    );
}

#[derive(Default)]
pub struct Chrome {
    scale: Option<f32>,
}

impl Chrome {
    pub fn attach(&mut self, ctx: &Context, frame: &eframe::Frame, line: Color32) {
        let scale = ctx.pixels_per_point();
        if self.scale.is_some_and(|s| s == scale || s == 0.) {
            return;
        }
        self.scale = Some(
            if windows::attach(frame, scale, line, self.scale.is_none()) {
                scale
            } else {
                // A missing window handle must never leave the user trapped.
                ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
                0.
            },
        );
    }

    pub fn show(&self, ctx: &Context, exporting: bool, compare: bool, palette: Palette) -> bool {
        if self.scale == Some(0.) {
            return false;
        }
        let mut blocked = false;
        TopBottomPanel::top("ferrugo.caption")
            .exact_height(HEIGHT)
            .frame(Frame::NONE.fill(palette.bar))
            .show(ctx, |ui| {
                let r = ui.max_rect();
                let p = ui.painter();
                let left = r.left_center();
                // Optically center the barred ring on the Cinzel capitals.
                ferrugo(p, left + vec2(22., -1.5), palette.copper);
                // Measure the rendered letters at the current display scale.
                let label = |x: f32, name: &str, color: Color32| {
                    use emath::GuiRounding as _;
                    let galley = p.layout_no_wrap(name.to_owned(), title(12.), color);
                    let rect = Align2::LEFT_CENTER.anchor_size(left + vec2(x, 0.), galley.size());
                    let origin = rect.min.round_to_pixels(p.pixels_per_point());
                    let ink = galley.mesh_bounds.translate(origin.to_vec2());
                    p.galley(origin, galley, color);
                    ink
                };
                let armistice = label(40., "ARMISTICE", Color32::from_rgb(193, 183, 177));
                let pillar = label(141., "FERRUGO", palette.copper);
                let x = (armistice.right() + pillar.left()) * 0.5;
                // A path keeps the midpoint even when it falls between pixels.
                p.add(Shape::line(
                    vec![pos2(x, left.y - 5.), pos2(x, left.y + 5.)],
                    (1., palette.line),
                ));
                if r.width() > 680. {
                    motto(ui, r.center() - vec2(8., 0.), compare, palette);
                }
                p.line_segment([r.left_bottom(), r.right_bottom()], (1., palette.edge));

                let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
                for (i, name) in [
                    "Minimize",
                    if maximized { "Restore" } else { "Maximize" },
                    "Close",
                ]
                .iter()
                .enumerate()
                {
                    let cell = box_at(
                        r.right() - BUTTONS + BUTTON * i as f32,
                        r.top(),
                        BUTTON,
                        HEIGHT - 1.,
                    );
                    let element = ["Water", if maximized { "Air" } else { "Earth" }, "Fire"][i];
                    let response = ui
                        .interact(cell, Id::new(("system", i)), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(format!("{name}  ·  {element}"));
                    if response.has_focus() {
                        border(ui, cell.expand(2.), palette.active);
                    }
                    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, *name));
                    let hot = response.hovered() || response.is_pointer_button_down_on();
                    if hot {
                        p.rect_filled(
                            cell,
                            0.,
                            if i == 2 {
                                Color32::from_rgb(155, 43, 64)
                            } else {
                                palette.hover
                            },
                        );
                    }
                    let ink = if hot { Color32::WHITE } else { palette.copper };
                    // Water, earth, fire. Air replaces earth when maximized.
                    let center = cell.center();
                    let up = i == 2 || (i == 1 && maximized);
                    let y = if up { 5. } else { -5. };
                    p.add(Shape::closed_line(
                        vec![
                            center + vec2(-6., y),
                            center - vec2(0., y),
                            center + vec2(6., y),
                        ],
                        Stroke::new(1.35_f32, ink),
                    ));
                    if i == 1 {
                        p.line_segment([center - vec2(6., 0.), center + vec2(6., 0.)], (1.3, ink));
                    }
                    if response.clicked() {
                        ui.ctx().send_viewport_cmd(match i {
                            0 => ViewportCommand::Minimized(true),
                            1 => ViewportCommand::Maximized(!maximized),
                            _ if exporting => {
                                blocked = true;
                                continue;
                            }
                            _ => ViewportCommand::Close,
                        });
                    }
                }
            });
        blocked
    }
}
