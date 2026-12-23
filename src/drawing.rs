use super::{Features, Font, MONO, Op, Run, SANS};
use std::fmt::Write;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

fn path(run: &Run) -> Option<tiny_skia::Path> {
    let mut path = PathBuilder::new();
    for op in &run.ops {
        match *op {
            Op::Move([x, y]) => path.move_to(x, y),
            Op::Line([x, y]) => path.line_to(x, y),
            Op::Quad([a, b], [x, y]) => path.quad_to(a, b, x, y),
            Op::Cubic([a, b], [c, d], [x, y]) => path.cubic_to(a, b, c, d, x, y),
            Op::Close => path.close(),
        }
    }
    path.finish()
}
fn draw(pix: &mut Pixmap, run: &Run, origin: [f32; 2], size: f32, ink: [u8; 4]) {
    if let Some(path) = path(run) {
        let s = size / run.upem;
        let mut paint = Paint::default();
        let [r, g, b, a] = ink;
        paint.set_color_rgba8(r, g, b, a);
        pix.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::from_row(s, 0., 0., -s, origin[0], origin[1]),
            None,
        )
    }
}
/// Render transparent premultiplied RGBA, with a baseline in pixels.
pub fn raster(run: &Run, extent: [u32; 2], origin: [f32; 2], size: f32) -> Vec<u8> {
    let mut pix = Pixmap::new(extent[0], extent[1]).expect("positive viewport");
    draw(&mut pix, run, origin, size, [255; 4]);
    pix.take()
}

struct Sheet {
    svg: String,
    pix: Option<Pixmap>,
}
use ferrugo_chrome::chromatica::{self as c, rgba};

const PAPER: [u8; 4] = rgba(c::LIGHT_INSTRUMENT_PANEL);
const INK: [u8; 4] = rgba(c::LIGHT_INSTRUMENT_INK);
const SUB: [u8; 4] = rgba(c::OBOLUS);
fn hex(c: [u8; 4]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}
fn fit_em(run: &Run, em: f32, width: f32) -> f32 {
    let [l, lo, r, hi] = run.bounds.unwrap_or([0.; 4]);
    em.min(width * run.upem / (r.max(run.advance) - l.min(0.)).max(1.))
        .min(em * run.upem / hi.max(1.))
        .min(em * 0.36 * run.upem / (-lo).max(1.))
}

impl Sheet {
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: [u8; 4]) {
        if let Some(pix) = self.pix.as_mut() {
            let mut paint = Paint::default();
            paint.set_color_rgba8(c[0], c[1], c[2], 255);
            pix.fill_rect(
                Rect::from_xywh(x, y, w, h).unwrap(),
                &paint,
                Transform::identity(),
                None,
            );
        } else {
            let _ = write!(
                self.svg,
                "<rect x='{x}' y='{y}' width='{w}' height='{h}' fill='{}'/>",
                hex(c)
            );
        }
    }
    fn text(&mut self, run: &Run, x: f32, y: f32, em: f32, width: f32, c: [u8; 4]) {
        self.draw_line(run, x, y, fit_em(run, em, width), c);
    }
    fn draw_line(&mut self, run: &Run, x: f32, y: f32, em: f32, c: [u8; 4]) {
        let l = run.bounds.map_or(0., |b| b[0]);
        let s = em / run.upem;
        let x = x - l.min(0.) * s;
        if let Some(pix) = self.pix.as_mut() {
            draw(pix, run, [x, y], em, c);
            return;
        }
        let _ = write!(
            self.svg,
            "<path fill='{}' transform='translate({x} {y}) scale({s} -{s})' d='",
            hex(c)
        );
        for op in &run.ops {
            let _ = match *op {
                Op::Move([x, y]) => write!(self.svg, "M{x} {y}"),
                Op::Line([x, y]) => write!(self.svg, "L{x} {y}"),
                Op::Quad([a, b], [x, y]) => write!(self.svg, "Q{a} {b} {x} {y}"),
                Op::Cubic([a, b], [c, d], [x, y]) => write!(self.svg, "C{a} {b} {c} {d} {x} {y}"),
                Op::Close => write!(self.svg, "Z"),
            };
        }
        self.svg.push_str("'/>");
    }
}
/// A paired specimen with shared type scales. SVG contains paths, no font files.
pub fn specimen(
    fonts: [&Font; 2],
    features: [Features; 2],
    sample: &str,
    svg: bool,
) -> Result<Vec<u8>, String> {
    let metadata = crate::Specimen::record(fonts, &features, sample)?;
    let ui = Font::parse(SANS.into(), 0)?;
    let mono = Font::parse(MONO.into(), 0)?;
    let label = |s: &str| mono.shape(s, Features::default());
    let mut sheet=Sheet{svg:"<svg xmlns='http://www.w3.org/2000/svg' width='1800' height='2400' viewBox='0 0 1800 2400'>".into(),pix:if svg{None}else{Pixmap::new(1800,2400)}};
    if let Some(pix) = sheet.pix.as_mut() {
        pix.fill(Color::WHITE)
    } else {
        sheet.svg.push_str(&crate::Specimen::svg(&metadata));
    }
    sheet.rect(0., 0., 1800., 2400., PAPER);
    sheet.text(
        &label("L A M I N A    /    TYPE SPECIMEN"),
        104.,
        112.,
        26.,
        1000.,
        INK,
    );
    sheet.text(&label("A  +  B     01 / 01"), 1360., 112., 24., 336., SUB);
    let lines = [
        (sample, 260., 405.),
        ("ABCDEFGHIJKLMNOPQRSTUVWXYZ", 74., 620.),
        ("abcdefghijklmnopqrstuvwxyz", 74., 746.),
        ("0123456789    &  ?  !   @   #   %   /   +   =", 64., 864.),
        (
            "AV  To  Wa  Yo   /   office  affinity  flint  ffi",
            56.,
            976.,
        ),
    ];
    let runs = lines.map(|(s, em, y)| {
        let pair = [
            fonts[0].shape(s, features[0].clone()),
            fonts[1].shape(s, features[1].clone()),
        ];
        let size = pair.iter().map(|r| fit_em(r, em, 1580.)).fold(em, f32::min);
        (pair, size, y)
    });
    for i in 0..2 {
        let top = 174. + i as f32 * 1075.;
        let mark = [rgba(c::ACHERON), rgba(c::AURUM_IGNIS)][i];
        let f = fonts[i];
        let opt = &features[i];
        sheet.rect(104., top, 1592., 2., INK);
        sheet.rect(104., top, 74., 7., mark);
        sheet.text(
            &label(if i == 0 { "A" } else { "B" }),
            104.,
            top + 76.,
            40.,
            66.,
            mark,
        );
        sheet.text(
            &ui.shape(&f.info.name, Features::default()),
            184.,
            top + 76.,
            52.,
            1050.,
            INK,
        );
        sheet.text(
            &label(&format!(
                "{} UPM   /   {} GLYPHS",
                f.info.upem, f.info.glyphs
            )),
            1256.,
            top + 76.,
            23.,
            440.,
            SUB,
        );
        let axis = f
            .info
            .axes
            .iter()
            .map(|a| format!("{} {:.1}", a.tag, a.value))
            .collect::<Vec<_>>()
            .join("   ");
        let yn = |b| if b { "on" } else { "off" };
        sheet.text(
            &label(&format!(
                "kern {}    liga {}     {}     {}",
                yn(opt.kern),
                yn(opt.liga),
                format_args!(
                    "{}    {}",
                    opt.tags
                        .iter()
                        .map(|(k, n)| format!("{k}={n}"))
                        .collect::<Vec<_>>()
                        .join(" "),
                    axis
                ),
                f.info.version
            )),
            184.,
            top + 127.,
            23.,
            1510.,
            SUB,
        );
        for (pair, size, y) in &runs {
            sheet.draw_line(&pair[i], 104., top + y, *size, INK);
        }
        sheet.rect(104., top + 541., 1592., 2., rgba(c::ASPHODEL));
    }
    sheet.rect(104., 2288., 1592., 2., INK);
    sheet.text(
        &label("LAMINA     /     SHAPED OUTLINES"),
        104.,
        2352.,
        21.,
        960.,
        SUB,
    );
    if let Some(pix) = sheet.pix {
        crate::Specimen::png(&pix, metadata).map_err(|e| e.to_string())
    } else {
        sheet.svg.push_str("</svg>");
        Ok(sheet.svg.into_bytes())
    }
}
pub fn wireframe(run: &Run, extent: [u32; 2], origin: [f32; 2], size: f32) -> Vec<u8> {
    let mut pix = Pixmap::new(extent[0], extent[1]).expect("positive viewport");
    let s = size / run.upem;
    if let Some(p) = path(run)
        .and_then(|p| p.transform(Transform::from_row(s, 0., 0., -s, origin[0], origin[1])))
    {
        let mut ink = Paint::default();
        ink.set_color(Color::WHITE);
        let stroke = tiny_skia::Stroke {
            width: 1.7,
            ..Default::default()
        };
        pix.stroke_path(&p, &ink, &stroke, Transform::identity(), None);
    }
    pix.take()
}
