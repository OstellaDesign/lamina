use super::*;
use std::{
    collections::HashSet,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
#[derive(Clone)]
struct Source {
    path: Option<PathBuf>,
    index: u32,
    name: String,
    sample: Option<std::sync::Arc<Run>>,
    texture: std::sync::Arc<std::sync::OnceLock<TextureHandle>>,
}
impl Source {
    fn preview(&self, ui: &Ui, r: Rect) {
        let Some(run) = &self.sample else { return };
        let Some([l, b, right, t]) = run.bounds else {
            return;
        };
        let tex = self.texture.get_or_init(|| {
            let s = (104. / (right - l).max(1.)).min(54. / (t - b).max(1.));
            let origin = [56. - (right + l) * 0.5 * s, 30. + (t + b) * 0.5 * s];
            let data = lamina::raster(run, [112, 60], origin, s * run.upem);
            ui.ctx().load_texture(
                "face",
                ColorImage::from_rgba_premultiplied([112, 60], &data),
                TextureOptions::LINEAR,
            )
        });
        ui.painter().image(tex.id(), r, UV, LIGHT);
    }
    fn read(&self) -> Result<Typeface, String> {
        if let Some(p) = &self.path {
            return Typeface::open(p, self.index);
        }
        Typeface::parse(
            [lamina::SANS, lamina::SERIF, lamina::MONO][self.index as usize].into(),
            0,
        )
    }
}
fn list_file(path: &Path) -> Vec<Source> {
    if !supported(path) {
        return vec![];
    }
    let Ok(data) = lamina::read_font(path) else {
        return vec![];
    };
    lamina::faces(&data)
        .into_iter()
        .map(|(index, name)| Source {
            path: Some(path.to_owned()),
            sample: lamina::monogram(&data, index).map(std::sync::Arc::new),
            texture: Default::default(),
            index,
            name,
        })
        .collect()
}
#[derive(Default)]
struct Library {
    faces: Vec<Source>,
    skipped: usize,
}

fn supported(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "ttf" | "otf" | "ttc" | "otc"
    )
}

fn scan(mut paths: Vec<PathBuf>, cancel: &AtomicBool) -> Library {
    let mut found = Library::default();
    let mut visited = HashSet::new();
    while let Some(path) = paths.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(meta) = path.symlink_metadata() else {
            found.skipped += 1;
            continue;
        };
        if meta.is_symlink() {
            continue;
        }
        #[cfg(windows)]
        if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 {
            // Never descend into junctions or other reparse points.
            continue;
        }
        if meta.is_dir() {
            if !visited.insert(path.clone()) {
                continue;
            }
            match std::fs::read_dir(&path) {
                Ok(entries) => {
                    for item in entries {
                        if cancel.load(Ordering::Relaxed) {
                            return found;
                        }
                        match item {
                            Ok(e) => paths.push(e.path()),
                            Err(_) => found.skipped += 1,
                        }
                    }
                }
                Err(_) => found.skipped += 1,
            }
        } else if meta.is_file() && supported(&path) && visited.insert(path.clone()) {
            let items = list_file(&path);
            if items.is_empty() {
                found.skipped += 1;
            }
            found.faces.extend(items);
        }
    }
    found
        .faces
        .sort_by_cached_key(|s| (s.name.to_lowercase(), s.path.clone(), s.index));
    found
}

struct Import {
    rx: mpsc::Receiver<Library>,
    cancel: Arc<AtomicBool>,
}

impl Drop for Import {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn system() -> Vec<Source> {
    let mut dirs = vec![];
    if let Some(root) = std::env::var_os("WINDIR") {
        dirs.push(PathBuf::from(root).join("Fonts"))
    }
    if let Some(root) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(root).join("Microsoft/Windows/Fonts"))
    }
    let mut files = vec![];
    for d in dirs {
        if let Ok(entries) = std::fs::read_dir(d) {
            for f in entries.flatten() {
                files.extend(list_file(&f.path()))
            }
        }
    }
    files.sort_by_cached_key(|s| s.name.to_lowercase());
    files
}
struct Loaded {
    path: PathBuf,
    items: Vec<Source>,
    face: Result<Option<Typeface>, String>,
}
struct ReadJob {
    rx: mpsc::Receiver<Loaded>,
    alive: Arc<()>,
}
fn large(path: &Path) -> bool {
    path.metadata().is_ok_and(|m| m.len() >= 4 * 1024 * 1024)
}
type Restored = (lamina::Specimen, [Typeface; 2]);

pub(super) fn is_specimen(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("svg") || s.eq_ignore_ascii_case("png"))
}

fn restore_pair(
    recipe: lamina::Specimen,
    current: [Typeface; 2],
    sources: Vec<Source>,
) -> Result<Restored, String> {
    let mut fonts = current.clone();
    for (i, face) in recipe.pair.iter().enumerate() {
        // The file name is a hint, never a path. Check the bytes even for
        // two revisions with identical face names, and allow renamed files.
        let mut found = current.iter().find(|f| face.matches(f)).cloned();
        if found.is_none() {
            let mut matches: Vec<_> = sources
                .iter()
                .filter(|s| {
                    s.name == face.name && s.path.as_ref().map_or(0, |_| s.index) == face.index
                })
                .collect();
            matches.sort_by_key(|s| {
                s.path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .and_then(|s| s.to_str())
                    != face.file.as_deref()
            });
            found = matches
                .into_iter()
                .filter_map(|s| s.read().ok())
                .find(|f| face.matches(f));
        }
        let Some(mut f) = found else {
            return Err(format!(
                "{} · Add {} to your library and reopen the specimen",
                LETTER[i],
                face.file.as_deref().unwrap_or(&face.name)
            ));
        };
        for (tag, value) in &face.axes {
            f.set_axis(tag, *value)?;
        }
        fonts[i] = f;
    }
    Ok((recipe, fonts))
}
enum Reopen {
    Waiting(Box<lamina::Specimen>),
    Reading(mpsc::Receiver<Result<Restored, String>>),
}
impl Studio {
    pub(super) fn open_specimen(&mut self, ctx: &Context, path: &Path) {
        self.chooser.slot = None;
        self.chooser.reopen = None;
        match std::fs::File::open(path)
            .map_err(|e| e.to_string())
            .and_then(lamina::Specimen::read)
        {
            Ok(state) => {
                self.chooser.pending = Default::default();
                self.chooser.reopen = Some(Reopen::Waiting(Box::new(state)));
                self.notify(ctx, "Finding specimen fonts…");
                ctx.request_repaint();
            }
            Err(e) => self.notify(ctx, e),
        }
    }
    fn poll_specimen(&mut self, ctx: &Context) {
        let Some(task) = self.chooser.reopen.take() else {
            return;
        };
        self.chooser.reopen = match task {
            Reopen::Waiting(state) => {
                if self.chooser.rx.is_some() || self.chooser.job.is_some() {
                    ctx.request_repaint_after(Duration::from_millis(80));
                    self.chooser.reopen = Some(Reopen::Waiting(state));
                    return;
                }
                let sources = self
                    .chooser
                    .list
                    .iter()
                    .filter(|s| state.pair.iter().any(|face| face.name == s.name))
                    .cloned()
                    .collect();
                let current = self.fonts.clone();
                let (tx, rx) = mpsc::channel();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(restore_pair(*state, current, sources));
                    ctx.request_repaint();
                });
                Some(Reopen::Reading(rx))
            }
            Reopen::Reading(rx) => match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => Some(Reopen::Reading(rx)),
                Err(_) => {
                    self.notify(ctx, "Specimen load interrupted");
                    None
                }
                Ok(Err(e)) => {
                    self.notify(ctx, e);
                    None
                }
                Ok(Ok((state, fonts))) => {
                    for (i, font) in fonts.into_iter().enumerate() {
                        self.replace(i, font);
                    }
                    self.styles = state.pair.map(|s| s.features);
                    self.sample = state.sample;
                    self.stage = Default::default();
                    self.navigate(Page::Compare);
                    self.refresh();
                    self.notify(ctx, "Specimen restored");
                    ctx.request_repaint();
                    None
                }
            },
        }
    }
}
pub(super) struct Picker {
    reopen: Option<Reopen>,
    pending: [Option<ReadJob>; 2],
    pub slot: Option<usize>,
    list: Vec<Source>,
    rx: Option<mpsc::Receiver<Vec<Source>>>,
    query: String,
    focus: bool,
    collection: Option<PathBuf>,
    err: String,
    local: bool,
    job: Option<Import>,
    imported: HashSet<PathBuf>,
    pub folders: Vec<PathBuf>,
}
impl Picker {
    pub fn new(ctx: &Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(system());
            ctx.request_repaint();
        });
        let list = [lamina::SANS, lamina::SERIF, lamina::MONO]
            .into_iter()
            .enumerate()
            .map(|(i, b)| Source {
                path: None,
                index: i as u32,
                name: lamina::faces(b)[0].1.clone(),
                sample: lamina::monogram(b, 0).map(std::sync::Arc::new),
                texture: Default::default(),
            })
            .collect();
        Self {
            reopen: None,
            pending: Default::default(),
            slot: None,
            list,
            rx: Some(rx),
            query: String::new(),
            focus: false,
            collection: None,
            err: String::new(),
            local: false,
            job: None,
            imported: HashSet::new(),
            folders: vec![],
        }
    }
    pub fn cancel_read(&mut self, i: usize) {
        self.reopen = None;
        self.pending[i] = None;
    }
    pub fn swap(&mut self) {
        self.reopen = None;
        self.pending.swap(0, 1);
    }
    fn read_large(
        &mut self,
        ctx: &Context,
        i: usize,
        path: PathBuf,
        index: Option<u32>,
        choose: bool,
    ) {
        // Limit outstanding file buffers even if several heavy drops arrive in a burst.
        static GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let (tx, rx) = mpsc::channel();
        let job = ReadJob {
            rx,
            alive: Arc::new(()),
        };
        let alive = Arc::downgrade(&job.alive);
        self.pending[i] = Some(job);
        self.slot = None;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _permit = GATE.lock().unwrap_or_else(|e| e.into_inner());
            if alive.strong_count() == 0 {
                return;
            }
            let items = if index.is_none() {
                list_file(&path)
            } else {
                vec![]
            };
            let face = if choose && items.len() > 1 {
                Ok(None)
            } else {
                Typeface::open(&path, index.unwrap_or(0)).map(Some)
            };
            let _ = tx.send(Loaded { path, items, face });
            ctx.request_repaint();
        });
    }
    pub fn open(&mut self, i: usize) {
        self.reopen = None;
        self.cancel_read(i);
        self.slot = Some(i);
        self.query.clear();
        self.focus = true;
        self.collection = None;
        self.err.clear();
    }
    fn import(&mut self, ctx: &Context, slot: usize, paths: Vec<PathBuf>) {
        self.open(slot);
        self.local = true;
        for path in &paths {
            if path.is_dir() && !self.folders.contains(path) {
                self.folders.push(path.clone());
            }
        }
        self.enqueue(ctx, paths);
    }
    pub fn restore(&mut self, ctx: &Context, folders: Vec<PathBuf>) {
        if folders.is_empty() {
            return;
        }
        self.folders = folders.clone();
        self.enqueue(ctx, folders);
    }
    fn enqueue(&mut self, ctx: &Context, paths: Vec<PathBuf>) {
        self.stop();
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.job = Some(Import {
            rx,
            cancel: cancel.clone(),
        });
        std::thread::spawn(move || {
            let _ = tx.send(scan(paths, &cancel));
            ctx.request_repaint();
        });
    }

    fn stop(&mut self) {
        self.job = None;
    }

    fn poll(&mut self) {
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(files) => {
                    self.merge(files, false);
                    self.rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.rx = None,
                _ => {}
            }
        }
        let Some(job) = &self.job else { return };
        match job.rx.try_recv() {
            Ok(batch) => {
                self.stop();
                if batch.faces.is_empty() {
                    self.local = !self.imported.is_empty();
                    self.err = "No readable fonts found in this selection.".into();
                } else {
                    if batch.skipped > 0 {
                        self.err = format!(
                            "{} faces read · Skipped {}",
                            batch.faces.len(),
                            batch.skipped
                        );
                    }
                    self.merge(batch.faces, true);
                }
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.stop();
                self.local = !self.imported.is_empty();
                self.err = "Unable to finish reading the font library.".into();
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }

    fn merge(&mut self, faces: Vec<Source>, imported: bool) {
        if imported {
            let paths: HashSet<_> = faces.iter().filter_map(|f| f.path.clone()).collect();
            self.list
                .retain(|s| !s.path.as_ref().is_some_and(|path| paths.contains(path)));
            self.imported.extend(paths);
            self.list.splice(0..0, faces);
        } else {
            let known: HashSet<_> = self.list.iter().filter_map(|s| s.path.clone()).collect();
            self.list.extend(
                faces
                    .into_iter()
                    .filter(|s| !s.path.as_ref().is_some_and(|v| known.contains(v))),
            );
        }
    }
    fn add(&mut self, path: &Path) -> Vec<Source> {
        let items = list_file(path);
        if !items.is_empty() {
            self.local = false;
            self.list.retain(|s| s.path.as_deref() != Some(path));
            self.list.splice(0..0, items.iter().cloned());
        }
        items
    }
}
impl Studio {
    pub(super) fn dropped(&mut self, ctx: &Context) {
        let paths: Vec<_> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if paths.is_empty() {
            return;
        }
        self.chooser.reopen = None;
        if let [path] = paths.as_slice()
            && is_specimen(path)
            && !path.is_dir()
        {
            self.open_specimen(ctx, path);
            return;
        }
        let slot = if paths.len() == 2 {
            0
        } else {
            self.chooser.slot.unwrap_or_else(|| {
                usize::from(ctx.input(|i| {
                    i.pointer
                        .latest_pos()
                        .is_some_and(|p| p.x > i.screen_rect().center().x)
                }))
            })
        };
        if paths.len() > 2 || paths.iter().any(|p| p.is_dir()) {
            self.chooser
                .import(ctx, self.chooser.slot.unwrap_or(0), paths);
            return;
        }
        self.chooser.slot = None;
        for (n, path) in paths.iter().enumerate() {
            if large(path) {
                self.chooser
                    .read_large(ctx, slot + n, path.clone(), None, paths.len() == 1);
                continue;
            }
            let items = self.chooser.add(path);
            if paths.len() == 1 && items.len() > 1 {
                self.chooser.open(slot);
                self.chooser.collection = Some(path.clone());
                return;
            }
            match Typeface::open(path, 0) {
                Ok(f) => {
                    self.replace(slot + n, f);
                    if items.len() > 1 {
                        self.notify(
                            ctx,
                            "Opened face 1. Select another face from the font menu.",
                        )
                    }
                }
                Err(e) => self.notify(ctx, e),
            }
        }
    }
    pub(super) fn picker(&mut self, ctx: &Context) {
        for i in 0..2 {
            let Some(job) = self.chooser.pending[i].as_ref() else {
                continue;
            };
            let result = job.rx.try_recv();
            if matches!(result, Err(mpsc::TryRecvError::Empty)) {
                ctx.request_repaint_after(Duration::from_millis(80));
                continue;
            }
            self.chooser.cancel_read(i);
            let Ok(result) = result else {
                self.notify(ctx, "Font load interrupted");
                continue;
            };
            if !result.items.is_empty() {
                self.chooser
                    .list
                    .retain(|s| s.path.as_ref() != Some(&result.path));
                self.chooser.list.splice(0..0, result.items);
            }
            match result.face {
                Ok(Some(face)) => self.replace(i, face),
                Ok(None) => {
                    self.chooser.open(i);
                    self.chooser.local = false;
                    self.chooser.collection = Some(result.path);
                }
                Err(e) => self.notify(ctx, e),
            }
        }
        self.chooser.poll();
        self.poll_specimen(ctx);
        let p = &mut self.chooser;
        let Some(slot) = p.slot else { return };
        let mut chosen = None;
        let mut file = false;
        let mut same = false;
        let mut folder = false;
        let mut close = false;
        let modal = Modal::new(Id::new("choose"))
            .frame(Frame::popup(&ctx.style()).fill(PANEL).inner_margin(18))
            .show(ctx, |ui| {
                ui.set_width(548.);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Font {}", LETTER[slot]))
                            .font(title(20.))
                            .color(ACC[slot]),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close = ui.button("Cancel").clicked();
                        same = ui.button(format!("Same as {}", LETTER[1 - slot])).clicked();
                        file = ui.button("Open files…").clicked();
                        folder = ui
                            .button("Add folder…")
                            .on_hover_text(
                                "Remember this folder and rescan on startup. Files stay in place.",
                            )
                            .clicked();
                    });
                });
                let input = field(ui, &mut p.query, "Search fonts by name or file…");
                if input.changed() {
                    p.err.clear();
                }
                if p.focus {
                    input.request_focus()
                }
                if p.collection.is_some() && ui.button("Show all fonts").clicked() {
                    p.collection = None;
                    p.focus = true
                }
                if p.collection.is_none()
                    && (!p.imported.is_empty() || p.job.is_some() || !p.folders.is_empty())
                {
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_value(&mut p.local, false, "All fonts")
                            .clicked()
                            | ui.selectable_value(&mut p.local, true, "My library")
                                .clicked()
                        {
                            p.focus = true;
                            p.err.clear();
                        }
                        if !p.folders.is_empty()
                            && ui
                                .button("Forget folders")
                                .on_hover_text(
                                    "Stop scanning these folders at startup. Files stay in place.",
                                )
                                .clicked()
                        {
                            p.folders.clear();
                        }
                        if p.job.is_some() && ui.button("Stop scan").clicked() {
                            p.stop();
                            p.local = !p.imported.is_empty();
                        }
                    });
                }
                let query = p.query.to_lowercase();
                let matches: Vec<_> = p
                    .list
                    .iter()
                    .filter(|s| {
                        !p.local
                            || s.path
                                .as_ref()
                                .is_some_and(|path| p.imported.contains(path))
                    })
                    .filter(|s| p.collection.is_none() || p.collection == s.path)
                    .filter(|s| {
                        query.is_empty()
                            || s.name.to_lowercase().contains(&query)
                            || s.path.as_ref().is_some_and(|path| {
                                path.file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .to_lowercase()
                                    .contains(&query)
                            })
                    })
                    .collect();
                ui.label(
                    RichText::new(if !p.err.is_empty() {
                        p.err.clone()
                    } else if p.job.is_some() {
                        "Reading your fonts locally…".into()
                    } else if p.local {
                        format!(
                            "{} {}  ·  Available for this session",
                            matches.len(),
                            if matches.len() == 1 { "face" } else { "faces" }
                        )
                    } else if p.rx.is_some() {
                        "Reading installed fonts…".into()
                    } else {
                        format!(
                            "{} {}    /    TTF, OTF, TTC and OTC",
                            matches.len(),
                            if matches.len() == 1 { "face" } else { "faces" }
                        )
                    })
                    .color(DIM)
                    .size(13.),
                );
                if input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    chosen = matches.first().map(|s| (*s).clone());
                }
                let mut list = ScrollArea::vertical()
                    .id_salt("library")
                    .max_height(320.)
                    .auto_shrink([false, false]);
                if p.focus || input.changed() {
                    list = list.vertical_scroll_offset(0.);
                    p.focus = false;
                }
                ui.spacing_mut().item_spacing.y = 2.;
                list.show_rows(ui, 38., matches.len(), |ui, range| {
                    for idx in range {
                        let source = matches[idx];
                        let (r, res) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::click());
                        if res.hovered() {
                            ui.painter().rect_filled(r, 4., SURFACE);
                        }
                        if res.clicked() {
                            chosen = Some(source.clone())
                        }
                        let mut left = r.shrink2(vec2(6., 0.));
                        source.preview(
                            ui,
                            Rect::from_center_size(r.left_center() + vec2(32., 0.), vec2(56., 30.)),
                        );
                        left.min.x += 66.;
                        left.max.x -= 153.;
                        fit(ui, left, &source.name, body(14.), LIGHT);
                        let right = Rect::from_min_max(
                            left.right_top() + vec2(8., 0.),
                            r.right_bottom() - vec2(10., 0.),
                        );
                        let file = source.path.as_ref().map_or("Bundled".into(), |p| {
                            p.file_name().unwrap_or_default().to_string_lossy()
                        });
                        fit(ui, right, &file, mono(11.), DIM);
                        res.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(
                            source.path.as_ref().map_or_else(
                                || "Included with LAMINA".to_owned(),
                                |v| format!("{}\nFace {}", v.display(), source.index + 1),
                            ),
                        );
                    }
                });
            });
        if same {
            p.slot = None;
            self.replace(slot, self.fonts[1 - slot].clone());
            self.styles[slot] = self.styles[1 - slot].clone();
            return;
        }
        if folder
            && let Some(path) = rfd::FileDialog::new()
                .set_title("Add a font folder and its subfolders")
                .pick_folder()
        {
            p.import(ctx, slot, vec![path]);
            return;
        }
        if file
            && let Some(mut paths) = rfd::FileDialog::new()
                .add_filter("OpenType and TrueType", &["otf", "ttf", "ttc", "otc"])
                .pick_files()
        {
            if paths.len() > 1 {
                p.import(ctx, slot, paths);
                return;
            }
            let Some(path) = paths.pop() else { return };
            if large(&path) {
                p.read_large(ctx, slot, path, None, true);
                return;
            }
            let items = p.add(&path);
            match items.len() {
                0 => p.err = "No readable OpenType face in this file.".into(),
                1 => chosen = items.into_iter().next(),
                _ => {
                    p.open(slot);
                    p.collection = Some(path)
                }
            }
        }
        if close || modal.should_close() {
            p.slot = None
        }
        if let Some(source) = chosen {
            if let Some(path) = &source.path
                && large(path)
            {
                p.read_large(ctx, slot, path.clone(), Some(source.index), false);
                return;
            }
            match source.read() {
                Ok(f) => {
                    p.slot = None;
                    self.replace(slot, f);
                    ctx.request_repaint()
                }
                Err(e) => p.err = e,
            }
        }
    }
}

#[cfg(test)]
mod library_tests {
    use super::*;
    #[test]
    fn folder_drop_includes_descendants_without_replacing_pair() {
        let ctx = Context::default();
        let mut studio = Studio::new(&ctx);
        let before = studio.fonts.clone();
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("Grüße");
        std::fs::create_dir(&sub).unwrap();
        let a = dir.path().join("Inter.TTF");
        let b = sub.join("Cinzel.ttf");
        std::fs::write(&a, lamina::SANS).unwrap();
        std::fs::write(&b, lamina::SERIF).unwrap();
        std::fs::write(sub.join("broken.otf"), b"invalid").unwrap();
        std::fs::write(sub.join("readme.txt"), b"ignore").unwrap();
        let dropped = RawInput {
            dropped_files: vec![DroppedFile {
                path: Some(dir.path().into()),
                ..Default::default()
            }],
            ..Default::default()
        };
        let _ = ctx.run(dropped, |ctx| studio.dropped(ctx));
        let p = &mut studio.chooser;
        let end = Instant::now() + Duration::from_secs(5);
        while p.job.is_some() {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(5));
            p.poll();
        }
        assert!(p.local && p.slot == Some(0) && p.err.contains("Skipped 1"));
        assert_eq!(p.imported.len(), 2);
        let second = scan(
            vec![dir.path().into(), b.clone(), a.clone(), sub],
            &AtomicBool::new(false),
        );
        assert_eq!(second.faces.len(), 2);
        p.merge(second.faces, true);
        let local = p
            .list
            .iter()
            .filter(|s| {
                s.path
                    .as_ref()
                    .is_some_and(|path| p.imported.contains(path))
            })
            .collect::<Vec<_>>();
        assert_eq!(local.len(), 2);
        assert!(local[0].read().unwrap().info.name.contains("Cinzel"));
        assert!(local[1].read().unwrap().info.name.contains("Inter"));
        assert!(
            studio
                .fonts
                .iter()
                .zip(before)
                .all(|(a, b)| a.same_instance(&b))
        );
    }

    #[test]
    fn cancellation_and_empty_directories_leave_fonts_available() {
        let ctx = Context::default();
        let mut p = Picker::new(&ctx);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("big.ttf");
        std::fs::File::create(&file)
            .unwrap()
            .set_len(129 * 1024 * 1024)
            .unwrap();
        assert!(lamina::read_font(&file).is_err());
        assert!(
            scan(vec![dir.path().into()], &AtomicBool::new(true))
                .faces
                .is_empty()
        );
        p.import(&ctx, 1, vec![dir.path().into()]);
        let end = Instant::now() + Duration::from_secs(5);
        while p.job.is_some() {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(5));
            p.poll();
        }
        assert!(!p.local && !p.err.is_empty() && p.list.len() >= 3);
    }

    #[test]
    #[ignore = "creates a temporary library with 4096 font paths"]
    fn stress_folder_rescans_and_cancellation() {
        let ctx = Context::default();
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Æther 字體");
        for n in 0..32 {
            let group = folder.join(format!("Family {n}"));
            std::fs::create_dir_all(&group).unwrap();
            let seed = group.join("original.ttf");
            std::fs::write(&seed, lamina::SERIF).unwrap();
            for m in 1..128 {
                std::fs::hard_link(&seed, group.join(format!("Copy_{m}.ttf"))).unwrap();
            }
            std::fs::write(group.join("bad.otf"), b"incomplete font").unwrap();
        }
        let mut p = Picker::new(&ctx);
        for round in 0..4 {
            p.import(&ctx, 0, vec![folder.clone()]);
            p.stop();
            p.poll();
            assert_eq!(p.imported.len(), if round == 0 { 0 } else { 4096 });
            let start = Instant::now();
            p.import(&ctx, 1, vec![folder.clone(), folder.join("Family 1")]);
            let deadline = start + Duration::from_secs(45);
            while p.job.is_some() {
                assert!(Instant::now() < deadline);
                p.poll();
                std::thread::sleep(Duration::from_millis(5));
            }
            let local = p
                .list
                .iter()
                .filter(|s| {
                    s.path
                        .as_ref()
                        .is_some_and(|path| p.imported.contains(path))
                })
                .count();
            assert_eq!(local, 4096);
            assert_eq!(p.imported.len(), 4096);
            assert!(p.err.contains("Skipped 32"));
            println!("Scan {} in {} ms", round + 1, start.elapsed().as_millis());
        }
    }
}
#[cfg(all(test, windows))]
#[test]
fn large_face_load_and_cancel() {
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap()).join("Fonts");
    let path = dir.join("simsunb.ttf");
    if !path.is_file() {
        return;
    }
    let ctx = Context::default();
    let mut app = Studio::new(&ctx);
    app.chooser.read_large(&ctx, 0, path.clone(), None, true);
    app.chooser.read_large(&ctx, 1, path.clone(), None, true);
    app.chooser.cancel_read(1);
    let start = Instant::now();
    while app.chooser.pending[0].is_some() {
        assert!(start.elapsed() < Duration::from_secs(5));
        let _ = ctx.run(Default::default(), |ctx| app.picker(ctx));
        std::thread::sleep(Duration::from_millis(4));
    }
    assert_eq!(app.fonts[0].path.as_ref(), Some(&path));
    assert_ne!(app.fonts[1].path.as_ref(), Some(&path));
}

#[cfg(test)]
#[test]
fn specimen_drop_restores_a_pair_or_leaves_it_untouched() {
    let ctx = Context::default();
    let dir = tempfile::tempdir().unwrap();
    let mut app = Studio::new(&ctx);
    app.chooser.rx = None;
    let a = Typeface::parse(lamina::MONO.into(), 0).unwrap();
    let mut b = Typeface::parse(lamina::SANS.into(), 0).unwrap();
    if let Some(axis) = b.info.axes.first_mut() {
        axis.value = axis.max;
    }
    let mut style = Features::default();
    style.set("liga", 0).unwrap();
    style.set("tnum", 1).unwrap();
    let drop_file = |app: &mut Studio, path: PathBuf| {
        let input = RawInput {
            dropped_files: vec![DroppedFile {
                path: Some(path),
                ..Default::default()
            }],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.dropped(ctx));
        let start = Instant::now();
        while app.chooser.reopen.is_some() {
            app.poll_specimen(&ctx);
            assert!(start.elapsed() < Duration::from_secs(4));
            std::thread::yield_now();
        }
    };
    for svg in [true, false] {
        let path = dir.path().join(if svg { "proof.svg" } else { "proof.png" });
        let bytes = lamina::specimen(
            [&a, &b],
            [style.clone(), Features::default()],
            "Æther & Co",
            svg,
        )
        .unwrap();
        std::fs::write(&path, bytes).unwrap();
        app.sample = "Other".into();
        drop_file(&mut app, path);
        assert_eq!(app.sample, "Æther & Co");
        assert_eq!(app.fonts[0].info.name, a.info.name);
        assert_eq!(app.fonts[1].info.name, b.info.name);
        assert_eq!(app.styles[0], style);
        assert!(
            app.fonts[1]
                .info
                .axes
                .iter()
                .zip(&b.info.axes)
                .all(|(l, r)| l.value == r.value)
        );
        app.swap();
    }
    let mut missing = a.clone();
    missing.info.name = "Absent Face".into();
    let path = dir.path().join("missing.svg");
    std::fs::write(
        &path,
        lamina::specimen([&a, &missing], Default::default(), "Lost", true).unwrap(),
    )
    .unwrap();
    let before = app.fonts[0].info.name.clone();
    drop_file(&mut app, path);
    assert!(app.toast.as_ref().unwrap().0.contains("Absent Face"));
    assert_eq!(app.fonts[0].info.name, before);
    assert_eq!(app.sample, "Æther & Co");
}
