use super::*;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path};

#[derive(Clone, Serialize, Deserialize)]
struct FaceState {
    path: Option<PathBuf>,
    name: String,
    #[serde(default)]
    index: u32,
    #[serde(default)]
    axes: Vec<(String, f32)>,
    #[serde(default)]
    features: Features,
}
impl FaceState {
    fn restore(&self) -> Result<(Typeface, Features), String> {
        let mut font = if let Some(path) = &self.path {
            Typeface::open(path, self.index)?
        } else {
            let data = [lamina::SANS, lamina::SERIF, lamina::MONO]
                .into_iter()
                .find(|b| {
                    lamina::faces(b)
                        .iter()
                        .any(|(idx, name)| *idx == self.index && *name == self.name)
                })
                .ok_or("Unknown bundled font")?;
            Typeface::parse(data.into(), self.index)?
        };
        // Font revisions can change the supported axes and their ranges.
        for (tag, value) in &self.axes {
            if let Some(axis) = font.info.axes.iter_mut().find(|axis| axis.tag == *tag) {
                axis.value = value.clamp(axis.min, axis.max);
            }
        }
        let mut features = self.features.clone();
        features.tags.retain(|k, _| Features::valid_tag(k));
        Ok((font, features))
    }
}
#[derive(Default, Copy, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Geometry {
    size: Option<[f32; 2]>,
    pos: Option<[f32; 2]>,
    maximized: bool,
}
#[derive(Serialize, Deserialize)]
struct Session {
    pair: [FaceState; 2],
    #[serde(default = "initial_sample")]
    sample: String,
    #[serde(default = "initial_letter")]
    letter: String,
    #[serde(default)]
    page: Page,
    #[serde(default)]
    side: usize,
    #[serde(default)]
    stage: stage::Stage,
    #[serde(default)]
    folders: Vec<PathBuf>,
    #[serde(default)]
    window: Geometry,
}
#[derive(Default)]
pub struct Startup {
    state: Option<Session>,
    message: Option<String>,
    path: Option<PathBuf>,
}
impl Startup {
    pub fn load() -> Self {
        let root = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("XDG_STATE_HOME").map(PathBuf::from))
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/state")));
        root.map(|p| Self::read(p.join("ARMISTICE/.LAMINA/session.json")))
            .unwrap_or_default()
    }
    fn read(path: PathBuf) -> Self {
        let mut boot = Self {
            path: Some(path.clone()),
            ..Self::default()
        };
        let bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return boot,
            Err(e) => {
                boot.message = Some(format!("Could not read session · {e}"));
                boot.path = None;
                return boot;
            }
        };
        match serde_json::from_slice::<Session>(&bytes) {
            Ok(s) if s.side < 2 && s.sample.chars().count() <= 512 && s.stage.valid() => {
                boot.state = Some(s)
            }
            _ => {
                if fs::rename(&path, path.with_file_name("session.corrupt.json")).is_err() {
                    boot.path = None;
                }
                boot.message = Some("Unreadable session · Started with defaults".into());
            }
        }
        boot
    }
    pub fn viewport(&self, mut v: ViewportBuilder) -> (ViewportBuilder, bool) {
        let mut center = true;
        if let Some(s) = &self.state {
            let w = s.window;
            if let Some([x, y]) = w.size
                && (960.0..=16384.).contains(&x)
                && (680.0..=16384.).contains(&y)
            {
                v = v.with_inner_size([x, y]);
            }
            if let Some(pos) = w.pos
                && pos.iter().all(|a| a.abs() < 30000.)
            {
                v = v.with_position(pos);
                center = false;
            }
            v = v.with_maximized(w.maximized);
        }
        (v, center)
    }
}
#[derive(Default)]
pub(super) struct Store {
    // A temporary fallback must not overwrite the unavailable face on disk.
    kept: [Option<FaceState>; 2],
    path: Option<PathBuf>,
    window: Geometry,
    last: Vec<u8>,
    dirty: Option<Instant>,
}
fn store_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.flush()?;
    tmp.persist(path)?;
    Ok(())
}
impl Store {
    pub(super) fn replaced(&mut self, i: usize) {
        self.kept[i] = None;
    }
    pub(super) fn swap(&mut self) {
        self.kept.swap(0, 1);
    }
    fn flush(&mut self) -> std::io::Result<()> {
        if let Some(path) = &self.path
            && self.dirty.take().is_some()
        {
            store_file(path, &self.last)?;
        }
        Ok(())
    }
}
impl Drop for Store {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}
impl Studio {
    pub fn launch(ctx: &Context, start: Startup, paths: impl Iterator<Item = PathBuf>) -> Self {
        let mut app = Self::new(ctx);
        app.session.path = start.path;
        if let Some(msg) = start.message {
            app.notify(ctx, msg);
        }
        let pair = start.state.map(|s| {
            app.sample = s.sample;
            app.page = s.page;
            app.letter = s.letter;
            app.side = s.side;
            app.stage = s.stage;
            app.session.window = s.window;
            app.chooser.restore(ctx, s.folders);
            s.pair
        });
        let mut paths = paths.take(2).peekable();
        let specimen = if paths.peek().is_some_and(|p| picker::is_specimen(p)) {
            paths.next()
        } else {
            None
        };
        let mut missing = vec![];
        let mut bad_arguments = vec![];
        for i in 0..2 {
            if let Some(p) = paths.next() {
                match Typeface::open(&p, 0) {
                    Ok(f) => {
                        app.fonts[i] = f;
                        continue;
                    }
                    Err(_) => bad_arguments.push(p.display().to_string()),
                }
            }
            if let Some(ref faces) = pair {
                let f = &faces[i];
                match f.restore() {
                    Ok((font, features)) => {
                        app.fonts[i] = font;
                        app.styles[i] = features;
                    }
                    Err(_) => {
                        app.session.kept[i] = Some(f.clone());
                        missing.push(f.name.clone());
                    }
                }
            }
        }
        let mut notices = Vec::new();
        if !missing.is_empty() {
            notices.push(format!(
                "Using defaults · Will retry next launch · {}",
                missing.join(", ")
            ));
        }
        if !bad_arguments.is_empty() {
            notices.push(format!("Could not open {}", bad_arguments.join(", ")));
        }
        if !notices.is_empty() {
            app.notify(ctx, notices.join(" · "));
        }
        if let Some(p) = specimen {
            app.open_specimen(ctx, &p);
        }
        app.refresh();
        app
    }
    pub(super) fn checkpoint(&mut self, ctx: &Context) {
        if self.session.path.is_none() {
            return;
        }
        let w = &mut self.session.window;
        ctx.input(|i| {
            let v = i.viewport();
            if v.minimized == Some(true) {
                return;
            }
            w.maximized = v.maximized.unwrap_or(w.maximized);
            if !w.maximized {
                if let Some(r) = v.inner_rect
                    && r.is_positive()
                {
                    w.size = Some(r.size().into())
                }
                if let Some(r) = v.outer_rect
                    && r.is_positive()
                {
                    w.pos = Some(r.min.into())
                }
            }
        });
        let data = Session {
            pair: std::array::from_fn(|i| {
                if let Some(kept) = &self.session.kept[i] {
                    return kept.clone();
                }
                let f = &self.fonts[i];
                FaceState {
                    path: f.path.clone(),
                    name: f.info.name.clone(),
                    index: f.info.index,
                    axes: f
                        .info
                        .axes
                        .iter()
                        .map(|a| (a.tag.clone(), a.value))
                        .collect(),
                    features: self.styles[i].clone(),
                }
            }),
            sample: self.sample.clone(),
            letter: self.letter.clone(),
            page: self.page,
            side: self.side,
            stage: std::mem::take(&mut self.stage),
            folders: self.chooser.folders.clone(),
            window: *w,
        };
        let bytes = serde_json::to_vec(&data);
        self.stage = data.stage;
        let Ok(bytes) = bytes else { return };
        if bytes != self.session.last {
            self.session.last = bytes;
            self.session.dirty = Some(Instant::now());
            ctx.request_repaint_after(Duration::from_millis(480));
        }
        if self
            .session
            .dirty
            .is_some_and(|t| t.elapsed() >= Duration::from_millis(450))
            && let Err(e) = self.session.flush()
        {
            self.notify(ctx, format!("Cannot save session · {e}"));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn session_round_trip_missing_faces_and_recovery() {
        let ctx = Context::default();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.json");
        let font = dir.path().join("A.ttf");
        fs::write(&font, lamina::SANS).unwrap();
        let launch = || Studio::launch(&ctx, Startup::read(path.clone()), std::iter::empty());
        let mut app = launch();
        app.replace(0, Typeface::open(&font, 0).unwrap());
        app.styles[0].set("tnum", 1).unwrap();
        app.styles[1].set("tnum", 1).unwrap();
        if let Some(axis) = app.fonts[1].info.axes.first_mut() {
            axis.value = axis.max;
        }
        let axes = app.fonts[1].info.axes.clone();
        app.sample = "Custom Δ".into();
        app.page = Page::Changes;
        app.chooser.folders.push(dir.path().to_owned());
        app.checkpoint(&ctx);
        drop(app);
        let restored = launch();
        assert_eq!(restored.fonts[0].path.as_ref(), Some(&font));
        assert!(restored.styles[1].enabled("tnum"));
        assert!(
            restored.fonts[1]
                .info
                .axes
                .iter()
                .map(|a| a.value)
                .eq(axes.iter().map(|a| a.value))
        );
        assert_eq!(restored.sample, "Custom Δ");
        assert_eq!(restored.page, Page::Changes);
        assert!(restored.styles[0].enabled("tnum"));
        assert_eq!(restored.chooser.folders.len(), 1);
        assert!(restored.chooser.slot.is_none());
        let forced = Studio::launch(
            &ctx,
            Startup::read(path.clone()),
            std::iter::once(PathBuf::from("assets/fonts/cinzel.ttf")),
        );
        assert!(forced.fonts[0].info.name.contains("Cinzel"));
        fs::remove_file(&font).unwrap();
        let mut offline = launch();
        assert!(offline.toast.as_ref().unwrap().0.contains("retry"));
        offline.sample = "Still working".into();
        offline.checkpoint(&ctx);
        drop(offline);
        fs::write(&font, lamina::SANS).unwrap();
        let online = launch();
        assert_eq!(online.fonts[0].path.as_ref(), Some(&font));
        assert!(online.styles[0].enabled("tnum"));
        assert_eq!(online.sample, "Still working");

        fs::remove_file(&font).unwrap();
        let mut offline = launch();
        offline.swap();
        offline.checkpoint(&ctx);
        drop(offline);
        let mut swapped = launch();
        assert!(swapped.session.kept[0].is_none());
        assert_eq!(
            swapped.session.kept[1].as_ref().unwrap().path.as_ref(),
            Some(&font)
        );
        swapped.replace(1, swapped.fonts[0].clone());
        swapped.checkpoint(&ctx);
        drop(swapped);
        fs::write(&font, lamina::SANS).unwrap();
        assert_ne!(launch().fonts[1].path.as_ref(), Some(&font));

        for contents in ["bad", "also bad"] {
            fs::write(&path, contents).unwrap();
            assert_eq!(launch().sample, "Affinity");
            assert_eq!(
                fs::read_to_string(dir.path().join("session.corrupt.json")).unwrap(),
                contents
            );
        }
    }
    #[test]
    fn old_fields_and_stale_settings_keep_the_face() {
        let ctx = Context::default();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.json");
        let font = dir.path().join("Local.ttf");
        fs::write(&font, lamina::SANS).unwrap();
        let session = serde_json::json!({"pair":[
            {"path":font,"name":"Test","axes":[["gone",640.]],"features":{"liga":false,"invalid":1,"tnum":1}},
            {"path":font,"name":"Test"}
        ]});
        fs::write(&path, session.to_string()).unwrap();
        let app = Studio::launch(&ctx, Startup::read(path), std::iter::empty());
        assert_eq!(app.page, Page::Compare);
        assert_eq!(app.sample, "Affinity");
        assert!(app.fonts.iter().all(|f| f.path.as_ref() == Some(&font)));
        assert!(app.styles[0].kern && !app.styles[0].liga && app.styles[0].enabled("tnum"));
        assert!(!app.styles[0].tags.contains_key("invalid"));
        assert_eq!(app.styles[1], Features::default());
    }
    #[test]
    #[cfg(windows)]
    fn out_of_range_axis_is_clamped_on_launch() {
        let ctx = Context::default();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.json");
        let font = PathBuf::from(std::env::var_os("WINDIR").unwrap()).join("Fonts/SitkaVF.ttf");
        if !font.exists() {
            return;
        }
        let face =
            serde_json::json!({"path":font,"name":"Sitka","axes":[["wght",9000.],["opsz",-40.]]});
        fs::write(&path, serde_json::json!({"pair":[face,face]}).to_string()).unwrap();
        let app = Studio::launch(&ctx, Startup::read(path), std::iter::empty());
        assert!(app.toast.is_none());
        assert_eq!(app.fonts[1].path.as_ref(), Some(&font));
        let axes = &app.fonts[1].info.axes;
        let weight = axes.iter().find(|a| a.tag == "wght").unwrap();
        let size = axes.iter().find(|a| a.tag == "opsz").unwrap();
        assert_eq!(weight.value, weight.max);
        assert_eq!(size.value, size.min);
    }
}
