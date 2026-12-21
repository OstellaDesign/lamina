use super::*;
fn heading(ui: &mut Ui, label: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::hover());
    ferrugo_chrome::section(ui, r.left_center(), label);
}
fn columns(ui: &mut Ui) -> Rect {
    ui.allocate_exact_size(vec2(ui.available_width(), 19.), Sense::hover())
        .0
}
fn at(r: Rect, i: usize) -> Pos2 {
    pos2(
        r.right() - if i == 0 { r.width() * 0.274 } else { 0. },
        r.center().y,
    )
}
fn metric(ui: &mut Ui, label: &str, values: [String; 2]) {
    let r = columns(ui);
    text(
        ui,
        r.left_center(),
        Align2::LEFT_CENTER,
        label,
        body(12.7),
        DIM,
    );
    for i in 0..2 {
        let p = at(r, i);
        let size = if values[i].len() > 8 { 10.5 } else { 12. };
        text(ui, p, Align2::RIGHT_CENTER, &values[i], mono(size), ACC[i]);
    }
}
fn group(ui: &mut Ui, title: &str) {
    let r = columns(ui);
    ferrugo_chrome::section(ui, r.left_center(), title);
    for i in 0..2 {
        text(
            ui,
            at(r, i),
            Align2::RIGHT_CENTER,
            LETTER[i],
            mono(14.),
            ACC[i],
        );
    }
}
fn rule(ui: &mut Ui) {
    ui.add_space(4.);
    ui.separator();
    ui.add_space(4.);
}
fn switch(
    ui: &mut Ui,
    label: &str,
    tag: &str,
    vals: [bool; 2],
    available: [bool; 2],
) -> Option<usize> {
    let r = ui
        .allocate_exact_size(vec2(ui.available_width(), 27.), Sense::hover())
        .0;
    let mut label_rect = r;
    label_rect.max.x = at(r, 0).x - 42.;
    fit(ui, label_rect, label, body(13.), DIM);
    for i in 0..2 {
        let c = at(r, i) - vec2(19., 0.);
        let rect = Rect::from_center_size(c, vec2(38., 20.));
        if !available[i] {
            text(ui, c, Align2::CENTER_CENTER, "—", mono(14.), DIM);
            ui.interact(rect, ui.id().with(("missing", tag, i)), Sense::hover())
                .on_hover_text(format!("{} has no {tag} feature", LETTER[i]));
            continue;
        }
        let resp =
            click(ui, rect, (tag, i)).on_hover_text(format!("{}  ·  {label}  /  {tag}", LETTER[i]));
        ui.painter()
            .rect_filled(rect, 10., if vals[i] { ACC[i] } else { LINE });
        ui.painter().circle_filled(
            c + vec2(if vals[i] { 9. } else { -9. }, 0.),
            7.,
            if vals[i] { STAGE } else { DIM },
        );
        if resp.clicked() {
            return Some(i);
        }
    }
    None
}
impl Studio {
    pub(super) fn inspector(&mut self, ui: &mut Ui, r: Rect) {
        ui.painter().rect_filled(r, 7., STAGE);
        let anatomy = self.page == Page::Anatomy;
        area(ui, r.shrink2(vec2(16., 17.)), "inspector", |ui| {
            ui.spacing_mut().item_spacing.y = 5.;
            ScrollArea::vertical()
                .id_salt(("rail", anatomy))
                .auto_shrink([false, false])
                .show(ui, |ui| self.inspect_content(ui, anatomy));
        });
    }

    fn inspect_content(&mut self, ui: &mut Ui, anatomy: bool) {
        ui.set_width(ui.available_width() - 4.);
        if anatomy {
            heading(ui, "Outline");
            ui.horizontal_wrapped(|ui| {
                if ui.checkbox(&mut self.stage.points, "Points").changed() {
                    ui.ctx().request_repaint()
                }
                ui.checkbox(&mut self.stage.handles, "Handles");
                if ui.checkbox(&mut self.stage.fill, "Ink").changed() {
                    self.stage.invalidate();
                }
            });
            let pair = [self.glyph_run(0), self.glyph_run(1)];
            let run = &pair[self.side];
            if let Some(g) = run.glyphs.first() {
                ui.label(
                    RichText::new(format!(
                        "{}   /   GID {}   /   {} contours",
                        g.name,
                        g.id,
                        run.ops
                            .iter()
                            .filter(|a| matches!(a, lamina::Op::Move(_)))
                            .count()
                    ))
                    .monospace()
                    .color(ACC[self.side])
                    .size(12.),
                );
            }
            ui.label(RichText::new("Squares mark anchors. Circles mark Bézier controls. Hover to read coordinates.").size(12.).color(DIM));
            rule(ui);
            group(ui, "Glyph metrics");
            for (j, k) in [
                "Glyph ID",
                "Advance",
                "Left bearing",
                "Right bearing",
                "Ink width",
                "Ink height",
            ]
            .iter()
            .enumerate()
            {
                metric(
                    ui,
                    k,
                    pair.each_ref().map(|t| {
                        let Some(g) = t.glyphs.first() else {
                            return "—".into();
                        };
                        let [a, b, c, d] = t.bounds.unwrap_or_default();
                        match j {
                            0 => g.id.to_string(),
                            1 => g.advance.to_string(),
                            2 => g.lsb.to_string(),
                            3 => (g.advance - g.lsb as f32 - c + a).to_string(),
                            4 => (c - a).to_string(),
                            _ => (d - b).to_string(),
                        }
                    }),
                );
            }
            rule(ui);
        }
        group(ui, "Metrics");
        let m = self.fonts.each_ref().map(|f| f.metrics());
        for (j, name) in [
            "Units per em",
            "Ascender",
            "Cap height",
            "x-height",
            "Descender",
            "Line gap",
        ]
        .iter()
        .enumerate()
        {
            metric(
                ui,
                name,
                m.map(|v| match j {
                    0 => v.upem.to_string(),
                    1 => v.asc.to_string(),
                    2 => v.cap.to_string(),
                    3 => v.x.to_string(),
                    4 => v.desc.to_string(),
                    _ => v.line_gap.to_string(),
                }),
            );
        }
        if !anatomy {
            metric(
                ui,
                "Width (em)",
                self.runs.each_ref().map(|r| format!("{:.3}", r.em())),
            );
        }
        self.variation_axes(ui);
        if !anatomy {
            rule(ui);
            group(ui, "OpenType");
            self.feature_controls(ui);
            metric(
                ui,
                "Shaped glyphs",
                self.runs.each_ref().map(|r| r.glyphs.len().to_string()),
            );
            metric(
                ui,
                "Kern Δ (units)",
                self.kerning.map(|k| format!("{k:+.0}")),
            );
            rule(ui);
            heading(ui, "Glyph sequence");
            ui.label(
                RichText::new(
                    "Select a shaped glyph to inspect its outline. Advances are in font units.",
                )
                .size(12.)
                .color(DIM),
            );
            let mut selected = None;
            for i in 0..2 {
                ui.label(
                    RichText::new(format!("{}   /   {}", LETTER[i], self.fonts[i].info.name))
                        .size(13.)
                        .color(ACC[i]),
                );
                for (j, g) in self.runs[i].glyphs.iter().enumerate() {
                    let row = columns(ui);
                    let res = click(ui, row, ("glyph", i, j));
                    if res.hovered() {
                        ui.painter().rect_filled(row, 2., SURFACE);
                    }
                    let name = if g.name.is_empty() {
                        format!("gid{}", g.id)
                    } else {
                        g.name.clone()
                    };
                    let mut left = row;
                    left.max.x -= 90.;
                    fit(ui, left, &name, mono(12.), LIGHT);
                    text(
                        ui,
                        row.right_center(),
                        Align2::RIGHT_CENTER,
                        format!("{:.0}  {:+.0}", g.advance, g.advance - g.nominal),
                        mono(11.5),
                        DIM,
                    );
                    if res.clicked() {
                        selected = Some((
                            i,
                            g.id,
                            self.sample
                                .get(g.cluster as usize..)
                                .and_then(|s| s.chars().next())
                                .unwrap_or(' '),
                        ))
                    }
                    res.on_hover_text(format!(
                        "GID {}  ·  byte {}  ·  nominal {}  ·  offset y {}",
                        g.id, g.cluster, g.nominal, g.origin[1]
                    ));
                }
            }
            if let Some((i, id, c)) = selected {
                self.inspect(c, i, Some(id))
            }
        }
    }
}
impl Studio {
    fn variation_axes(&mut self, ui: &mut Ui) {
        rule(ui);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("VARIATION AXES")
                    .font(title(13.))
                    .color(HEADING),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("Reset").clicked() {
                    for f in &mut self.fonts {
                        for a in &mut f.info.axes {
                            a.value = a.default;
                        }
                    }
                }
            });
        });
        for (i, f) in self.fonts.iter_mut().enumerate() {
            let row = columns(ui);
            fit(
                ui,
                row,
                &format!("{}    {}", LETTER[i], f.info.name),
                body(13.),
                ACC[i],
            );
            if f.info.axes.is_empty() {
                ui.label(RichText::new("Static face").size(12.).color(DIM));
            }
            for a in &mut f.info.axes {
                let slot = ui
                    .allocate_exact_size(vec2(ui.available_width(), 29.), Sense::hover())
                    .0;
                let value_box = box_at(slot.right() - 62., slot.top(), 62., slot.height());
                let end = value_box.left() - 9.;
                let length = (slot.width() * 0.34).min(98.);
                let label = if a.label.is_empty() { &a.tag } else { &a.label };
                let name = box_at(slot.left(), slot.top(), length, slot.height());
                fit(ui, name, label, body(12.5), DIM);
                ui.interact(name, ui.id().with((i, &a.tag)), Sense::hover())
                    .on_hover_text(format!("{}  ·  {} to {}", a.tag, a.min, a.max));
                let track = box_at(
                    name.right() + 5.,
                    slot.top(),
                    (end - name.right() - 8.).max(32.),
                    slot.height(),
                );
                let knob = ui
                    .interact(
                        track,
                        ui.id().with(("axis", i, &a.tag)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(CursorIcon::ResizeHorizontal)
                    .on_hover_text("Double-click to reset");
                if knob.double_clicked() {
                    a.value = a.default
                } else if (knob.clicked() || knob.dragged())
                    && let Some(pt) = knob.interact_pointer_pos()
                {
                    a.value = remap_clamp(pt.x, track.x_range(), a.min..=a.max);
                }
                let y = track.center().y;
                let thumb = remap_clamp(a.value, a.min..=a.max, track.x_range());
                ui.painter().hline(track.x_range(), y, (2., LINE));
                ui.painter().hline(track.left()..=thumb, y, (2., ACC[i]));
                ui.painter().circle_filled(
                    pos2(thumb, y),
                    if knob.hovered() { 6. } else { 4.5 },
                    ACC[i],
                );
                // The row already occupies its slot. Wide values must not
                // expand the inspector and push later switches off the rail.
                ui.place(
                    value_box,
                    DragValue::new(&mut a.value)
                        .range(a.min..=a.max)
                        .speed(((a.max - a.min) / 500.).max(0.01))
                        .max_decimals(2),
                );
            }
            ui.add_space(3.);
        }
    }
    fn feature_controls(&mut self, ui: &mut Ui) {
        let common = [
            ("kern", "Kerning"),
            ("liga", "Ligatures"),
            ("smcp", "Small caps"),
            ("c2sc", "Caps to small caps"),
            ("onum", "Old-style figures"),
            ("lnum", "Lining figures"),
            ("pnum", "Proportional figures"),
            ("tnum", "Tabular figures"),
            ("frac", "Fractions"),
            ("zero", "Slashed zero"),
            ("case", "Case-sensitive forms"),
            ("calt", "Contextual alternates"),
        ];
        let mut tags = self
            .fonts
            .iter()
            .flat_map(|f| f.info.features.iter().cloned())
            .collect::<std::collections::BTreeSet<_>>();
        let mut row = |ui: &mut Ui, key: &str, name: &str| {
            let present = self
                .fonts
                .each_ref()
                .map(|f| f.info.features.iter().any(|s| s == key));
            let on = self.styles.each_ref().map(|s| s.enabled(key));
            if let Some(i) = switch(ui, name, key, on, present) {
                let _ = self.styles[i].set(key, (!on[i]).into());
            }
        };
        for (tag, label) in common {
            if tags.remove(tag) {
                row(ui, tag, label)
            }
        }
        for n in 1..=20 {
            let tag = format!("ss{n:02}");
            if tags.remove(&tag) {
                row(ui, &tag, &format!("Stylistic set {n}"))
            }
        }
        if !tags.is_empty() {
            ui.collapsing("More features", |ui| {
                for tag in &tags {
                    row(ui, tag, tag);
                }
            });
        }
    }
}
