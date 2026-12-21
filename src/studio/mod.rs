#[cfg(windows)]
use ferrugo_chrome::chrome;
mod inspector;
mod picker;
mod repertoire;
mod session;
mod stage;
pub use session::Startup;
#[cfg(test)]
mod tests;
mod theme;
use eframe::egui::*;
use lamina::{Features, Font as Typeface, Run};
use std::{
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};
use theme::*;
fn initial_sample() -> String {
    "Affinity".into()
}
fn initial_letter() -> String {
    "g".into()
}
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
enum Page {
    #[default]
    Compare,
    Anatomy,
    Coverage,
    Changes,
}
pub struct Studio {
    #[cfg(windows)]
    chrome: chrome::Chrome,
    fonts: [Typeface; 2],
    styles: [Features; 2],
    session: session::Store,
    chooser: picker::Picker,
    comparison: repertoire::Catalog,
    page: Page,
    previous: Page,
    sample: String,
    letter: String,
    glyph: Option<(usize, u16)>,
    side: usize,
    stage: stage::Stage,
    runs: [Run; 2],
    kerning: [f32; 2],
    cache: Option<([Typeface; 2], [Features; 2], String)>,
    toast: Option<(String, Instant)>,
    save: Option<mpsc::Receiver<Result<String, String>>>,
}
impl Studio {
    pub fn new(ctx: &Context) -> Self {
        fonts(ctx);
        let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default()).join("Fonts");
        let mut fonts = [
            Typeface::open(&dir.join("SitkaVF.ttf"), 0)
                .unwrap_or_else(|_| Typeface::parse(lamina::SERIF.into(), 0).unwrap()),
            Typeface::open(&dir.join("SegUIVar.ttf"), 0)
                .unwrap_or_else(|_| Typeface::parse(lamina::SANS.into(), 0).unwrap()),
        ];
        let _ = fonts[0].set_axis("opsz", 25.);
        let _ = fonts[1].set_axis("wght", 580.);
        let sample = initial_sample();
        let styles = [Features::default(), Features::default()];
        let runs = std::array::from_fn(|i| fonts[i].shape(&sample, styles[i].clone()));
        Self {
            #[cfg(windows)]
            chrome: Default::default(),
            fonts,
            styles,
            runs,
            kerning: [0.; 2],
            sample,
            page: Page::Compare,
            previous: Page::Compare,
            letter: initial_letter(),
            glyph: None,
            side: 0,
            stage: Default::default(),
            session: Default::default(),
            chooser: picker::Picker::new(ctx),
            comparison: Default::default(),
            cache: None,
            toast: None,
            save: None,
        }
    }
    fn notify(&mut self, ctx: &Context, s: impl Into<String>) {
        self.toast = Some((s.into(), Instant::now()));
        ctx.request_repaint_after(Duration::from_secs(5));
    }
    fn refresh(&mut self) {
        if self.cache.as_ref().is_some_and(|(fs, st, text)| {
            *st == self.styles
                && text == &self.sample
                && (0..2).all(|i| self.fonts[i].same_instance(&fs[i]))
        }) {
            return;
        }
        self.runs =
            std::array::from_fn(|i| self.fonts[i].shape(&self.sample, self.styles[i].clone()));
        self.kerning = std::array::from_fn(|i| {
            if self.styles[i].kern {
                self.runs[i].advance
                    - self.fonts[i]
                        .shape(
                            &self.sample,
                            Features {
                                kern: false,
                                ..self.styles[i].clone()
                            },
                        )
                        .advance
            } else {
                0.
            }
        });
        self.cache = Some((self.fonts.clone(), self.styles.clone(), self.sample.clone()));
        self.stage.invalidate();
    }
    fn navigate(&mut self, next: Page) {
        if next != self.page {
            self.previous = self.page;
            self.page = next;
            self.stage.fit();
            self.stage.invalidate();
        }
    }
    fn inspect(&mut self, c: char, side: usize, gid: Option<u16>) {
        self.letter = match gid {
            Some(g) if self.fonts[side].map.get(&c) != Some(&g) => self.fonts[side]
                .map
                .iter()
                .find(|(_, id)| **id == g)
                .map_or_else(String::new, |(k, _)| k.to_string()),
            _ => c.to_string(),
        };
        self.side = side;
        self.glyph = gid.map(|g| (side, g));
        self.navigate(Page::Anatomy);
        self.stage.invalidate();
    }
    fn current(&self) -> char {
        self.letter.chars().next().unwrap_or(' ')
    }
    fn glyph_run(&self, i: usize) -> Run {
        if let Some((slot, g)) = self.glyph
            && i == slot
        {
            self.fonts[i].glyph(g)
        } else if self.letter.is_empty() {
            Run::new(self.fonts[i].info.upem)
        } else {
            self.fonts[i].character(self.current())
        }
    }
    fn replace(&mut self, i: usize, f: Typeface) {
        self.session.replaced(i);
        self.chooser.cancel_read(i);
        self.fonts[i] = f;
        self.glyph = None;
        self.stage.fit();
        self.comparison.clear();
    }
    fn swap(&mut self) {
        self.session.swap();
        self.chooser.swap();
        self.fonts.swap(0, 1);
        self.styles.swap(0, 1);
        self.side = 1 - self.side;
        if let Some((i, _)) = &mut self.glyph {
            *i = 1 - *i
        }
        self.comparison.clear();
    }
    fn browse_specimen(&mut self, ctx: &Context) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Open a LAMINA specimen")
            .add_filter("Specimen", &["png", "svg"])
            .pick_file()
        {
            self.open_specimen(ctx, &path);
        }
    }
    fn export(&mut self, ctx: &Context, ext: &str) {
        if self.save.is_some() {
            return;
        }
        let Some(mut dest) = rfd::FileDialog::new()
            .set_title("Save a paired specimen")
            .add_filter("Specimen", &[ext])
            .set_file_name(format!("LAMINA_specimen.{ext}"))
            .save_file()
        else {
            return;
        };
        if dest.extension().is_none() {
            dest.set_extension(ext);
        }
        let svg = match dest
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase()
            .as_str()
        {
            "svg" => true,
            "png" => false,
            _ => {
                self.notify(ctx, "Choose .svg or .png for the specimen");
                return;
            }
        };
        let fs = self.fonts.clone();
        let styles = self.styles.clone();
        let sample = self.sample.clone();
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.save = Some(rx);
        std::thread::spawn(move || {
            let result = (|| {
                use std::io::Write;
                let data = lamina::specimen([&fs[0], &fs[1]], styles, &sample, svg)?;
                let mut tmp =
                    tempfile::NamedTempFile::new_in(dest.parent().ok_or("No output folder")?)
                        .map_err(|e| e.to_string())?;
                tmp.write_all(&data).map_err(|e| e.to_string())?;
                tmp.persist(&dest).map_err(|e| e.to_string())?;
                Ok(format!("Specimen saved  ·  {}", dest.display()))
            })();
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    fn header(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter();
        p.rect_filled(r, 0., PANEL);
        let mid = r.top() + 32.;
        text(
            ui,
            pos2(r.left() + 24., mid - 7.),
            Align2::LEFT_CENTER,
            "LAMINA",
            title(28.),
            LIGHT,
        );
        text(
            ui,
            pos2(r.left() + 25., mid + 14.),
            Align2::LEFT_CENTER,
            "ILLUMINATOR  ·  TYPE STUDIO",
            title(10.5),
            DIM,
        );
        let open = box_at(r.right() - 265., mid - 17., 79., 34.);
        if pill(ui, open, "open_specimen", "Open…", false)
            .on_hover_text("Reopen a PNG or SVG specimen  ·  Ctrl+Shift+O")
            .clicked()
        {
            self.browse_specimen(ui.ctx());
        }
        let mut x = r.center().x - 202.;
        for (page, name, w) in [
            (Page::Compare, "Compare", 100.),
            (Page::Anatomy, "Anatomy", 100.),
            (Page::Coverage, "Coverage", 104.),
            (Page::Changes, "Changes", 100.),
        ] {
            let tab = box_at(x, mid - 17., w, 34.);
            if pill(ui, tab, ("page", name), name, self.page == page).clicked() {
                self.navigate(page)
            }
            x += w;
        }
        let export = box_at(r.right() - 180., mid - 17., 158., 34.);
        let res =
            click(ui, export, "export").on_hover_text("Export both fonts as SVG or PNG  ·  Ctrl+S");
        ferrugo_chrome::primary(
            ui,
            export,
            res.hovered(),
            ACTIVE,
            Color32::from_rgb(247, 213, 174),
            5.,
        );
        text(
            ui,
            export.center(),
            Align2::CENTER_CENTER,
            if self.save.is_some() {
                "Exporting…"
            } else {
                "Export specimen"
            },
            body(14.),
            STAGE,
        );
        Popup::menu(&res).align(RectAlign::BOTTOM_END).show(|ui| {
            ui.set_min_width(196.);
            for (ext, label) in [
                ("svg", "SVG    Vector outlines"),
                ("png", "PNG   1800 × 2400 px"),
            ] {
                if ui.button(label).clicked() {
                    ui.close();
                    self.export(ui.ctx(), ext)
                }
            }
        });
        let y = r.top() + 66.;
        let w = (r.width() - 44. - 54.) / 2.;
        for i in 0..2 {
            let rect = box_at(r.left() + 22. + i as f32 * (w + 54.), y, w, 54.);
            let res = click(ui, rect, ("picker", i));
            let p = ui.painter();
            p.rect_filled(rect, 6., SURFACE);
            if res.hovered() {
                border(ui, rect, ACC[i]);
            }
            let f = &self.fonts[i];
            let badge = rect.left_center() + vec2(28., 0.);
            p.circle_filled(badge, 15., if i == 0 { BLUE } else { GOLD });
            text(
                ui,
                badge,
                Align2::CENTER_CENTER,
                LETTER[i],
                mono(15.),
                if i == 0 { LIGHT } else { INK },
            );
            let label_width = rect.width() - 100.;
            fit(
                ui,
                box_at(rect.left() + 56., rect.top() + 6., label_width, 23.),
                &f.info.name,
                body(17.),
                LIGHT,
            );
            let s = if f.info.axes.is_empty() {
                "Static".into()
            } else {
                format!(
                    "Variable  ·  {} {}",
                    f.info.axes.len(),
                    if f.info.axes.len() == 1 {
                        "axis"
                    } else {
                        "axes"
                    }
                )
            };
            fit(
                ui,
                box_at(rect.left() + 56., rect.top() + 29., label_width, 19.),
                &format!("{s}    /    {} glyphs", f.info.glyphs),
                body(12.),
                DIM,
            );
            let pt = rect.right_center() - vec2(22., 0.);
            p.add(Shape::line(
                vec![pt - vec2(5., 2.), pt + vec2(0., 3.), pt + vec2(5., -2.)],
                (1.5, DIM),
            ));
            if res.clicked() {
                self.chooser.open(i)
            }
            res.on_hover_text(format!(
                "Choose font {}  ·  Ctrl+{}\n{}",
                LETTER[i],
                i + 1,
                f.path
                    .as_ref()
                    .map_or_else(|| "Bundled font".into(), |p| p.display().to_string())
            ));
        }
        let swap = box_at(r.center().x - 19., y + 8., 38., 38.);
        let res = click(ui, swap, "swap").on_hover_text("Swap A and B");
        if res.hovered() {
            ui.painter().rect_filled(swap, 5., SURFACE);
        }
        let c = swap.center();
        for s in [-1., 1.] {
            ui.painter().add(Shape::line(
                vec![
                    c + vec2(-9. * s, -3. * s),
                    c + vec2(9. * s, -3. * s),
                    c + vec2(5. * s, -7. * s),
                ],
                (1.5, LIGHT),
            ));
        }
        if res.clicked() {
            self.swap()
        }
    }
    fn frame(&mut self, ctx: &Context) {
        if let Some(rx) = &self.save {
            match rx.try_recv() {
                Ok(r) => {
                    self.save = None;
                    self.notify(ctx, r.unwrap_or_else(|e| e))
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.save = None;
                    self.notify(ctx, "Export interrupted")
                }
                _ => {
                    if ctx.input(|i| i.viewport().close_requested()) {
                        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                    }
                }
            }
        }
        if self.chooser.slot.is_none() && !Popup::is_any_open(ctx) {
            let key = |k| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, k));
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::O)) {
                self.browse_specimen(ctx);
            }
            if key(Key::S) {
                self.export(ctx, "svg")
            }
            if key(Key::Num1) || key(Key::O) {
                self.chooser.open(0)
            }
            if key(Key::Num2) {
                self.chooser.open(1)
            }
            if !ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::Escape)) {
                if self.page == Page::Anatomy {
                    self.navigate(self.previous)
                } else {
                    self.navigate(Page::Compare)
                }
            }
        }
        self.dropped(ctx);
        self.refresh();
        #[cfg(windows)]
        if self
            .chrome
            .show(ctx, self.save.is_some(), self.page == Page::Compare, FRAME)
        {
            self.notify(ctx, "Finishing your specimen…")
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(PANEL))
            .show(ctx, |ui| {
                let r = ui.max_rect();
                self.header(ui, box_at(r.left(), r.top(), r.width(), 132.));
                let mut main = r.shrink2(vec2(22., 16.));
                main.min.y = r.top() + 134.;
                if matches!(self.page, Page::Compare | Page::Anatomy) {
                    let width = (r.width() * 0.248).clamp(264., 334.);
                    let rail = Rect::from_min_max(
                        pos2(main.right() - width, main.top()),
                        main.right_bottom(),
                    );
                    main.max.x = rail.left() - 16.;
                    self.inspector(ui, rail);
                    self.refresh();
                    self.artboard(ui, main);
                } else {
                    self.repertoire(ui, main)
                }
                if let Some(s) = ferrugo_chrome::notice(&self.toast) {
                    let r = Rect::from_center_size(
                        pos2(r.center().x, r.bottom() - 40.),
                        vec2(r.width().min(670.) - 40., 44.),
                    );
                    ui.painter().rect_filled(r, 6., STAGE);
                    border(ui, r, LINE);
                    fit(ui, r.shrink2(vec2(15., 0.)), s, body(14.), LIGHT)
                }
                if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
                    ui.painter()
                        .rect_filled(r, 0., Color32::from_black_alpha(193));
                    if ctx.input(|i|matches!(i.raw.hovered_files.as_slice(),[f] if f.path.as_deref().is_some_and(picker::is_specimen))){
                        text(ui,r.center(),Align2::CENTER_CENTER,"Reopen specimen",title(26.),LIGHT);
                        return;
                    }
                    if ctx.input(|i| {
                        i.raw.hovered_files.len() > 2
                            || i.raw
                                .hovered_files
                                .iter()
                                .any(|f| f.path.as_ref().is_some_and(|p| p.is_dir()))
                    }) {
                        text(
                            ui,
                            r.center(),
                            Align2::CENTER_CENTER,
                            "Add to my library",
                            title(26.),
                            LIGHT,
                        );
                        return;
                    }
                    for (i, delta) in [-1., 1.].into_iter().enumerate() {
                        let pt = r.center() + vec2(r.width() * 0.25 * delta, 0.);
                        border(
                            ui,
                            Rect::from_center_size(
                                pt,
                                vec2(r.width() / 2. - 40., r.height() - 40.),
                            ),
                            ACC[i],
                        );
                        text(
                            ui,
                            pt,
                            Align2::CENTER_CENTER,
                            format!("Drop font {}", LETTER[i]),
                            title(26.),
                            ACC[i],
                        );
                    }
                }
            });
        self.picker(ctx);
        self.checkpoint(ctx);
    }
}
impl eframe::App for Studio {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        #[cfg(windows)]
        self.chrome.attach(ctx, _frame, FRAME.line);
        self.frame(ctx);
    }
}
