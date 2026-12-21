use super::*;
use lamina::{Change, Difference, block};
use std::{
    collections::{BTreeMap, HashMap},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

#[derive(Default)]
pub(super) struct Catalog {
    thumbs: HashMap<(usize, char), Option<TextureHandle>>,
    saved: Option<[Typeface; 2]>,
    chars: Vec<char>,
    blocks: BTreeMap<&'static str, [usize; 2]>,
    query: String,
    scope: Option<&'static str>,
    filter: usize,
    changes: usize,
    worker: Option<mpsc::Receiver<Vec<Difference>>>,
    progress: Arc<AtomicUsize>,
    diff: Option<Vec<Difference>>,
    failed: bool,
    reset: bool,
    view: Option<bool>,
    visible: Vec<usize>,
}
impl Catalog {
    pub fn clear(&mut self) {
        self.progress.store(usize::MAX, Ordering::Relaxed);
        *self = Self::default();
    }
    fn prepare(&mut self, fonts: &[Typeface; 2]) {
        if let Some(old) = &self.saved {
            if (0..2).all(|i| old[i].same_instance(&fonts[i])) {
                return;
            }
            if (0..2).all(|i| Arc::ptr_eq(&old[i].map, &fonts[i].map)) {
                // Variation axes affect contours and spacing, never the cmap.
                // Retain the coverage grid and filters, refresh only derived data.
                self.progress.store(usize::MAX, Ordering::Relaxed);
                self.worker = None;
                self.progress = Arc::default();
                self.diff = None;
                self.failed = false;
                self.thumbs.clear();
                self.reset = true;
            } else {
                self.clear();
            }
        }
        self.saved = Some(fonts.clone());
    }
    pub fn preview(
        &mut self,
        ui: &Ui,
        fonts: &[Typeface; 2],
        side: usize,
        c: char,
        r: Rect,
        col: Color32,
    ) {
        self.prepare(fonts);
        if self.thumbs.len() >= 600 {
            self.thumbs.clear()
        }
        let tex = self.thumbs.entry((side, c)).or_insert_with(|| {
            let run = fonts[side].character(c);
            let [l, b, right, t] = run.bounds?;
            let k = 108. / (right - l).max(t - b).max(run.upem * 0.62);
            let org = [64. - (right + l) * 0.5 * k, 64. + (t + b) * 0.5 * k];
            let pixels = lamina::raster(&run, [128, 128], org, k * run.upem);
            let img = ColorImage::from_rgba_premultiplied([128, 128], &pixels);
            Some(
                ui.ctx()
                    .load_texture(format!("glyph{side}{c}"), img, TextureOptions::LINEAR),
            )
        });
        if let Some(t) = tex {
            let s = r.width().min(r.height());
            ui.painter().image(
                t.id(),
                Rect::from_center_size(r.center(), Vec2::splat(s)),
                UV,
                col,
            );
        } else {
            text(
                ui,
                r.center(),
                Align2::CENTER_CENTER,
                if fonts[side].map.contains_key(&c) {
                    "·"
                } else {
                    "—"
                },
                body(15.),
                DIM,
            )
        }
    }
    fn filter_grid(&mut self, fonts: &[Typeface; 2], changes: bool) {
        if !self.reset && self.view == Some(changes) {
            return;
        }
        self.reset = false;
        self.view = Some(changes);
        let input = self.query.trim();
        let q = input.to_lowercase();
        let literal = match self.query.chars().count() {
            1 => self.query.chars().next(),
            _ => input.chars().next().filter(|_| input.chars().count() == 1),
        };
        let cp = q
            .strip_prefix("u+")
            .and_then(|s| u32::from_str_radix(s, 16).ok())
            .and_then(char::from_u32);
        let matching_blocks: Vec<_> = if cp.or(literal).is_none() && !q.is_empty() {
            self.blocks
                .keys()
                .copied()
                .filter(|name| name.to_lowercase().contains(&q))
                .collect()
        } else {
            Vec::new()
        };
        self.visible = self
            .chars
            .iter()
            .enumerate()
            .filter_map(|(i, &c)| {
                if self.scope.is_some_and(|b| b != block(c)) {
                    return None;
                }
                if let Some(ch) = cp.or(literal) {
                    if ch != c {
                        return None;
                    }
                } else if !q.is_empty() && !matching_blocks.contains(&block(c)) {
                    return None;
                }
                let show = if changes {
                    let change = self.diff.as_ref()?[i].change;
                    match self.changes {
                        0 => !matches!(change, Change::Same | Change::NoOutline),
                        1 => change == Change::Added,
                        2 => change == Change::Removed,
                        3 => matches!(change, Change::Outline | Change::Both),
                        4 => matches!(change, Change::Spacing | Change::Both),
                        5 => change == Change::Same,
                        6 => change == Change::NoOutline,
                        _ => true,
                    }
                } else {
                    match self.filter {
                        1 => fonts.iter().all(|f| f.map.contains_key(&c)),
                        2 => !fonts[1].map.contains_key(&c),
                        3 => !fonts[0].map.contains_key(&c),
                        _ => true,
                    }
                };
                show.then_some(i)
            })
            .collect();
    }
    fn load(&mut self, ctx: &Context, fonts: &[Typeface; 2], changes: bool) {
        self.prepare(fonts);
        if self.chars.is_empty() {
            self.chars = lamina::union(&fonts[0], &fonts[1]);
            for (i, font) in fonts.iter().enumerate() {
                for c in font.map.keys() {
                    self.blocks.entry(block(*c)).or_default()[i] += 1;
                }
            }
        }
        if !changes || self.diff.is_some() || self.failed {
            return;
        }
        if let Some(rx) = &self.worker {
            match rx.try_recv() {
                Ok(d) => {
                    self.diff = Some(d);
                    self.worker = None;
                    self.reset = true
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.failed = true
                }
                _ => {
                    ctx.request_repaint_after(Duration::from_millis(80));
                }
            }
        } else {
            let progress = self.progress.clone();
            let (tx, rx) = mpsc::channel();
            self.worker = Some(rx);
            let fs = fonts.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                if let Some(rows) = lamina::compare(&fs[0], &fs[1], |n, _| {
                    progress.fetch_max(n, Ordering::Relaxed) != usize::MAX
                }) {
                    let _ = tx.send(rows);
                }
                ctx.request_repaint();
            });
        }
    }
}
impl Studio {
    pub(super) fn repertoire(&mut self, ui: &mut Ui, r: Rect) {
        let changes = self.page == Page::Changes;
        let mut save_report = false;
        let cat = &mut self.comparison;
        let fs = &self.fonts;
        cat.load(ui.ctx(), fs, changes);
        let panel = box_at(r.left(), r.top(), 265., r.height());
        ui.painter().rect_filled(panel, 6., STAGE);
        let mut inspect = None;
        area(ui, panel.shrink2(vec2(15., 16.)), "blocks", |ui| {
            ui.label(
                RichText::new(if changes {
                    "Font revisions"
                } else {
                    "Unicode coverage"
                })
                .size(17.),
            );
            if changes {
                for i in 0..2 {
                    ui.label(
                        RichText::new(format!(
                            "{}   {}",
                            LETTER[i],
                            if fs[i].info.version.is_empty() {
                                "No version metadata"
                            } else {
                                &fs[i].info.version
                            }
                        ))
                        .color(ACC[i])
                        .size(12.),
                    );
                }
                save_report = ui
                    .add_enabled(
                        cat.diff.is_some() && self.save.is_none(),
                        Button::new("Save report…"),
                    )
                    .on_hover_text("Write the full JSON comparison and a text summary")
                    .clicked();
                ui.label(RichText::new("B relative to A. Compares encoded outlines, advances and left bearings in em units.").size(12.).color(DIM));
            } else {
                for i in 0..2 {
                    ui.label(
                        RichText::new(format!(
                            "{}    {} {}",
                            LETTER[i],
                            fs[i].info.characters,
                            if fs[i].info.symbol_map {
                                "symbol codes"
                            } else {
                                "mapped characters"
                            }
                        ))
                        .color(ACC[i])
                        .size(13.),
                    );
                }
            }
            ui.separator();
            let r = ui
                .allocate_exact_size(vec2(ui.available_width(), 25.), Sense::hover())
                .0;
            text(
                ui,
                r.left_center(),
                Align2::LEFT_CENTER,
                "Unicode block",
                body(14.),
                LIGHT,
            );
            for i in 0..2 {
                text(
                    ui,
                    r.right_center() - vec2((1 - i) as f32 * 44. + 6., 0.),
                    Align2::RIGHT_CENTER,
                    LETTER[i],
                    mono(12.),
                    ACC[i],
                );
            }
            ui.spacing_mut().item_spacing.y = 2.;
            ScrollArea::vertical().id_salt("blocks").show(ui, |ui| {
                let items = std::iter::once((None, fs.each_ref().map(|f| f.map.len())))
                    .chain(cat.blocks.iter().map(|(k, v)| (Some(*k), *v)));
                for (name, n) in items {
                    let (r, response) = ui
                        .allocate_exact_size(vec2(ui.available_width() - 5., 29.), Sense::click());
                    if response.clicked() {
                        cat.scope = name;
                        cat.reset = true
                    }
                    if response.hovered() || name == cat.scope {
                        ui.painter().rect_filled(r, 3., SURFACE);
                    }
                    let mut left = r;
                    left.min.x += 4.;
                    left.max.x -= 86.;
                    fit(
                        ui,
                        left,
                        name.unwrap_or("All blocks"),
                        body(12.5),
                        if name == cat.scope { LIGHT } else { DIM },
                    );
                    for i in 0..2 {
                        text(
                            ui,
                            r.right_center() - vec2((1 - i) as f32 * 43. + 2., 0.),
                            Align2::RIGHT_CENTER,
                            n[i],
                            mono(10.5),
                            ACC[i],
                        );
                    }
                    response
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(name.unwrap_or("All blocks"));
                }
            });
        });
        let right = Rect::from_min_max(panel.right_top() + vec2(16., 0.), r.max);
        area(ui, right, "grid", |ui| {
            ui.horizontal(|ui| {
                let labels: &[&str] = if changes {
                    &[
                        "All changes",
                        "Added",
                        "Removed",
                        "Outline",
                        "Spacing",
                        "Same",
                        "No outline",
                        "All characters",
                    ]
                } else {
                    &["All characters", "Both fonts", "A only", "B only"]
                };
                let filter = if changes {
                    &mut cat.changes
                } else {
                    &mut cat.filter
                };
                ComboBox::from_id_salt("filters")
                    .width(154.)
                    .selected_text(labels[*filter])
                    .show_ui(ui, |ui| {
                        for (i, l) in labels.iter().enumerate() {
                            if ui.selectable_value(filter, i, *l).changed() {
                                cat.reset = true;
                            }
                        }
                    });
                if ui.button("Clear").clicked() {
                    cat.query.clear();
                    cat.scope = None;
                    *filter = 0;
                    cat.reset = true
                }
                if field(ui, &mut cat.query, "Character, U+ code or Unicode block…").changed() {
                    cat.reset = true;
                }
            });
            if changes && cat.diff.is_none() {
                if cat.failed {
                    ui.label("The comparison worker stopped. Reopen a font to retry.");
                    return;
                }
                ui.add(
                    ProgressBar::new(
                        cat.progress.load(Ordering::Relaxed) as f32 / cat.chars.len().max(1) as f32,
                    )
                    .text("Comparing outlines…"),
                );
                return;
            }
            let reset_scroll = cat.reset;
            cat.filter_grid(fs, changes);
            ui.label(
                RichText::new(format!(
                    "{}   /   {} results     ·     Select a glyph to inspect it",
                    cat.scope.unwrap_or("All blocks"),
                    cat.visible.len()
                ))
                .size(13.)
                .color(DIM),
            );
            if cat.visible.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        if changes
                            && cat.query.is_empty()
                            && cat.scope.is_none()
                            && cat.changes == 0
                        {
                            "No mapped outline or spacing changes"
                        } else {
                            "No matching characters"
                        },
                    )
                });
                return;
            }
            let columns = ((ui.available_width() - 10.) / if changes { 170. } else { 131. })
                .floor()
                .max(2.) as usize;
            let h = if changes { 120. } else { 97. };
            let mut scroll = ScrollArea::vertical()
                .auto_shrink([false, false])
                .id_salt(("chars", changes));
            if reset_scroll {
                scroll = scroll.vertical_scroll_offset(0.);
            }
            scroll.show_rows(ui, h, cat.visible.len().div_ceil(columns), |ui, range| {
                for y in range {
                    let row = ui
                        .allocate_exact_size(vec2(ui.available_width() - 8., h), Sense::hover())
                        .0;
                    let step = (row.width() + 8.) / columns as f32;
                    for x in 0..columns {
                        let Some(&idx) = cat.visible.get(y * columns + x) else {
                            break;
                        };
                        let c = cat.chars[idx];
                        let tile = box_at(row.left() + x as f32 * step, row.top(), step - 8., h);
                        let hit = click(ui, tile, ("tile", c));
                        ui.painter().rect_filled(
                            tile,
                            5.,
                            if hit.hovered() { LINE } else { SURFACE },
                        );
                        text(
                            ui,
                            tile.center_top() + vec2(0., 9.),
                            Align2::CENTER_TOP,
                            format!("U+{:04X}", c as u32),
                            mono(11.5),
                            DIM,
                        );
                        for (i, ink) in ACC.into_iter().enumerate() {
                            let rect = box_at(
                                tile.left() + tile.width() * 0.5 * i as f32,
                                tile.top() + 29.,
                                tile.width() / 2.,
                                56.,
                            )
                            .shrink(2.);
                            cat.preview(ui, fs, i, c, rect, ink);
                        }
                        let mut tip = format!("U+{:04X}   ·   {}", c as u32, block(c));
                        if changes {
                            let d = &cat.diff.as_ref().unwrap()[idx];
                            text(
                                ui,
                                tile.center_bottom() - vec2(0., 10.),
                                Align2::CENTER_BOTTOM,
                                d.change.title(),
                                body(12.),
                                LIGHT,
                            );
                            if let Some(v) = d.delta_em {
                                tip.push_str(&format!("\nAdvance Δ  {v:+.5} em"))
                            }
                        }
                        if hit.clicked() {
                            let mut i = usize::from(
                                hit.interact_pointer_pos()
                                    .is_some_and(|p| p.x > tile.center().x),
                            );
                            if !fs[i].map.contains_key(&c) {
                                i = 1 - i
                            }
                            inspect = Some((c, i));
                        }
                        hit.on_hover_text(tip);
                    }
                }
            });
        });
        if save_report {
            self.save_report(ui.ctx());
        }
        if let Some((ch, i)) = inspect {
            self.inspect(ch, i, None)
        }
    }
}

#[cfg(all(test, windows))]
impl Catalog {
    pub(super) fn stress_search(&mut self, value: &str) {
        self.query = value.to_owned();
        self.reset = true;
    }
    pub(super) fn stress_ready(&self, fs: &[Typeface; 2]) -> bool {
        let Some(diff) = &self.diff else { return false };
        assert_eq!(diff.len(), self.chars.len());
        assert!(
            diff.iter()
                .all(|d| d.a == fs[0].map.get(&d.ch).copied()
                    && d.b == fs[1].map.get(&d.ch).copied())
        );
        true
    }
}

impl Studio {
    fn save_report(&mut self, ctx: &Context) {
        let Some(rows) = self.comparison.diff.as_ref() else {
            return;
        };
        let Some(mut path) = rfd::FileDialog::new()
            .set_title("Save Changes report and text summary")
            .set_file_name("LAMINA_changes.json")
            .add_filter("JSON", &["json"])
            .save_file()
        else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension("json");
        }
        if !path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("json"))
        {
            self.notify(ctx, "Choose a .json file");
            return;
        }
        let txt = path.with_extension("txt");
        if (txt.exists() || path.exists())
            && rfd::MessageDialog::new()
                .set_title("Replace report files?")
                .set_description(format!(
                    "Save over existing files?\n{}\n{}",
                    path.display(),
                    txt.display()
                ))
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                != rfd::MessageDialogResult::Yes
        {
            return;
        }
        let rows = rows.clone();
        let fs = self.fonts.clone();
        let styles = self.styles.clone();
        let sample = self.sample.clone();
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.save = Some(rx);
        std::thread::spawn(move || {
            let write = || -> std::io::Result<()> {
                use std::io::Write;
                let dir = path.parent().unwrap();
                let mut json = tempfile::NamedTempFile::new_in(dir)?;
                let mut text = tempfile::NamedTempFile::new_in(dir)?;
                serde_json::to_writer_pretty(
                    &mut json,
                    &lamina::report(&fs, &styles, &sample, Some(&rows), false),
                )?;
                text.write_all(lamina::summary(&fs, &rows).as_bytes())?;
                json.persist(&path)?;
                text.persist(&txt)?;
                Ok(())
            };
            let _ = tx.send(
                write()
                    .map(|_| "Saved JSON report and text summary".into())
                    .map_err(|e| e.to_string()),
            );
            ctx.request_repaint();
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cached_search_preserves_case_whitespace_and_filter_changes() {
        let fonts =
            [lamina::SANS, lamina::MONO].map(|data| Typeface::parse(data.into(), 0).unwrap());
        let mut grid = Catalog::default();
        grid.load(&Context::default(), &fonts, false);
        grid.filter_grid(&fonts, false);
        assert_eq!(grid.visible.len(), grid.chars.len());
        for (query, letter) in [
            ("İ", 'İ'),
            ("A", 'A'),
            (" ", ' '),
            ("U+0041", 'A'),
            ("u+0061", 'a'),
        ] {
            grid.query = query.into();
            grid.reset = true;
            grid.filter_grid(&fonts, false);
            assert_eq!(grid.visible.len(), 1, "{query:?}");
            assert_eq!(grid.chars[grid.visible[0]], letter);
        }
        grid.query = "BASIC LATIN".into();
        grid.reset = true;
        grid.filter = 1;
        grid.filter_grid(&fonts, false);
        assert!(grid.visible.len() > 80);
        assert!(grid.visible.iter().all(|&i| grid.chars[i].is_ascii()
            && fonts.iter().all(|f| f.map.contains_key(&grid.chars[i]))));
        grid.diff = lamina::compare(&fonts[0], &fonts[1], |_, _| true);
        grid.changes = 1;
        grid.filter_grid(&fonts, true);
        assert!(
            grid.visible
                .iter()
                .all(|&i| grid.diff.as_ref().unwrap()[i].change == Change::Added)
        );
        grid.filter_grid(&fonts, false);
        assert!(grid.visible.len() > 80);
        grid.clear();
        assert!(grid.visible.is_empty());
    }
}
