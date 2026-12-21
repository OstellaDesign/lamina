use lamina::{Features, Font, compare, specimen};
use std::{
    fs::File,
    io::{self, Write},
    path::Path,
    process::ExitCode,
};
const HELP: &str = "proof show SPECIMEN.png|SPECIMEN.svg
proof inspect FONT [--text SAMPLE]
proof compare FONT_A FONT_B [--text SAMPLE] [--all]
proof specimen FONT_A FONT_B OUTPUT.svg|OUTPUT.png [--text SAMPLE]
Flags for each face: --index-a 0 --axis-a wght=700 --no-kern-a --no-liga-a --feature-a smcp=1
Use the -b suffix for the second font. Inspect and compare emit JSON.";
fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let Some(action) = args.next() else {
        println!("{HELP}");
        return Ok(());
    };
    if matches!(action.as_str(), "--help" | "-h") {
        println!("{HELP}");
        return Ok(());
    }
    if action == "show" {
        let file = File::open(args.next().ok_or(HELP)?).map_err(|e| e.to_string())?;
        if args.next().is_some() {
            return Err(HELP.into());
        }
        return serde_json::to_writer_pretty(io::stdout().lock(), &lamina::Specimen::read(file)?)
            .map_err(|e| e.to_string());
    }
    let count = match action.as_str() {
        "inspect" => 1,
        "compare" | "specimen" => 2,
        _ => return Err(HELP.into()),
    };
    let paths = args.by_ref().take(count).collect::<Vec<_>>();
    if paths.len() != count {
        return Err(HELP.into());
    }
    let out = if action == "specimen" {
        Some(args.next().ok_or(HELP)?)
    } else {
        None
    };
    let mut features = [Features::default(), Features::default()];
    let mut indices = [0u32; 2];
    let mut axes = [vec![], vec![]];
    let mut sample = String::from("AV office");
    let mut all = false;
    while let Some(k) = args.next() {
        let slot = usize::from(k.ends_with("-b"));
        if slot >= count {
            return Err(HELP.into());
        }
        let mut value = || args.next().ok_or("Missing value");
        match k.as_str() {
            "--all" => all = true,
            "--text" => sample = value()?,
            "--index-a" | "--index-b" => {
                indices[slot] = value()?.parse().map_err(|_| "Invalid index")?
            }
            "--no-kern-a" | "--no-kern-b" => features[slot].kern = false,
            "--no-liga-a" | "--no-liga-b" => features[slot].liga = false,
            "--feature-a" | "--feature-b" => {
                let pair = value()?;
                let (tag, n) = pair.split_once('=').ok_or("Expected tag=value")?;
                features[slot].set(
                    tag,
                    n.parse()
                        .map_err(|_| "Expected a nonnegative feature value")?,
                )?;
            }
            "--axis-a" | "--axis-b" => axes[slot].push(value()?),
            _ => return Err(format!("Unknown option {k}")),
        }
    }
    if sample.chars().count() > 512 {
        return Err("Sample limited to 512 characters".into());
    }
    let mut fonts = vec![];
    for (i, p) in paths.iter().enumerate() {
        let mut f = Font::open(Path::new(p), indices[i])?;
        for spec in &axes[i] {
            let (key, v) = spec.split_once('=').ok_or("Expected tag=value")?;
            f.set_axis(key, v.parse().map_err(|_| "Expected number")?)?;
        }
        fonts.push(f);
    }
    if let Some(path) = out {
        let svg = match Path::new(&path)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase()
            .as_str()
        {
            "svg" => true,
            "png" => false,
            _ => return Err("Use .svg or .png".into()),
        };
        let bytes = specimen([&fonts[0], &fonts[1]], features, &sample, svg)?;
        let mut file = File::create_new(path).map_err(|e| e.to_string())?;
        return file.write_all(&bytes).map_err(|e| e.to_string());
    }
    let rows = (count == 2).then(|| compare(&fonts[0], &fonts[1], |_, _| true).unwrap());
    let report = lamina::report(&fonts, &features, &sample, rows.as_deref(), all);
    serde_json::to_writer_pretty(io::stdout().lock(), &report).map_err(|e| e.to_string())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
