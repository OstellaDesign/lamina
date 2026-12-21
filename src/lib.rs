//! LAMINA's font engine. All distances in a Run are in the face's design units.
use rustybuzz::{Feature, UnicodeBuffer, Variation};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};
use ttf_parser::{Face, GlyphId, Tag, name_id};

mod drawing;
mod specimen;
pub use drawing::{raster, specimen, wireframe};
pub use specimen::{Specimen, SpecimenFace};
pub const SANS: &[u8] = include_bytes!("../assets/fonts/inter.ttf");
pub const SERIF: &[u8] = include_bytes!("../assets/fonts/cinzel.ttf");
pub const MONO: &[u8] = include_bytes!("../assets/fonts/jetbrainsmono.ttf");

#[derive(Clone, Debug, Serialize)]
pub struct Axis {
    pub tag: String,
    pub label: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub value: f32,
}
#[derive(Clone, Debug, Serialize)]
pub struct Info {
    pub name: String,
    pub version: String,
    pub index: u32,
    pub glyphs: u16,
    pub upem: u16,
    pub axes: Vec<Axis>,
    pub characters: usize,
    pub features: Vec<String>,
    /// Microsoft symbol encoding, using the actual codes in the font.
    pub symbol_map: bool,
}
#[derive(Clone)]
pub struct Font {
    data: Arc<[u8]>,
    pub path: Option<PathBuf>,
    pub info: Info,
    pub map: Arc<BTreeMap<char, u16>>,
}
#[derive(Clone, PartialEq, Eq, Debug, Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Features {
    pub kern: bool,
    pub liga: bool,
    #[serde(default, flatten)]
    pub tags: BTreeMap<String, u32>,
}
impl Features {
    pub fn valid_tag(key: &str) -> bool {
        key.len() == 4 && key.bytes().all(|b| (32..=126).contains(&b))
    }
    pub fn enabled(&self, key: &str) -> bool {
        match key {
            "kern" => self.kern,
            "liga" => self.liga,
            _ => self.tags.get(key).map_or_else(
                || match key {
                    "clig" => self.liga,
                    "calt" | "ccmp" | "locl" | "mark" | "mkmk" | "rlig" | "curs" | "rclt" => true,
                    _ => false,
                },
                |n| *n > 0,
            ),
        }
    }
    pub fn set(&mut self, key: &str, n: u32) -> Result<(), String> {
        if !Self::valid_tag(key) {
            return Err("Expected a four-character OpenType tag".into());
        }
        match key {
            "kern" => self.kern = n != 0,
            "liga" => self.liga = n != 0,
            _ => {
                self.tags.insert(key.to_owned(), n);
            }
        }
        Ok(())
    }
}
impl Default for Features {
    fn default() -> Self {
        Self {
            kern: true,
            liga: true,
            tags: BTreeMap::new(),
        }
    }
}

pub fn label(face: &Face<'_>, id: u16) -> String {
    face.names()
        .into_iter()
        .filter(|n| n.name_id == id && n.is_unicode())
        .filter_map(|n| n.to_string().map(|s| (n.language_id != 0x409, s)))
        .min_by_key(|v| v.0)
        .map(|v| v.1)
        .unwrap_or_default()
}
pub fn face_name(f: &Face<'_>) -> String {
    [
        name_id::FULL_NAME,
        name_id::POST_SCRIPT_NAME,
        name_id::FAMILY,
    ]
    .into_iter()
    .map(|id| label(f, id))
    .find(|s| !s.trim().is_empty())
    .unwrap_or_else(|| "Unnamed face".to_owned())
}
pub fn faces(bytes: &[u8]) -> Vec<(u32, String)> {
    (0..ttf_parser::fonts_in_collection(bytes)
        .unwrap_or(1)
        .min(4096))
        .filter_map(|i| Face::parse(bytes, i).ok().map(|f| (i, face_name(&f))))
        .collect()
}
pub fn block(c: char) -> &'static str {
    unicode_blocks::find_unicode_block(c).map_or("Other", |b| b.name())
}
/// Read a single local font without allocating for an arbitrarily large file.
pub fn read_font(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    const LIMIT: u64 = 128 * 1024 * 1024;
    let io_error = |e: std::io::Error| format!("{} · {e}", path.display());
    let file = std::fs::File::open(path).map_err(io_error)?;
    let meta = file.metadata().map_err(io_error)?;
    if !meta.is_file() || meta.len() > LIMIT {
        return Err("Choose a font file up to 128 MiB.".into());
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    if bytes.len() as u64 > LIMIT {
        return Err("Font exceeds 128 MiB.".into());
    }
    Ok(bytes)
}

impl Font {
    pub fn open(path: &Path, index: u32) -> Result<Self, String> {
        let bytes = read_font(path)?;
        let mut f = Self::parse(bytes.into(), index)?;
        f.path = Some(path.to_owned());
        Ok(f)
    }
    pub fn parse(data: Arc<[u8]>, index: u32) -> Result<Self, String> {
        let f = Face::parse(&data, index).map_err(|e| format!("Cannot open this face · {e}"))?;
        let mut chars = BTreeMap::new();
        let mut symbol_map = false;
        if let Some(table) = f.tables().cmap {
            // Match the shaper's preference for Windows Symbol. Keep the original
            // code points, without adding aliases for ordinary Latin input.
            let is_symbol = |s: &ttf_parser::cmap::Subtable<'_>| {
                s.platform_id == ttf_parser::PlatformId::Windows && s.encoding_id == 0
            };
            symbol_map = table.subtables.into_iter().any(|s| is_symbol(&s));
            for sub in table.subtables.into_iter().filter(|s| {
                if symbol_map {
                    is_symbol(s)
                } else {
                    s.is_unicode()
                }
            }) {
                sub.codepoints(|cp| {
                    if let Some(c) = char::from_u32(cp)
                        && let Some(g) = sub.glyph_index(cp)
                        && g.0 != 0
                        && g.0 < f.number_of_glyphs()
                    {
                        chars.entry(c).or_insert(g.0);
                    }
                });
            }
        }
        let axes = f
            .variation_axes()
            .into_iter()
            .map(|a| Axis {
                tag: a.tag.to_string(),
                label: label(&f, a.name_id),
                min: a.min_value,
                max: a.max_value,
                default: a.def_value,
                value: a.def_value,
            })
            .collect();
        let info = Info {
            name: face_name(&f),
            version: label(&f, name_id::VERSION),
            index,
            glyphs: f.number_of_glyphs(),
            upem: f.units_per_em(),
            axes,
            characters: chars.len(),
            features: {
                let mut tags = std::collections::BTreeSet::new();
                for table in [f.tables().gsub, f.tables().gpos].into_iter().flatten() {
                    for feature in table.features {
                        let tag = feature.tag.to_string();
                        if Features::valid_tag(&tag) {
                            tags.insert(tag);
                        }
                    }
                }
                if f.tables().kern.is_some() {
                    tags.insert("kern".into());
                }
                tags.into_iter().collect()
            },
            symbol_map,
        };
        Ok(Self {
            data,
            info,
            path: None,
            map: Arc::new(chars),
        })
    }
    pub fn face(&self) -> Face<'_> {
        let mut f = Face::parse(&self.data, self.info.index).expect("validated immutable font");
        for a in &self.info.axes {
            f.set_variation(Tag::from_bytes_lossy(a.tag.as_bytes()), a.value);
        }
        f
    }
    pub fn set_axis(&mut self, tag: &str, val: f32) -> Result<(), String> {
        let a = self
            .info
            .axes
            .iter_mut()
            .find(|a| a.tag == tag)
            .ok_or_else(|| format!("No {tag} axis"))?;
        if !(a.min..=a.max).contains(&val) {
            return Err(format!("{tag} expects {} to {}", a.min, a.max));
        }
        a.value = val;
        Ok(())
    }
    pub fn same_instance(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.data, &other.data)
            && self.info.index == other.info.index
            && self
                .info
                .axes
                .iter()
                .map(|a| a.value)
                .eq(other.info.axes.iter().map(|a| a.value))
    }
    pub fn metrics(&self) -> Metrics {
        let f = self.face();
        let top = |c| {
            f.glyph_index(c)
                .and_then(|id| f.glyph_bounding_box(id))
                .map_or(0, |r| r.y_max)
        };
        Metrics {
            upem: f.units_per_em(),
            asc: f.ascender(),
            desc: f.descender(),
            line_gap: f.line_gap(),
            cap: f.capital_height().unwrap_or_else(|| top('H')),
            x: f.x_height().unwrap_or_else(|| top('x')),
        }
    }
    pub fn shape(&self, s: &str, style: Features) -> Run {
        let mut font = rustybuzz::Face::from_slice(&self.data, self.info.index)
            .expect("validated immutable font");
        let axes: Vec<_> = self
            .info
            .axes
            .iter()
            .map(|a| Variation {
                tag: Tag::from_bytes_lossy(a.tag.as_bytes()),
                value: a.value,
            })
            .collect();
        font.set_variations(&axes);
        let mut buf = UnicodeBuffer::new();
        buf.push_str(s);
        buf.guess_segment_properties();
        let mut features = vec![
            Feature::new(Tag::from_bytes(b"kern"), style.kern.into(), ..),
            Feature::new(Tag::from_bytes(b"liga"), style.liga.into(), ..),
        ];
        if !style.tags.contains_key("clig") {
            features.push(Feature::new(
                Tag::from_bytes(b"clig"),
                style.liga.into(),
                ..,
            ));
        }
        features.extend(
            style.tags.iter().map(|(key, &value)| {
                Feature::new(Tag::from_bytes_lossy(key.as_bytes()), value, ..)
            }),
        );
        let shaped = rustybuzz::shape(&font, &features, buf);
        let mut run = Run::new(self.info.upem);
        for (g, p) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
            run.push(
                &font,
                GlyphId(g.glyph_id as u16),
                g.cluster,
                p.x_advance as f32,
                [p.x_offset as f32, p.y_offset as f32],
            );
        }
        run
    }
    pub fn glyph(&self, id: u16) -> Run {
        let f = self.face();
        let mut r = Run::new(self.info.upem);
        if id < f.number_of_glyphs() {
            let id = GlyphId(id);
            r.push(
                &f,
                id,
                0,
                f.glyph_hor_advance(id).unwrap_or_default() as f32,
                [0., 0.],
            );
        }
        r
    }
    pub fn character(&self, ch: char) -> Run {
        self.map
            .get(&ch)
            .map_or_else(|| Run::new(self.info.upem), |&id| self.glyph(id))
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Metrics {
    pub upem: u16,
    pub asc: i16,
    pub desc: i16,
    pub line_gap: i16,
    pub cap: i16,
    pub x: i16,
}
#[derive(Clone, Debug, Serialize)]
pub struct Glyph {
    pub id: u16,
    pub name: String,
    pub cluster: u32,
    pub advance: f32,
    pub nominal: f32,
    pub origin: [f32; 2],
    pub lsb: i16,
}
pub type Point = [f32; 2];
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Move(Point),
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
    Close,
}

#[derive(Default)]
struct Pen {
    offset: Point,
    ops: Vec<Op>,
}
impl Pen {
    fn p(&self, x: f32, y: f32) -> Point {
        [x + self.offset[0], y + self.offset[1]]
    }
}
impl ttf_parser::OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.ops.push(Op::Move(self.p(x, y)))
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.ops.push(Op::Line(self.p(x, y)))
    }
    fn quad_to(&mut self, x: f32, y: f32, a: f32, b: f32) {
        self.ops.push(Op::Quad(self.p(x, y), self.p(a, b)))
    }
    fn curve_to(&mut self, x: f32, y: f32, a: f32, b: f32, c: f32, d: f32) {
        self.ops
            .push(Op::Cubic(self.p(x, y), self.p(a, b), self.p(c, d)))
    }
    fn close(&mut self) {
        self.ops.push(Op::Close)
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Run {
    pub upem: f32,
    pub advance: f32,
    pub glyphs: Vec<Glyph>,
    pub bounds: Option<[f32; 4]>,
    #[serde(skip)]
    pub ops: Vec<Op>,
}
impl Run {
    pub fn new(upem: u16) -> Self {
        Self {
            upem: upem as f32,
            advance: 0.,
            ops: vec![],
            glyphs: vec![],
            bounds: None,
        }
    }
    fn push(&mut self, f: &Face<'_>, id: GlyphId, cluster: u32, advance: f32, offset: Point) {
        let origin = [self.advance + offset[0], offset[1]];
        let mut pen = Pen {
            offset: origin,
            ..Default::default()
        };
        if let Some(b) = f.outline_glyph(id, &mut pen) {
            let v = [
                origin[0] + b.x_min as f32,
                origin[1] + b.y_min as f32,
                origin[0] + b.x_max as f32,
                origin[1] + b.y_max as f32,
            ];
            self.bounds = Some(if let Some(r) = self.bounds {
                [
                    r[0].min(v[0]),
                    r[1].min(v[1]),
                    r[2].max(v[2]),
                    r[3].max(v[3]),
                ]
            } else {
                v
            });
            self.ops.extend(pen.ops);
        }
        self.glyphs.push(Glyph {
            id: id.0,
            name: f.glyph_name(id).unwrap_or("").to_owned(),
            cluster,
            advance,
            origin,
            nominal: f.glyph_hor_advance(id).unwrap_or(0) as f32,
            lsb: f.glyph_hor_side_bearing(id).unwrap_or(0),
        });
        self.advance += advance;
    }
    pub fn em(&self) -> f32 {
        self.advance / self.upem
    }
    pub fn missing(&self) -> usize {
        self.glyphs.iter().filter(|g| g.id == 0).count()
    }
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub enum Change {
    Added,
    Removed,
    Outline,
    Spacing,
    Both,
    Same,
    NoOutline,
}
impl Change {
    pub fn title(self) -> &'static str {
        match self {
            Self::Added => "Added",
            Self::Removed => "Removed",
            Self::Outline => "Outline",
            Self::Spacing => "Spacing",
            Self::Both => "Outline + spacing",
            Self::Same => "Same",
            Self::NoOutline => "No outline",
        }
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Difference {
    pub ch: char,
    pub change: Change,
    pub a: Option<u16>,
    pub b: Option<u16>,
    pub delta_em: Option<f32>,
}
pub fn union(a: &Font, b: &Font) -> Vec<char> {
    let mut keys: Vec<_> = a.map.keys().chain(b.map.keys()).copied().collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

/// Compare the contour commands and horizontal metrics of encoded glyphs
/// in em space. Glyph IDs can legitimately change across font revisions.
pub fn compare(
    a: &Font,
    b: &Font,
    mut proceed: impl FnMut(usize, usize) -> bool,
) -> Option<Vec<Difference>> {
    let fa = a.face();
    let fb = b.face();
    let keys = union(a, b);
    let mut output = Vec::with_capacity(keys.len());
    let mut pens = [Pen::default(), Pen::default()];
    for (i, ch) in keys.iter().enumerate() {
        if i % 128 == 0 && !proceed(i, keys.len()) {
            return None;
        }
        let left = a.map.get(ch).copied();
        let right = b.map.get(ch).copied();
        let mut delta_em = None;
        let change = match (left, right) {
            (Some(x), Some(y)) => {
                let mut widths = [(0, 0); 2];
                for (n, (face, id)) in [(&fa, GlyphId(x)), (&fb, GlyphId(y))]
                    .into_iter()
                    .enumerate()
                {
                    let em = face.units_per_em() as f32;
                    let pen = &mut pens[n];
                    pen.ops.clear();
                    face.outline_glyph(id, pen);
                    // Round only for comparison, to one hundred-thousandth of an em.
                    let norm = |p: &mut Point| {
                        for v in p {
                            *v = (*v * 100_000. / em).round()
                        }
                    };
                    for op in &mut pen.ops {
                        match op {
                            Op::Move(p) | Op::Line(p) => norm(p),
                            Op::Quad(p, q) => {
                                norm(p);
                                norm(q)
                            }
                            Op::Cubic(p, q, r) => {
                                norm(p);
                                norm(q);
                                norm(r)
                            }
                            Op::Close => {}
                        }
                    }
                    let scale = |v: i32| (v as f32 * 100_000. / em).round() as i32;
                    widths[n] = (
                        scale(face.glyph_hor_advance(id).unwrap_or(0) as i32),
                        scale(face.glyph_hor_side_bearing(id).unwrap_or(0) as i32),
                    );
                }
                delta_em = Some((widths[1].0 - widths[0].0) as f32 / 100_000.);
                match (pens[0].ops != pens[1].ops, widths[0] != widths[1]) {
                    (true, true) => Change::Both,
                    (true, false) => Change::Outline,
                    (false, true) => Change::Spacing,
                    _ if pens[0].ops.is_empty() => Change::NoOutline,
                    _ => Change::Same,
                }
            }
            (None, Some(_)) => Change::Added,
            _ => Change::Removed,
        };
        output.push(Difference {
            ch: *ch,
            change,
            a: left,
            b: right,
            delta_em,
        });
    }
    Some(output)
}
pub fn monogram(data: &[u8], index: u32) -> Option<Run> {
    let f = Face::parse(data, index).ok()?;
    let mut r = Run::new(f.units_per_em());
    for c in ['A', 'a'] {
        let id = f.glyph_index(c)?;
        r.push(&f, id, 0, f.glyph_hor_advance(id)? as f32, [0., 0.]);
    }
    Some(r)
}

/// Shared by the CLI and the Changes page. Filtering in the grid never
/// narrows the saved comparison.
pub fn report(
    fonts: &[Font],
    styles: &[Features],
    sample: &str,
    rows: Option<&[Difference]>,
    all: bool,
) -> serde_json::Value {
    let mut report = serde_json::json!({"text":sample,"fonts":fonts.iter().zip(styles).map(|(f,style)|
        serde_json::json!({"info":f.info,"metrics":f.metrics(),"shape":f.shape(sample,style.clone()),"features":style})
    ).collect::<Vec<_>>()});
    if let Some(rows) = rows {
        report["total"] = rows.len().into();
        report["differences"] = serde_json::json!(
            rows.iter()
                .filter(|r| all || !matches!(r.change, Change::Same | Change::NoOutline))
                .collect::<Vec<_>>()
        );
    }
    report
}
pub fn summary(fonts: &[Font; 2], rows: &[Difference]) -> String {
    use std::fmt::Write;
    let mut out = format!(
        "LAMINA   /   Changes\nA   {}\nB   {}\n\n{} encoded characters\n",
        fonts[0].info.name,
        fonts[1].info.name,
        rows.len()
    );
    for kind in [
        Change::Added,
        Change::Removed,
        Change::Outline,
        Change::Spacing,
        Change::Both,
        Change::Same,
        Change::NoOutline,
    ] {
        let _ = writeln!(
            out,
            "{:<20} {}",
            kind.title(),
            rows.iter().filter(|d| d.change == kind).count()
        );
    }
    out.push_str("\nChanges in B relative to A\n");
    for d in rows
        .iter()
        .filter(|r| !matches!(r.change, Change::Same | Change::NoOutline))
    {
        let _ = writeln!(
            out,
            "U+{:04X}  {}  {}  {}",
            d.ch as u32,
            d.ch.escape_debug(),
            d.change.title(),
            d.delta_em
                .map_or_else(String::new, |n| format!("{n:+.5} em"))
        );
    }
    out
}
