mod app;
mod audio;
mod danser;
mod icons;
mod intro;
mod motion;
mod preview;
mod preview_audio;
mod preview_session;
mod scale;
mod settings;
mod slider_gl;
mod texture;
mod theme;
mod widgets;

use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

static FONT_INSTALLATIONS: AtomicUsize = AtomicUsize::new(0);

#[cfg(debug_assertions)]
pub fn font_install_count() -> usize {
    FONT_INSTALLATIONS.load(Ordering::Relaxed)
}

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};

pub fn run() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("osu! Skin Builder")
            .with_inner_size(window_size())
            .with_min_inner_size([1024.0, 600.0])
            .with_clamp_size_to_monitor_size(false),
        ..Default::default()
    };
    eframe::run_native(
        "osu! Skin Builder",
        options,
        Box::new(|context| {
            install_fonts(&context.egui_ctx);
            theme::apply(&context.egui_ctx);
            Ok(Box::new(app::SkinBuilderApp::new()))
        }),
    )
}

#[cfg(debug_assertions)]
fn window_size() -> [f32; 2] {
    [
        std::env::var("OSB_WINDOW_WIDTH")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(1440.0),
        std::env::var("OSB_WINDOW_HEIGHT")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(900.0),
    ]
}

#[cfg(not(debug_assertions))]
fn window_size() -> [f32; 2] {
    [1440.0, 900.0]
}

fn install_fonts(context: &egui::Context) {
    FONT_INSTALLATIONS.fetch_add(1, Ordering::Relaxed);
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "manrope-regular".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/Manrope-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "manrope-semibold".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/Manrope-SemiBold.ttf"
        ))),
    );
    fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .expect("default proportional font family")
        .insert(0, "manrope-regular".to_owned());
    fonts.families.insert(
        FontFamily::Name("manrope-semibold".into()),
        vec!["manrope-semibold".to_owned(), "manrope-regular".to_owned()],
    );

    #[cfg(target_os = "windows")]
    let mono_candidates = [r"C:\Windows\Fonts\consola.ttf"];
    #[cfg(target_os = "macos")]
    let mono_candidates = ["/System/Library/Fonts/Menlo.ttc"];
    #[cfg(all(unix, not(target_os = "macos")))]
    let mono_candidates = ["/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"];
    if let Some(bytes) = mono_candidates.iter().find_map(|path| fs::read(path).ok()) {
        fonts.font_data.insert(
            "system-mono".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        fonts
            .families
            .get_mut(&FontFamily::Monospace)
            .expect("default monospace font family")
            .insert(0, "system-mono".to_owned());
    }
    context.set_fonts(fonts);
}
