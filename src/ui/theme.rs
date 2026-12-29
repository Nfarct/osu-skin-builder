use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Vec2};

pub const APP_BG: Color32 = Color32::from_rgb(16, 16, 20);
pub const SURFACE: Color32 = Color32::from_rgb(27, 27, 32);
pub const SURFACE_SECONDARY: Color32 = Color32::from_rgb(35, 35, 41);
pub const SURFACE_RAISED: Color32 = Color32::from_rgb(43, 43, 51);
pub const DIVIDER: Color32 = Color32::from_rgba_premultiplied(18, 18, 18, 18);
pub const DIVIDER_STRONG: Color32 = Color32::from_rgba_premultiplied(28, 28, 28, 28);
pub const TEXT: Color32 = Color32::from_rgb(247, 246, 248);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(185, 183, 192);
pub const TEXT_TERTIARY: Color32 = Color32::from_rgb(143, 141, 152);
pub const ACCENT: Color32 = Color32::from_rgb(255, 102, 171);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(255, 128, 171);
pub const ACCENT_DEEP: Color32 = Color32::from_rgb(204, 51, 120);
pub const ACCENT_SURFACE: Color32 = Color32::from_rgb(49, 30, 40);
pub const ACCENT_SURFACE_HOVER: Color32 = Color32::from_rgb(62, 35, 48);
pub const VIOLET: Color32 = Color32::from_rgb(154, 123, 255);
pub const SUCCESS: Color32 = Color32::from_rgb(115, 190, 151);
pub const WARNING: Color32 = Color32::from_rgb(224, 187, 112);
pub const ERROR: Color32 = Color32::from_rgb(238, 113, 121);
pub const ON_ACCENT: Color32 = Color32::from_rgb(255, 255, 255);
pub const PREVIEW_DARK: Color32 = Color32::from_rgb(11, 11, 14);
pub const PREVIEW_MEDIUM: Color32 = Color32::from_rgb(64, 65, 72);

pub mod space {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
}

pub mod size {
    pub const HEADER: f32 = 44.0;
    pub const FOOTER: f32 = 48.0;
    pub const NAV_WIDTH: f32 = 64.0;
    pub const LIST_WIDTH: f32 = 300.0;
    pub const NAV_ROW: f32 = 32.0;
    pub const CONTROL: f32 = 28.0;
    pub const CARD: f32 = 68.0;
    pub const THUMBNAIL: f32 = 40.0;
    pub const RADIUS_CARD: u8 = 8;
    pub const RADIUS_CONTROL: u8 = 5;
}

pub mod type_scale {
    pub const TITLE: f32 = 20.0;
    pub const BODY: f32 = 13.5;
    pub const SMALL: f32 = 11.5;
    pub const MONO: f32 = 11.0;
}

pub fn display_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("manrope-semibold".into()))
}

pub fn body_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn mono_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn mix(from: Color32, to: Color32, amount: f32) -> Color32 {
    let t = amount.clamp(0.0, 1.0);
    let channel = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        channel(from.r(), to.r()),
        channel(from.g(), to.g()),
        channel(from.b(), to.b()),
        channel(from.a(), to.a()),
    )
}

pub fn source_colour(id: u64) -> Color32 {
    const COLOURS: [Color32; 6] = [
        ACCENT,
        VIOLET,
        Color32::from_rgb(112, 190, 184),
        Color32::from_rgb(220, 183, 112),
        Color32::from_rgb(126, 163, 216),
        Color32::from_rgb(197, 137, 190),
    ];
    COLOURS[(id.saturating_sub(1) as usize) % COLOURS.len()]
}

pub fn apply(context: &egui::Context) {
    let mut style = (*context.style()).clone();
    style.visuals.dark_mode = true;
    style.visuals.panel_fill = APP_BG;
    style.visuals.window_fill = SURFACE_SECONDARY;
    style.visuals.extreme_bg_color = APP_BG;
    style.visuals.override_text_color = Some(TEXT);
    style.visuals.hyperlink_color = ACCENT;
    style.visuals.faint_bg_color = SURFACE_SECONDARY;
    style.visuals.selection.bg_fill = ACCENT_SURFACE_HOVER;
    style.visuals.selection.stroke = Stroke::new(1.0_f32, TEXT);

    for widget in [
        &mut style.visuals.widgets.noninteractive,
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
        &mut style.visuals.widgets.open,
    ] {
        widget.corner_radius = CornerRadius::same(size::RADIUS_CONTROL);
        widget.bg_stroke = Stroke::NONE;
    }
    style.visuals.widgets.noninteractive.bg_fill = SURFACE;
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    style.visuals.widgets.inactive.bg_fill = SURFACE_SECONDARY;
    style.visuals.widgets.inactive.weak_bg_fill = SURFACE_SECONDARY;
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);
    style.visuals.widgets.hovered.bg_fill = SURFACE_RAISED;
    style.visuals.widgets.hovered.weak_bg_fill = SURFACE_RAISED;
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
    style.visuals.widgets.active.bg_fill = ACCENT_SURFACE;
    style.visuals.widgets.active.weak_bg_fill = ACCENT_SURFACE;
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, ACCENT);
    style.visuals.widgets.open.bg_fill = ACCENT_SURFACE_HOVER;
    style.visuals.widgets.open.weak_bg_fill = ACCENT_SURFACE_HOVER;
    style.visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT);

    style.spacing.item_spacing = Vec2::new(space::SM, space::XS);
    style.spacing.button_padding = Vec2::new(space::SM, space::XS);
    style.spacing.interact_size = Vec2::new(42.0, size::CONTROL);
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.handle_min_length = 28.0;
    style.spacing.menu_margin = egui::Margin::same(space::SM as i8);
    style.spacing.window_margin = egui::Margin::same(space::MD as i8);
    style
        .text_styles
        .insert(TextStyle::Small, body_font(type_scale::SMALL));
    style
        .text_styles
        .insert(TextStyle::Body, body_font(type_scale::BODY));
    style
        .text_styles
        .insert(TextStyle::Button, body_font(type_scale::BODY));
    style
        .text_styles
        .insert(TextStyle::Heading, display_font(type_scale::TITLE));
    style
        .text_styles
        .insert(TextStyle::Monospace, mono_font(type_scale::MONO));
    context.set_style(style);
}
