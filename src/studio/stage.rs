use super::*;
use lamina::Op;
type Mask = Option<(TextureHandle, [u32; 5])>;
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Stage {
    split: f32,
    zoom: f32,
    #[serde(with = "pan_data")]
    pan: Vec2,
    overlay: bool,
    centered: bool,
    guides: bool,
    pub points: bool,
    pub handles: bool,
    pub fill: bool,
    #[serde(skip)]
    masks: [Mask; 20],
    #[serde(skip)]
    rows: Option<Vec<[Run; 2]>>,
    waterfall: bool,
    optical: bool,
}
impl Default for Stage {
    fn default() -> Self {
        Self {
            split: 0.477,
            zoom: 1.,
            pan: Vec2::ZERO,
            overlay: false,
            centered: true,
            guides: true,
            points: true,
            handles: true,
            fill: true,
            masks: Default::default(),
            rows: None,
            waterfall: false,
            optical: false,
        }
    }
}
mod pan_data {
    use super::*;
    pub fn serialize<S: serde::Serializer>(p: &Vec2, s: S) -> Result<S::Ok, S::Error> {
        serde::Serialize::serialize(&[p.x, p.y], s)
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec2, D::Error> {
        let v: [f32; 2] = serde::Deserialize::deserialize(d)?;
        Ok(v.into())
    }
}
impl Stage {
    pub fn valid(&self) -> bool {
        (0.0..=1.0).contains(&self.split)
            && (0.2..=12.).contains(&self.zoom)
            && self.pan.length() < 1e6
    }

    #[cfg(test)]
    pub fn position(&self) -> f32 {
        self.split
    }
    #[cfg(test)]
    pub fn ids(&self) -> [TextureId; 2] {
        std::array::from_fn(|i| self.masks[i].as_ref().unwrap().0.id())
    }
    pub fn fit(&mut self) {
        self.zoom = 1.;
        self.pan = Vec2::ZERO
    }
    pub fn invalidate(&mut self) {
        self.rows = None;
        self.masks = Default::default()
    }
    fn paint_mask(mask: &mut Mask, ui: &Ui, run: &Run, view: &View, clip: Rect, color: Color32) {
        if run.ops.is_empty() || !clip.is_positive() {
            return;
        }
        let ppp = ui
            .ctx()
            .pixels_per_point()
            .min(3200. / view.rect.width())
            .min(2400. / view.rect.height());
        let w = (view.rect.width() * ppp).round().max(1.) as u32;
        let h = (view.rect.height() * ppp).round().max(1.) as u32;
        let org = (view.origin - view.rect.min) * ppp;
        let outlines = view.outline;
        let key = [
            w,
            h,
            org.x.to_bits(),
            org.y.to_bits(),
            (view.em * ppp).to_bits(),
        ];
        if mask.as_ref().is_none_or(|(_, k)| *k != key) {
            let render = if outlines {
                lamina::wireframe
            } else {
                lamina::raster
            };
            let pix = render(run, [w, h], [org.x, org.y], view.em * ppp);
            let img = ColorImage::from_rgba_premultiplied([w as usize, h as usize], &pix);
            *mask = Some((
                ui.ctx().load_texture("proof", img, TextureOptions::LINEAR),
                key,
            ));
        }
        if let Some((tex, _)) = mask {
            ui.painter()
                .with_clip_rect(clip)
                .image(tex.id(), view.rect, UV, color);
        }
    }
}
struct View {
    rect: Rect,
    origin: Pos2,
    em: f32,
    outline: bool,
}
impl View {
    fn map(&self, pt: [f32; 2], run: &Run) -> Pos2 {
        self.origin + vec2(pt[0], -pt[1]) * (self.em / run.upem)
    }
    fn nodes(&self, ui: &Ui, run: &Run, handles: bool) {
        let p = ui.painter().with_clip_rect(self.rect);
        let mut prev = Pos2::ZERO;
        let mut first = Pos2::ZERO;
        let mut anchors = vec![];
        let mut controls = vec![];
        let mut strokes = Vec::new();
        let node = |pt| self.map(pt, run);
        for cmd in &run.ops {
            let end = match *cmd {
                Op::Move(a) => {
                    first = node(a);
                    first
                }
                Op::Line(a) => node(a),
                Op::Quad(a, b) => {
                    if handles {
                        controls.push(node(a));
                        strokes.extend([[prev, node(a)], [node(a), node(b)]]);
                    }
                    node(b)
                }
                Op::Cubic(a, b, c) => {
                    if handles {
                        controls.extend([node(a), node(b)]);
                        strokes.extend([[prev, node(a)], [node(b), node(c)]]);
                    }
                    node(c)
                }
                Op::Close => {
                    prev = first;
                    continue;
                }
            };
            anchors.push(end);
            prev = end;
        }
        for line in strokes {
            p.line_segment(line, (1., Color32::from_rgb(178, 112, 41)));
        }
        let mut hovered = None;
        let mouse = ui.input(|i| i.pointer.hover_pos());
        for (set, kind) in [(controls, "Control"), (anchors, "Anchor")] {
            for pos in set {
                if !self.rect.contains(pos) {
                    continue;
                }
                if mouse.is_some_and(|m| m.distance(pos) < 6.) {
                    hovered = Some((pos, kind))
                }
                if kind == "Control" {
                    p.circle(pos, 3.1, PAPER, (1.4, PIGMENT[1]));
                } else {
                    p.rect(
                        Rect::from_center_size(pos, vec2(6.5, 6.5)),
                        1.,
                        PAPER,
                        (1.6, PIGMENT[0]),
                        StrokeKind::Inside,
                    );
                }
            }
        }
        if let Some((pt, kind)) = hovered {
            let xy = (pt - self.origin) * (run.upem / self.em);
            let c = pos2(
                pt.x.clamp(self.rect.left() + 94., self.rect.right() - 94.),
                (pt.y - 26.).max(self.rect.top() + 18.),
            );
            p.rect_filled(Rect::from_center_size(c, vec2(185., 26.)), 4., INK);
            p.text(
                c,
                Align2::CENTER_CENTER,
                format!("{kind}   {:.1}, {:.1}", xy.x, -xy.y),
                mono(11.),
                LIGHT,
            );
        }
    }
}
impl Studio {
    fn waterfall_proof(&mut self, ui: &Ui, rect: Rect, seam: f32) {
        const SIZES: [f32; 9] = [8., 10., 12., 14., 18., 24., 36., 48., 72.];
        let rows = self.stage.rows.get_or_insert_with(|| {
            SIZES
                .into_iter()
                .map(|size| {
                    std::array::from_fn(|i| {
                        let mut face = self.fonts[i].clone();
                        if self.stage.optical
                            && let Some(a) = face.info.axes.iter_mut().find(|a| a.tag == "opsz")
                        {
                            a.value = size.clamp(a.min, a.max);
                        }
                        face.shape(&self.sample, self.styles[i].clone())
                    })
                })
                .collect()
        });
        let p = ui.painter().with_clip_rect(rect);
        let zoom = self.stage.zoom * (rect.height() / 372.).min(1.);
        let mut top = rect.center().y - 186. * zoom + self.stage.pan.y;
        for (n, (&size, runs)) in SIZES.iter().zip(rows.iter()).enumerate() {
            let em = size * zoom;
            let h = (size * 1.2 + 9.) * zoom;
            let baseline = top + h * 0.5 + em * 0.31;
            let bounds = box_at(rect.left() + 52., top, rect.width() - 65., h);
            top += h;
            let area = bounds.intersect(rect);
            if !area.is_positive() {
                continue;
            }
            p.text(
                pos2(rect.left() + 35., bounds.center().y),
                Align2::RIGHT_CENTER,
                format!("{size:.0}"),
                mono(10.5),
                Color32::from_rgb(109, 105, 97),
            );
            if self.stage.guides {
                p.line_segment(
                    [
                        pos2(bounds.left(), baseline),
                        pos2(bounds.right(), baseline),
                    ],
                    (0.7, Color32::from_rgb(215, 211, 201)),
                );
            }
            for (i, run) in runs.iter().enumerate() {
                let mut clip = area;
                if !self.stage.overlay {
                    if i == 0 {
                        clip.max.x = clip.right().min(seam)
                    } else {
                        clip.min.x = clip.left().max(seam)
                    }
                }
                let x = if self.stage.centered {
                    rect.center().x - run.em() * em * 0.5
                } else {
                    bounds.left() + 8.
                };
                let view = View {
                    rect: area,
                    origin: pos2(x + self.stage.pan.x, baseline),
                    em,
                    outline: false,
                };
                let color = if self.stage.overlay {
                    PIGMENT[i].linear_multiply(0.68)
                } else {
                    INK
                };
                Stage::paint_mask(
                    &mut self.stage.masks[2 + n * 2 + i],
                    ui,
                    run,
                    &view,
                    clip,
                    color,
                );
            }
        }
    }

    fn input_bar(&mut self, ui: &mut Ui, r: Rect, anatomy: bool) {
        let x = r.right();
        let input = Rect::from_min_max(
            if anatomy {
                r.min
            } else {
                r.min + vec2(10., 4.)
            },
            pos2(
                x - if anatomy {
                    340.
                } else if self.optical_button() {
                    286.
                } else {
                    162.
                },
                r.top() + if anatomy { 34. } else { 38. },
            ),
        );
        area(ui, input, "input", |ui| {
            if anatomy {
                ui.horizontal(|ui| {
                    let mut s = self.letter.clone();
                    let resp = ui.add_sized(
                        [54., 34.],
                        TextEdit::singleline(&mut s)
                            .margin(Margin::symmetric(9, 2))
                            .vertical_align(Align::Center)
                            .hint_text("Aa"),
                    );
                    if resp.changed() {
                        self.letter = s
                            .chars()
                            .next_back()
                            .map(|c| c.to_string())
                            .unwrap_or_default();
                        self.glyph = None;
                        self.stage.invalidate();
                    }
                    ui.label(
                        RichText::new(if self.letter.is_empty() {
                            "No map".to_owned()
                        } else {
                            format!("U+{:04X}", self.current() as u32)
                        })
                        .monospace()
                        .color(DIM),
                    );
                    let mut gid = self.glyph_run(self.side).glyphs.first().map_or(0, |g| g.id);
                    if ui
                        .add(
                            DragValue::new(&mut gid)
                                .prefix("GID ")
                                .range(0..=self.fonts[self.side].info.glyphs.saturating_sub(1)),
                        )
                        .changed()
                    {
                        self.inspect(self.current(), self.side, Some(gid));
                    }
                });
            } else {
                ui.visuals_mut().override_text_color = Some(INK);
                ui.visuals_mut().extreme_bg_color = Color32::from_rgb(235, 232, 222);
                ui.visuals_mut().selection.bg_fill = Color32::from_rgb(197, 209, 238);
                ui.visuals_mut().selection.stroke = Stroke::new(1.0_f32, INK);
                let resp = ui.add_sized(
                    [ui.available_width(), 34.],
                    TextEdit::singleline(&mut self.sample)
                        .id(Id::new("sample"))
                        .char_limit(512)
                        .text_color(INK)
                        .margin(Margin::symmetric(12, 2))
                        .vertical_align(Align::Center)
                        .hint_text(
                            RichText::new("Type a word or phrase…").color(Color32::from_gray(94)),
                        ),
                );
                if resp.changed() {
                    self.stage.fit();
                }
                resp.on_hover_text("Your sample is shaped independently by both fonts.");
            }
        });
        let right = |offset: f32, w: f32| {
            box_at(
                x - offset,
                if anatomy { r.top() } else { r.bottom() - 131. },
                w,
                if anatomy { 34. } else { 31. },
            )
        };
        if anatomy {
            for (i, letter) in LETTER.into_iter().enumerate() {
                if pill(
                    ui,
                    right(332. - i as f32 * 44., 42.),
                    ("which", i),
                    letter,
                    self.side == i,
                )
                .clicked()
                {
                    self.side = i;
                    self.glyph = None;
                    self.stage.invalidate();
                }
            }
        } else if pill(ui, right(245., 72.), "example", "Samples", false)
            .on_hover_text("Cycle through sample texts")
            .clicked()
        {
            let samples = [
                "Affinity",
                "AVATAR",
                "Rag & Bone",
                "office ffi fl",
                "Hamburgefontsiv",
                "0123456789",
                "Sphinx of black quartz, judge my vow.",
            ];
            let n = samples
                .iter()
                .position(|s| *s == self.sample)
                .map_or(0, |i| (i + 1) % samples.len());
            self.sample = samples[n].into();
            self.stage.fit();
        }
        if pill(ui, right(171., 32.), "minus", "−", false).clicked() {
            self.stage.zoom = (self.stage.zoom / 1.2).max(0.2)
        }
        if pill(
            ui,
            right(138., 60.),
            "fit",
            &format!("{:.0}%", self.stage.zoom * 100.),
            false,
        )
        .on_hover_text("Reset zoom and position")
        .clicked()
        {
            self.stage.fit()
        }
        if pill(ui, right(77., 32.), "plus", "+", false).clicked() {
            self.stage.zoom = (self.stage.zoom * 1.2).min(12.)
        }
        if pill(ui, right(43., 43.), "fit2", "Fit", true).clicked() {
            self.stage.fit()
        }
    }
    pub(super) fn artboard(&mut self, ui: &mut Ui, r: Rect) {
        let anatomy = self.page == Page::Anatomy;
        if anatomy {
            self.input_bar(ui, box_at(r.left(), r.top(), r.width(), 34.), true);
        }
        self.refresh();
        let paper = Rect::from_min_max(
            r.min + vec2(0., if anatomy { 47. } else { 0. }),
            r.max - vec2(0., 140.),
        );
        let sheet = Rect::from_min_max(
            paper.min + vec2(0., if anatomy { 0. } else { 42. }),
            paper.max,
        );
        let res = ui.interact(sheet, Id::new("sheet"), Sense::click_and_drag());
        let move_paper = anatomy || self.stage.overlay || ui.input(|i| i.modifiers.shift);
        let res = res.on_hover_cursor(if move_paper {
            CursorIcon::Grab
        } else {
            CursorIcon::ResizeHorizontal
        });
        if res.hovered() {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            if dy != 0. {
                self.stage.zoom = (self.stage.zoom * (dy * 0.004).exp()).clamp(0.2, 12.)
            }
        }
        if res.double_clicked() {
            self.stage.fit();
            self.stage.split = 0.5
        } else if res.dragged() || res.clicked() {
            res.request_focus();
            if move_paper {
                self.stage.pan += res.drag_delta()
            } else if let Some(pos) = res.interact_pointer_pos() {
                self.stage.split = ((pos.x - paper.left()) / paper.width()).clamp(0., 1.);
            }
        }
        if res.has_focus() && !anatomy && !self.stage.overlay {
            let dir = ui.input(|i| {
                i.key_pressed(Key::ArrowRight) as i32 - i.key_pressed(Key::ArrowLeft) as i32
            });
            self.stage.split = (self.stage.split + dir as f32 * 0.01).clamp(0., 1.);
        }
        ui.painter().rect_filled(paper, 6., PAPER);
        if !anatomy {
            self.input_bar(ui, r, false);
            let x = if self.optical_button() { 276. } else { 151. };
            self.line_controls(ui, pos2(paper.right() - x, paper.top() + 5.));
            self.refresh();
        }
        let waterfall = !anatomy && self.stage.waterfall;
        if waterfall {
            self.waterfall_proof(
                ui,
                paper.shrink2(vec2(3., 43.)),
                paper.left() + paper.width() * self.stage.split,
            );
        }
        let glyphs;
        let traces = if anatomy {
            glyphs = [self.glyph_run(0), self.glyph_run(1)];
            &glyphs
        } else {
            &self.runs
        };
        let inner = paper.shrink2(vec2(3., 4.));
        let viewbox = inner.shrink2(vec2(0., 39.));
        let seam = paper.left() + paper.width() * self.stage.split;
        if !waterfall {
            let mut limits = if anatomy {
                [0., -0.08, 0.18, 0.5]
            } else {
                [0., -0.23, 0.18, 0.76]
            };
            let span = traces[0].em().max(traces[1].em());
            let center = |run: &Run| {
                if self.stage.centered && !anatomy {
                    (span - run.em()) / 2.
                } else {
                    0.
                }
            };
            let offsets = traces.each_ref().map(center);
            for run in traces {
                let b = run.bounds.unwrap_or([0.; 4]);
                limits[0] = f32::min(limits[0], center(run) + b[0] / run.upem);
                limits[1] = f32::min(limits[1], b[1] / run.upem);
                limits[2] = f32::max(limits[2], center(run) + run.em().max(b[2] / run.upem));
                limits[3] = f32::max(limits[3], b[3] / run.upem);
            }
            let [l, b, right, t] = limits;
            let em = ((viewbox.width() - 90.) / (right - l))
                .min((viewbox.height() - 18.) / (t - b))
                * self.stage.zoom;
            let origin =
                viewbox.center() + vec2(-(l + right) / 2., (b + t) / 2.) * em + self.stage.pan;

            for i in 0..2 {
                if anatomy && i != self.side {
                    continue;
                }
                let origin = origin + vec2(offsets[i] * em, 0.);
                let view = View {
                    rect: viewbox,
                    origin,
                    em,
                    outline: anatomy && !self.stage.fill,
                };
                let mut clip = viewbox;
                if !anatomy && !self.stage.overlay {
                    if i == 0 {
                        clip.max.x = seam.min(viewbox.right())
                    } else {
                        clip.min.x = seam.max(viewbox.left())
                    }
                }
                if !clip.is_positive() {
                    continue;
                }
                let p = ui.painter().with_clip_rect(clip);
                if self.stage.guides {
                    let metrics = self.fonts[i].metrics();
                    let h = em / metrics.upem as f32;
                    let mut last = -1e5;
                    for (name, val) in [
                        ("Asc", metrics.asc),
                        ("Cap", metrics.cap),
                        ("x", metrics.x),
                        ("Base", 0),
                        ("Desc", metrics.desc),
                    ] {
                        let y = origin.y - val as f32 * h;
                        if !(viewbox.top() + 15.0..viewbox.bottom()).contains(&y) || y - last < 13.
                        {
                            continue;
                        }
                        last = y;
                        let ink = if name == "Base" {
                            Color32::from_rgb(172, 168, 156)
                        } else {
                            Color32::from_rgb(216, 212, 199)
                        };
                        p.line_segment(
                            [
                                pos2(viewbox.left() + 12., y),
                                pos2(viewbox.right() - 12., y),
                            ],
                            (0.9, ink),
                        );
                        if clip.width() > 56. && (!self.stage.overlay || i == 0 || anatomy) {
                            let x = if i == 0 {
                                viewbox.left() + 15.
                            } else {
                                viewbox.right() - 15.
                            };
                            p.text(
                                pos2(x, y - 2.),
                                if i == 0 {
                                    Align2::LEFT_BOTTOM
                                } else {
                                    Align2::RIGHT_BOTTOM
                                },
                                name,
                                mono(10.),
                                Color32::from_rgb(118, 117, 114),
                            );
                        }
                    }
                    if anatomy {
                        for x in [origin.x, origin.x + em * traces[i].em()] {
                            p.line_segment(
                                [pos2(x, clip.top()), pos2(x, clip.bottom())],
                                (1., Color32::from_rgb(201, 195, 175)),
                            );
                        }
                    }
                }
                let tint = if !anatomy && self.stage.overlay {
                    PIGMENT[i].linear_multiply(0.68)
                } else {
                    INK
                };
                Stage::paint_mask(&mut self.stage.masks[i], ui, &traces[i], &view, clip, tint);
                if anatomy && self.stage.points {
                    view.nodes(ui, &traces[i], self.stage.handles)
                }
                if traces[i].ops.is_empty() && (anatomy || clip.width() > 195.) {
                    p.text(
                        clip.center(),
                        Align2::CENTER_CENTER,
                        if anatomy && traces[i].glyphs.is_empty() {
                            "Not mapped"
                        } else if self.sample.is_empty() && !anatomy {
                            "Type a sample"
                        } else {
                            "No vector outline"
                        },
                        body(14.),
                        INK,
                    );
                }
            }
        }
        for i in 0..2 {
            let x = if i == 0 {
                paper.left() + 18.
            } else {
                paper.right() - 18.
            };
            let a = if i == 0 {
                Align2::LEFT_CENTER
            } else {
                Align2::RIGHT_CENTER
            };
            let color = if anatomy && i != self.side {
                Color32::GRAY
            } else {
                PIGMENT[i]
            };
            if anatomy {
                let tag = format!("{}   /   {}", LETTER[i], self.fonts[i].info.name);
                let mut tr = box_at(x, paper.top() + 7., paper.width() / 2. - 44., 26.);
                if i == 1 {
                    tr = tr.translate(vec2(-tr.width(), 0.))
                }
                let len = ui
                    .painter()
                    .layout_no_wrap(tag.clone(), mono(12.), color)
                    .size()
                    .x;
                if len > tr.width() {
                    fit(ui, tr, &tag, mono(12.), color)
                } else {
                    text(ui, pos2(x, tr.center().y), a, tag, mono(12.), color);
                }
            }
            if waterfall {
                continue;
            }
            let run = &traces[i];
            let status = if run.missing() > 0 {
                format!("{} missing", run.missing())
            } else if run.glyphs.is_empty() {
                "—".to_owned()
            } else {
                format!("{:.3} em", run.em())
            };
            if !anatomy && !self.stage.overlay && (x - seam).abs() < 102. {
                continue;
            }
            text(
                ui,
                pos2(x, paper.bottom() - 19.),
                a,
                status,
                mono(12.),
                color,
            );
        }
        if !anatomy && !self.stage.overlay {
            let p = ui.painter();
            let sx = seam.clamp(paper.left() + 1., paper.right() - 1.);
            p.line_segment(
                [pos2(sx, paper.top() + 42.), pos2(sx, paper.bottom())],
                (1.4, Color32::from_rgb(102, 98, 88)),
            );
            let c = pos2(
                sx.clamp(paper.left() + 20., paper.right() - 20.),
                paper.bottom() - 23.,
            );
            p.circle(c, 17., STAGE, (1.8, PAPER));
            for sign in [-1., 1.] {
                p.add(Shape::line(
                    vec![
                        c + vec2(4. * sign, -4.),
                        c + vec2(8. * sign, 0.),
                        c + vec2(4. * sign, 4.),
                    ],
                    (1.5, LIGHT),
                ));
            }
            p.line_segment([c - vec2(0., 6.), c + vec2(0., 6.)], (1., ACTIVE));
        }
        let left = paper.left();
        let y = paper.bottom() + 9.;
        let ctl = |x: f32, w: f32| box_at(left + x, y, w, 31.);
        if !anatomy {
            for (n, label) in ["Wipe", "Overlay"].iter().enumerate() {
                if pill(
                    ui,
                    ctl(77. * n as f32, 74.),
                    label,
                    label,
                    self.stage.overlay == (n == 1),
                )
                .clicked()
                {
                    self.stage.overlay = n == 1
                }
            }
        } else if pill(ui, ctl(0., 147.), "back", "Back to comparison", false).clicked() {
            self.navigate(Page::Compare)
        }
        let guides = ctl(161., 73.);
        if pill(ui, guides, "guides", "Guides", self.stage.guides).clicked() {
            self.stage.guides = !self.stage.guides
        }
        if !anatomy
            && pill(ui, ctl(241., 76.), "center", "Center", self.stage.centered)
                .on_hover_text(
                    "Align the centers of the two advances. Turn off to align their origins.",
                )
                .clicked()
        {
            self.stage.centered = !self.stage.centered
        }
        let last = if anatomy { guides } else { ctl(241., 76.) };
        let hint = if anatomy || self.stage.overlay {
            "Drag to pan  ·  Scroll to zoom"
        } else {
            "Drag to compare  ·  Shift + drag to pan  ·  Scroll to zoom"
        };
        let galley = ui
            .painter()
            .layout_no_wrap(hint.to_owned(), body(11.5), DIM);
        let end = paper.right() - if anatomy { 0. } else { 245. };
        let gap = end - last.right();
        if gap >= galley.size().x + 16. {
            let center = if anatomy {
                end - galley.size().x / 2.
            } else {
                end - gap / 2.
            };
            ui.painter().galley(
                pos2(center, last.center().y) - galley.size() / 2.,
                galley,
                DIM,
            );
        }
        self.strip(ui, Rect::from_min_max(pos2(left, y + 50.), r.max));
    }
    fn optical_button(&self) -> bool {
        self.stage.waterfall
            && self
                .fonts
                .iter()
                .any(|f| f.info.axes.iter().any(|a| a.tag == "opsz"))
    }
    fn line_controls(&mut self, ui: &Ui, origin: Pos2) {
        let pill = |ui: &Ui, rect: Rect, key: &str, label: &str, selected: bool| {
            let resp = click(ui, rect, key);
            if selected || resp.hovered() {
                ui.painter()
                    .rect_filled(rect, 4., Color32::from_rgb(224, 219, 209));
            }
            text(
                ui,
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                body(13.),
                INK,
            );
            resp
        };
        let ctl = |x, w| box_at(origin.x + x, origin.y, w, 31.);
        let waterfall_button = ctl(53., 86.);
        for (r, label, waterfall) in [
            (ctl(0., 51.), "Line", false),
            (waterfall_button, "Waterfall", true),
        ] {
            if pill(ui, r, label, label, self.stage.waterfall == waterfall).clicked() {
                self.stage.waterfall = waterfall;
                self.stage.fit();
            }
        }
        if self.optical_button() {
            let optical_button = ctl(145., 119.);
            if pill(
                ui,
                optical_button,
                "optical",
                "Auto optical size",
                self.stage.optical,
            )
            .on_hover_text("Optical size follows line size, within each face’s supported range.")
            .clicked()
            {
                self.stage.optical = !self.stage.optical;
                self.stage.invalidate();
            }
        }
    }
    fn strip(&mut self, ui: &Ui, r: Rect) {
        let n = ((r.width() + 8.) / 73.).floor().clamp(5., 14.) as usize;
        let mut items = Vec::new();
        for c in self.sample.chars().chain("AgQ&Raefis2?B0".chars()) {
            if !c.is_whitespace() && !items.contains(&c) {
                items.push(c)
            }
            if items.len() == n {
                break;
            }
        }
        let w = (r.width() + 8.) / n as f32 - 8.;
        for (idx, &c) in items.iter().enumerate() {
            let slot = box_at(r.left() + idx as f32 * (w + 8.), r.top(), w, r.height());
            let hit = click(ui, slot, ("letter", idx))
                .on_hover_text(format!("Inspect {c}  ·  U+{:04X}", c as u32));
            let focus = self.page == Page::Anatomy && self.current() == c && self.glyph.is_none();
            ui.painter().rect_filled(slot, 5., SURFACE);
            if hit.hovered() || focus {
                border(ui, slot, if focus { ACTIVE } else { DIM })
            }
            let side = if self.fonts[self.side].map.contains_key(&c) {
                self.side
            } else {
                1 - self.side
            };
            self.comparison
                .preview(ui, &self.fonts, side, c, slot.shrink2(vec2(9., 10.)), LIGHT);
            if hit.clicked() {
                self.inspect(c, side, None)
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optical_rows_preserve_original_axes() {
        let ctx = Context::default();
        let mut app = Studio::new(&ctx);
        let Some(axis) = app.fonts[0].info.axes.iter().find(|a| a.tag == "opsz") else {
            return;
        };
        let original = axis.value;
        app.stage.waterfall = true;
        app.stage.optical = true;
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 864.))),
                ..Default::default()
            },
            |ctx| app.frame(ctx),
        );
        let rows = app.stage.rows.as_ref().unwrap();
        assert_eq!(rows.len(), 9);
        assert_ne!(rows[0][0].advance, rows[8][0].advance);
        assert_eq!(
            app.fonts[0]
                .info
                .axes
                .iter()
                .find(|a| a.tag == "opsz")
                .unwrap()
                .value,
            original
        );
        assert!(app.stage.masks[2..].iter().all(|r| r.is_some()));
    }
}
