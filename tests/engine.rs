use lamina::{Change, Features, Font, MONO, Op, SANS, SERIF, compare, faces, specimen, union};
fn pair() -> [Font; 2] {
    [SANS, SERIF].map(|data| Font::parse(data.into(), 0).unwrap())
}

#[test]
fn validates_font_and_collection_inputs() {
    assert!(Font::parse((&b"broken"[..]).into(), 0).is_err());
    assert!(faces(b"invalid").is_empty());
    assert!(Font::parse(MONO.into(), 12).is_err());
    assert_eq!(faces(SANS).len(), 1);
    assert!(
        Font::parse(SANS.into(), 0)
            .unwrap()
            .set_axis("fake", 400.)
            .is_err()
    );
}
#[test]
fn shaped_text_has_actual_ids_positions_and_contours() {
    let [a, _] = pair();
    let unkerned = a.shape(
        "AV",
        Features {
            kern: false,
            ..Default::default()
        },
    );
    let kerned = a.shape("AV", Features::default());
    assert_ne!(kerned.advance, unkerned.advance);
    assert_eq!(unkerned.glyphs[1].origin[0], unkerned.glyphs[0].advance);
    assert_eq!(kerned.glyphs[0].id, a.map[&'A']);
    assert!(
        a.character('g')
            .ops
            .iter()
            .any(|op| matches!(op, Op::Quad(..) | Op::Cubic(..)))
    );
    assert!(a.character('\u{10ffff}').glyphs.is_empty());
    assert_eq!(a.shape("\u{10ffff}", Features::default()).missing(), 1);
}
#[test]
fn a_revision_compares_by_unicode_in_both_directions() {
    let [a, b] = pair();
    let rows = compare(&a, &b, |_, _| true).unwrap();
    let reverse = compare(&b, &a, |_, _| true).unwrap();
    assert_eq!(rows.len(), union(&a, &b).len());
    assert!(rows.iter().any(|r| r.change == Change::Removed));
    assert!(
        rows.iter()
            .any(|r| matches!(r.change, Change::Outline | Change::Both))
    );
    for (row, rev) in rows.iter().zip(reverse) {
        assert_eq!(row.ch, rev.ch);
        assert_eq!(row.delta_em, rev.delta_em.map(|v| -v));
        assert_eq!(
            row.change,
            match rev.change {
                Change::Added => Change::Removed,
                Change::Removed => Change::Added,
                v => v,
            }
        );
    }
    assert!(
        compare(&a, &a, |_, _| true)
            .unwrap()
            .iter()
            .all(|r| matches!(r.change, Change::Same | Change::NoOutline))
    );
    assert!(compare(&a, &b, |n, _| n < 100).is_none());
}
#[test]
fn proof_files_are_deterministic_and_self_contained() {
    let [a, b] = pair();
    let generate = |svg| specimen([&a, &b], Default::default(), "A&B <test>", svg).unwrap();
    let svg = String::from_utf8(generate(true)).unwrap();
    assert!(svg.starts_with("<svg") && svg.ends_with("</svg>"));
    assert!(svg.contains("<path") && !svg.contains("<text") && !svg.contains("<test>"));
    assert_eq!(svg.as_bytes(), generate(true));
    let png = generate(false);
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let img = tiny_skia::Pixmap::decode_png(&png).unwrap();
    assert_eq!((img.width(), img.height()), (1800, 2400));
}
#[test]
fn fill_and_outline_have_distinct_masks() {
    let [a, _] = pair();
    let r = a.character('A');
    let fill = lamina::raster(&r, [160, 160], [15., 140.], 150.);
    let line = lamina::wireframe(&r, [160, 160], [15., 140.], 150.);
    let area = |r: &[u8]| r.as_chunks::<4>().0.iter().filter(|c| c[3] > 0).count();
    assert!(area(&line) > 0 && area(&fill) > area(&line));
}

#[test]
#[cfg(windows)]
fn variable_instances_and_ligature_clusters() {
    let Some(dir) = std::env::var_os("WINDIR") else {
        return;
    };
    let path = std::path::PathBuf::from(dir).join("Fonts/SitkaVF.ttf");
    if !path.is_file() {
        return;
    }
    let mut f = Font::open(&path, 0).unwrap();
    let original = f.clone();
    assert!(f.set_axis("wght", f32::NAN).is_err());
    assert!(f.set_axis("wght", 9000.).is_err());
    f.set_axis("wght", 690.).unwrap();
    assert!(!f.same_instance(&original));
    assert_ne!(original.character('S').ops, f.character('S').ops);
    let on = f.shape("office", Features::default());
    let off = f.shape(
        "office",
        Features {
            liga: false,
            ..Default::default()
        },
    );
    assert!(on.glyphs.len() < off.glyphs.len());
    let g = &on.glyphs[1];
    assert!(!f.glyph(g.id).ops.is_empty());
    assert!(
        compare(&original, &f, |_, _| true)
            .unwrap()
            .iter()
            .any(|v| matches!(v.change, Change::Both | Change::Outline))
    );
}

#[cfg(windows)]
#[test]
fn symbol_coverage_uses_the_fonts_real_codes() {
    let Some(dir) = std::env::var_os("WINDIR") else {
        return;
    };
    let path = std::path::PathBuf::from(dir).join("Fonts/wingding.ttf");
    if !path.is_file() {
        return;
    }
    let f = Font::open(&path, 0).unwrap();
    assert!(f.info.symbol_map);
    assert!(!f.map.contains_key(&'A'));
    assert_eq!(
        f.map[&'\u{f041}'],
        f.shape("A", Features::default()).glyphs[0].id
    );
    assert!(!f.character('\u{f041}').ops.is_empty());
    assert_eq!(
        compare(&f, &f, |_, _| true).unwrap().len(),
        f.info.characters
    );
}

#[test]
fn stacked_marks_do_not_change_relative_print_size() {
    let [a, b] = pair();
    let marks = format!("a{}", "\u{301}".repeat(32));
    let svg =
        String::from_utf8(specimen([&a, &b], Default::default(), &marks, true).unwrap()).unwrap();
    let scales: Vec<f32> = svg
        .split("scale(")
        .skip(1)
        .map(|v| v.split_whitespace().next().unwrap().parse().unwrap())
        .collect();
    assert_eq!(scales.len(), 21);
    for i in 6..11 {
        let em_a = scales[i] * a.info.upem as f32;
        let em_b = scales[i + 9] * b.info.upem as f32;
        assert!((em_a - em_b).abs() < 0.001);
    }
}
#[test]
fn feature_values_and_changes_report() {
    let [a, b] = pair();
    let fonts = [a, b];
    let mut styles: [Features; 2] = Default::default();
    assert!(styles[0].set("missing", 1).is_err());
    styles[0].set("ss01", 2).unwrap();
    let rows = compare(&fonts[0], &fonts[1], |_, _| true).unwrap();
    let summary = lamina::summary(&fonts, &rows);
    assert!(summary.contains("Added") && summary.contains("Removed"));
    let report = lamina::report(&fonts, &styles, "AV", Some(&rows), false);
    assert_eq!(report["fonts"][0]["features"]["ss01"], 2);
    assert_eq!(report["total"], rows.len());
    assert_eq!(
        report["differences"].as_array().unwrap().len(),
        rows.iter()
            .filter(|d| !matches!(d.change, Change::Same | Change::NoOutline))
            .count()
    );
}
#[cfg(windows)]
#[test]
fn small_caps_on_one_side() {
    let dir = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap()).join("Fonts");
    let Ok(face) = Font::open(&dir.join("SitkaVF.ttf"), 0) else {
        return;
    };
    assert!(face.info.features.iter().any(|t| t == "smcp"));
    let mut a = Features::default();
    let b = a.clone();
    a.set("smcp", 1).unwrap();
    let ids = |style| {
        face.shape("Affinity", style)
            .glyphs
            .iter()
            .map(|g| g.id)
            .collect::<Vec<_>>()
    };
    assert_ne!(ids(a), ids(b.clone()));
    assert_eq!(ids(b), ids(Features::default()));
}

#[test]
fn portable_settings_round_trip_and_omit_directories() {
    let mut a = Font::parse(SANS.into(), 0).unwrap();
    a.path = Some("Private/owner/Æther.ttf".into());
    let b = Font::parse(SERIF.into(), 0).unwrap();
    let mut style = Features::default();
    style.set("smcp", 1).unwrap();
    let text = "A & B <test> ]]> 𝄞 Æ </metadata>";
    let mut prev = None;
    for svg in [true, false] {
        let bytes = specimen([&a, &b], [style.clone(), Features::default()], text, svg).unwrap();
        let read = lamina::Specimen::read(&bytes[..]).unwrap();
        assert_eq!(read.sample, text);
        assert_eq!(read.pair[0].file.as_deref(), Some("Æther.ttf"));
        assert_eq!(read.pair[0].features, style);
        assert!(read.pair[0].matches(&a) && !read.pair[0].matches(&b));
        assert!(read.pair[1].file.is_none());
        assert!(!bytes.windows(7).any(|w| w == b"Private"));
        assert!(lamina::Specimen::read(&bytes[..50]).is_err());
        if svg {
            let bad = String::from_utf8(bytes)
                .unwrap()
                .replace("Æther.ttf", "../evil.ttf");
            assert!(lamina::Specimen::read(bad.as_bytes()).is_err());
        }
        if let Some(old) = prev {
            assert_eq!(read, old);
        }
        prev = Some(read);
    }
}
