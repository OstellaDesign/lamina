#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod studio;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let start = studio::Startup::load();
    let (viewport, centered) = start.viewport(
        egui::ViewportBuilder::default()
            .with_decorations(!cfg!(windows))
            .with_inner_size([1280., 864.])
            .with_min_inner_size([960., 680.])
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/lamina.png"))
                    .expect("LAMINA icon"),
            ),
    );
    let options = eframe::NativeOptions {
        viewport,
        centered,
        ..Default::default()
    };
    eframe::run_native(
        "LAMINA   ·   Type Studio",
        options,
        Box::new(|cc| {
            Ok(Box::new(studio::Studio::launch(
                &cc.egui_ctx,
                start,
                std::env::args_os().skip(1).map(std::path::PathBuf::from),
            )))
        }),
    )
}
