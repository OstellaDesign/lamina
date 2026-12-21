use super::*;
struct Window {
    app: Studio,
    ctx: Context,
}
impl Window {
    fn new() -> Self {
        let ctx = Context::default();
        let app = Studio::new(&ctx);
        let mut w = Self { app, ctx };
        w.frame(vec![]);
        w.frame(vec![]);
        w
    }
    fn frame(&mut self, events: Vec<Event>) {
        let r = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 864.))),
            events,
            ..Default::default()
        };
        let _ = self.ctx.run(r, |ctx| self.app.frame(ctx));
    }
    fn button(&mut self, p: Pos2, pressed: bool) {
        self.frame(vec![
            Event::PointerMoved(p),
            Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
    }
    fn rect(&self, key: impl std::hash::Hash) -> Rect {
        let id = self
            .ctx
            .data(|d| d.get_temp::<Id>(Id::new(("control", key))))
            .expect("visible control");
        self.ctx.read_response(id).expect("control rendered").rect
    }
    fn click(&mut self, key: impl std::hash::Hash) {
        let p = self.rect(key).center();
        self.button(p, true);
        self.button(p, false);
    }
}
#[test]
fn wipe_does_not_reshape_or_rescale_the_fonts() {
    let mut w = Window::new();
    let split = w.app.stage.position();
    let advances = w.app.runs.each_ref().map(|r| r.advance);
    let textures = w.app.stage.ids();
    let sheet = w.ctx.read_response(Id::new("sheet")).unwrap().rect;
    let end = sheet.center() + vec2(sheet.width() * 0.33, 0.);
    w.button(sheet.center(), true);
    w.frame(vec![Event::PointerMoved(end)]);
    w.button(end, false);
    assert!(w.app.stage.position() > split + 0.2);
    assert_eq!(advances, w.app.runs.each_ref().map(|r| r.advance));
    assert_eq!(textures, w.app.stage.ids());
    for (label, page) in [
        ("Anatomy", Page::Anatomy),
        ("Coverage", Page::Coverage),
        ("Changes", Page::Changes),
        ("Compare", Page::Compare),
    ] {
        w.click(("page", label));
        assert_eq!(w.app.page, page);
    }
}
#[test]
fn drops_swap_and_feature_switches() {
    let mut w = Window::new();
    let files =
        ["assets/fonts/inter.ttf", "assets/fonts/jetbrainsmono.ttf"].map(|path| DroppedFile {
            path: Some(path.into()),
            ..Default::default()
        });
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 864.))),
        dropped_files: files.into(),
        ..Default::default()
    };
    let _ = w.ctx.run(input, |ctx| w.app.frame(ctx));
    assert!(w.app.fonts[0].info.name.contains("Inter"));
    w.click("swap");
    assert!(w.app.fonts[0].info.name.contains("JetBrains"));
    // JetBrains Mono has no kern table. Its switch must stay disabled.
    assert!(!w.app.fonts[0].info.features.iter().any(|s| s == "kern"));
    w.click(("kern", 1usize));
    assert!(w.app.styles[0].kern && !w.app.styles[1].kern);
    w.click(("frac", 0usize));
    assert!(w.app.styles[0].enabled("frac") && !w.app.styles[1].enabled("frac"));
    w.click(("letter", 0usize));
    assert_eq!(w.app.page, Page::Anatomy);
    assert_eq!(w.app.current(), 'A');
}

/// Exercise realistic large grids and rapidly superseded jobs on machines with CJK fonts.
#[cfg(windows)]
#[test]
#[ignore = "large installed-font performance pass"]
fn stress_large_grid() {
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap()).join("Fonts");
    let mut w = Window::new();
    for (i, file) in ["simsunb.ttf", "mingliub.ttc"].iter().enumerate() {
        w.app
            .replace(i, Typeface::open(&dir.join(file), 0).unwrap());
    }
    w.app.navigate(Page::Coverage);
    w.frame(vec![]);
    for query in ["", "cjk", "U+20000"] {
        w.app.comparison.stress_search(query);
        w.frame(vec![]);
        let mut times = vec![];
        for _ in 0..80 {
            let t = Instant::now();
            w.frame(vec![]);
            times.push(t.elapsed().as_micros());
        }
        times.sort_unstable();
        println!(
            "grid {query:?} median {} us, p95 {} us",
            times[40], times[75]
        );
    }
    w.app.navigate(Page::Changes);
    for _ in 0..32 {
        w.frame(vec![]);
        w.app.swap();
    }
    let deadline = Instant::now() + Duration::from_secs(12);
    while !w.app.comparison.stress_ready(&w.app.fonts) {
        assert!(Instant::now() < deadline);
        w.frame(vec![]);
        std::thread::sleep(Duration::from_millis(5));
    }
    w.frame(vec![]);
}

#[test]
#[ignore = "desktop layout, variation and text endurance pass"]
fn stress_interactive_states() {
    let mut w = Window::new();
    let phrases = [
        "",
        " ",
        "🜂𝄞AV",
        "الله",
        "ıİß",
        "각",
        "abc\u{200d}\u{200b}",
        "a\u{301}\u{302}",
        "झम",
        "👨‍👨‍👧‍👧",
        "é",
        "𠀁",
        "office ffi ffl",
    ];
    let scales = [1., 1.25, 1.5, 2.];
    let sizes = [(960., 680.), (1280., 864.), (1920., 1080.)];
    for n in 0..240 {
        w.app.sample = phrases[n % phrases.len()].repeat(10);
        let side = n % 2;
        w.app.styles[side].kern = n % 3 == 0;
        w.app.styles[side].liga = n % 4 == 0;
        for axis in &mut w.app.fonts[side].info.axes {
            axis.value = axis.min + (axis.max - axis.min) * ((n % 17) as f32 / 16.);
        }
        if n % 5 == 0 {
            w.app.swap();
        }
        w.app
            .navigate([Page::Compare, Page::Anatomy, Page::Coverage, Page::Changes][(n / 3) % 4]);
        if w.app.page == Page::Anatomy {
            let id = if n % 2 == 0 {
                0
            } else {
                w.app.fonts[side].info.glyphs - 1
            };
            w.app.inspect('A', side, Some(id));
        }
        let (x, y) = sizes[n % sizes.len()];
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(x, y))),
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(scales[(n / 3 + n / 12) % 4]);
        let output = w.ctx.run(input, |ctx| w.app.frame(ctx));
        assert!(output.shapes.len() > 10);
        for (i, run) in w.app.runs.iter().enumerate() {
            assert!(run.advance.is_finite() && run.upem > 0.);
            assert!(
                run.glyphs
                    .iter()
                    .all(|g| w.app.sample.is_char_boundary(g.cluster as usize)
                        && g.id < w.app.fonts[i].info.glyphs)
            );
        }
    }
}

#[test]
fn controls_stay_legible_when_windows_supplies_a_late_light_theme() {
    let ctx = Context::default();
    fonts(&ctx);
    for system_theme in [Theme::Light, Theme::Dark, Theme::Light] {
        let _ = ctx.run(
            RawInput {
                system_theme: Some(system_theme),
                ..Default::default()
            },
            |ctx| {
                assert_eq!(ctx.theme(), Theme::Dark);
                assert_eq!(ctx.style().visuals.extreme_bg_color, STAGE);
                assert_eq!(ctx.style().visuals.override_text_color, Some(LIGHT));
                assert_eq!(ctx.style().spacing.interact_size.y, 30.);
            },
        );
    }
}
#[test]
#[ignore = "local font and comparison timings"]
fn profile_font_work() {
    let mut w = Window::new();
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap()).join("Fonts");
    for name in ["SitkaVF.ttf", "simsunb.ttf", "mingliub.ttc"] {
        let path = dir.join(name);
        if !path.exists() {
            continue;
        }
        let start = Instant::now();
        for _ in 0..10 {
            std::hint::black_box(Typeface::open(&path, 0).unwrap());
        }
        let open = start.elapsed() / 10;
        w.app.replace(0, Typeface::open(&path, 0).unwrap());
        let start = Instant::now();
        for _ in 0..1000 {
            std::hint::black_box(w.app.fonts[0].metrics());
        }
        let metrics = start.elapsed() / 1000;
        let start = Instant::now();
        for _ in 0..1000 {
            std::hint::black_box(w.app.glyph_run(0));
        }
        let glyph = start.elapsed() / 1000;
        let start = Instant::now();
        let diff = lamina::compare(&w.app.fonts[0], &w.app.fonts[1], |_, _| true).unwrap();
        println!(
            "{name} open {open:?}, metrics {metrics:?}, glyph {glyph:?}, {} changes rows {:?}",
            diff.len(),
            start.elapsed()
        );
    }
}
#[test]
fn shortcut_while_typing() {
    let mut w = Window::new();
    let p = w
        .ctx
        .read_response(Id::new("sample"))
        .unwrap()
        .rect
        .center();
    w.button(p, true);
    w.button(p, false);
    w.frame(vec![Event::Text("A".into())]);
    assert!(w.ctx.wants_keyboard_input());
    w.frame(vec![Event::Key {
        key: Key::Num1,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }]);
    assert_eq!(w.app.chooser.slot, Some(0));
}
