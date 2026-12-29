use eframe::egui::{self, Align, Color32, Id, Layout, RichText, Sense, Stroke, Vec2};
use osu_skin_builder::core::model::BackgroundMode;

use super::{
    super::{
        icons::Icon,
        intro::Intro,
        motion::{Easing, Motion, timing},
        scale, theme,
        widgets::{self, ButtonStyle},
    },
    SkinBuilderApp, choose_background_path,
};

impl SkinBuilderApp {
    pub(super) fn settings_drawer(&mut self, context: &egui::Context) {
        let openness = self.motion.value(
            context,
            Id::new("settings_drawer_openness"),
            if self.settings_open { 1.0 } else { 0.0 },
            timing::PANEL,
            Easing::EaseOutCubic,
        );
        if openness <= 0.001 {
            return;
        }
        let screen = context.screen_rect();
        egui::Area::new(Id::new("settings_scrim"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(context, |ui| {
                let response = ui.allocate_rect(screen, Sense::click());
                ui.painter().rect_filled(
                    screen,
                    0.0,
                    Color32::from_black_alpha((openness * 85.0) as u8),
                );
                if response.clicked() {
                    self.settings_open = false;
                }
            });
        let width = 320.0_f32.min(screen.width() - 24.0);
        let height = screen.height();
        let position = egui::pos2(
            screen.right() - width + (1.0 - openness) * 16.0,
            screen.top(),
        );
        let mut changed = false;
        let mut replay_intro = false;
        egui::Area::new(Id::new("settings_drawer"))
            .order(egui::Order::Foreground)
            .fixed_pos(position)
            .show(context, |ui| {
                ui.set_opacity(openness);
                egui::Frame::new()
                    .fill(theme::SURFACE)
                    .stroke(Stroke::new(1.0_f32, theme::DIVIDER_STRONG))
                    .inner_margin(egui::Margin::symmetric(theme::space::MD as i8, 0))
                    .show(ui, |ui| {
                        ui.set_width(width - 24.0);
                        ui.set_height(height);
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(width - 24.0, 44.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new("Настройки").font(theme::display_font(17.0)),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if widgets::button(
                                            ui,
                                            &mut self.motion,
                                            Id::new("close_settings"),
                                            Some(Icon::Close),
                                            "",
                                            ButtonStyle::Ghost,
                                            true,
                                            Vec2::new(28.0, 28.0),
                                        )
                                        .clicked()
                                        {
                                            self.settings_open = false;
                                        }
                                    });
                                },
                            );
                        });
                        widgets::separator(ui);
                        egui::ScrollArea::vertical()
                            .id_salt("application_settings_scroll")
                            .max_height(height - 96.0)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.add_space(theme::space::MD);
                                settings_heading(ui, "Оформление");
                                ui.label(
                                    RichText::new("Масштаб интерфейса")
                                        .color(theme::TEXT_SECONDARY),
                                );
                                let mut scale = self.settings.interface_scale * 100.0;
                                if widgets::slider(
                                    ui,
                                    &mut self.motion,
                                    Id::new("settings_scale"),
                                    &mut scale,
                                    80.0..=150.0,
                                ) {
                                    self.settings.interface_scale = scale / 100.0;
                                    self.ui_scale.request(self.settings.interface_scale);
                                    changed = true;
                                }
                                ui.add_space(theme::space::XS);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = theme::space::XS;
                                    let width = ((ui.available_width() - 20.0) / 6.0).max(36.0);
                                    for preset in scale::PRESETS {
                                        let selected =
                                            (self.settings.interface_scale - preset).abs() < 0.001;
                                        if widgets::button(
                                            ui,
                                            &mut self.motion,
                                            Id::new((
                                                "settings_scale_preset",
                                                (preset * 100.0) as u32,
                                            )),
                                            None,
                                            format!("{:.0}%", preset * 100.0),
                                            if selected {
                                                ButtonStyle::AccentSurface
                                            } else {
                                                ButtonStyle::Ghost
                                            },
                                            true,
                                            Vec2::new(width, 26.0),
                                        )
                                        .clicked()
                                        {
                                            self.settings.interface_scale = preset;
                                            self.ui_scale.set_immediate(preset);
                                            changed = true;
                                        }
                                    }
                                });
                                changed |= setting_toggle(
                                    ui,
                                    &mut self.motion,
                                    "settings_reduced",
                                    &mut self.settings.reduced_motion,
                                    "Уменьшить анимации",
                                );
                                changed |= setting_toggle(
                                    ui,
                                    &mut self.motion,
                                    "settings_show_intro",
                                    &mut self.settings.show_intro,
                                    "Показывать заставку при запуске",
                                );
                                if widgets::button(
                                    ui,
                                    &mut self.motion,
                                    Id::new("replay_intro"),
                                    Some(Icon::Replay),
                                    "Повторить заставку",
                                    ButtonStyle::Secondary,
                                    true,
                                    Vec2::new(ui.available_width(), 28.0),
                                )
                                .clicked()
                                {
                                    replay_intro = true;
                                }
                                if widgets::button(
                                    ui,
                                    &mut self.motion,
                                    Id::new("reset_appearance"),
                                    None,
                                    "Сбросить оформление",
                                    ButtonStyle::Ghost,
                                    true,
                                    Vec2::new(ui.available_width(), 30.0),
                                )
                                .clicked()
                                {
                                    self.settings.interface_scale = 1.0;
                                    self.settings.reduced_motion = false;
                                    self.settings.show_intro = true;
                                    self.settings.decorative_effects = true;
                                    self.ui_scale.set_immediate(1.0);
                                    changed = true;
                                }
                                ui.add_space(theme::space::MD);
                                settings_heading(ui, "Предпросмотр");
                                ui.label(
                                    RichText::new("Фон по умолчанию").color(theme::TEXT_SECONDARY),
                                );
                                let background = self.settings.preview.background;
                                let mut selected = background;
                                widgets::dropdown(
                                    ui,
                                    &mut self.motion,
                                    Id::new("settings_background"),
                                    match background {
                                        BackgroundMode::Dark => "Тёмный",
                                        BackgroundMode::Medium => "Средний",
                                        BackgroundMode::Custom => "Свой",
                                    },
                                    None,
                                    ui.available_width(),
                                    true,
                                    |ui, motion| {
                                        for (mode, text) in [
                                            (BackgroundMode::Dark, "Тёмный"),
                                            (BackgroundMode::Medium, "Средний"),
                                            (BackgroundMode::Custom, "Свой"),
                                        ] {
                                            if widgets::menu_item(
                                                ui,
                                                motion,
                                                Id::new(("settings_background", text)),
                                                text,
                                                background == mode,
                                                true,
                                                None,
                                            )
                                            .clicked()
                                            {
                                                selected = mode;
                                            }
                                        }
                                    },
                                );
                                if selected != background {
                                    self.settings.preview.background = selected;
                                    changed = true;
                                }
                                if selected == BackgroundMode::Custom
                                    && widgets::button(
                                        ui,
                                        &mut self.motion,
                                        Id::new("settings_choose_background"),
                                        Some(Icon::Image),
                                        "Выбрать изображение",
                                        ButtonStyle::Secondary,
                                        true,
                                        Vec2::new(ui.available_width(), 28.0),
                                    )
                                    .clicked()
                                    && let Some(path) = choose_background_path()
                                {
                                    self.settings.preview.custom_background = Some(path);
                                    changed = true;
                                }
                                ui.label(
                                    RichText::new("Затемнение фона").color(theme::TEXT_SECONDARY),
                                );
                                let mut dim = self.settings.preview.background_dim * 100.0;
                                if widgets::slider(
                                    ui,
                                    &mut self.motion,
                                    Id::new("settings_dim"),
                                    &mut dim,
                                    0.0..=100.0,
                                ) {
                                    self.settings.preview.background_dim = dim / 100.0;
                                    changed = true;
                                }
                                ui.label(
                                    RichText::new("CS по умолчанию").color(theme::TEXT_SECONDARY),
                                );
                                changed |= widgets::slider(
                                    ui,
                                    &mut self.motion,
                                    Id::new("settings_cs"),
                                    &mut self.settings.preview.circle_size,
                                    0.0..=10.0,
                                );
                                changed |= setting_toggle(
                                    ui,
                                    &mut self.motion,
                                    "settings_approach",
                                    &mut self.settings.preview.show_approach,
                                    "Approach circles",
                                );
                                changed |= setting_toggle(
                                    ui,
                                    &mut self.motion,
                                    "settings_slider",
                                    &mut self.settings.preview.show_slider,
                                    "Слайдер",
                                );
                                changed |= setting_toggle(
                                    ui,
                                    &mut self.motion,
                                    "settings_hud",
                                    &mut self.settings.preview.show_hud,
                                    "HUD",
                                );
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new("danser-cli.exe").color(theme::TEXT_SECONDARY),
                                );
                                let danser_label = self
                                    .settings
                                    .danser_path
                                    .as_ref()
                                    .map(|path| path.display().to_string())
                                    .unwrap_or_else(|| r"E:\danser\danser-cli.exe".into());
                                if widgets::button(
                                    ui,
                                    &mut self.motion,
                                    Id::new("settings_pick_danser"),
                                    Some(Icon::Folder),
                                    danser_label,
                                    ButtonStyle::Secondary,
                                    true,
                                    Vec2::new(ui.available_width(), 28.0),
                                )
                                .clicked()
                                    && let Some(path) = rfd::FileDialog::new()
                                        .set_title("Выберите danser-cli.exe")
                                        .add_filter("Executable", &["exe"])
                                        .pick_file()
                                {
                                    self.settings.danser_path = Some(path);
                                    changed = true;
                                }
                                if !self
                                    .settings
                                    .danser_path
                                    .as_ref()
                                    .is_some_and(|path| path.is_file())
                                {
                                    ui.label(
                                        RichText::new(
                                            "danser не найден. Укажите danser-cli.exe, обычно E:\\danser\\danser-cli.exe.",
                                        )
                                        .font(theme::body_font(11.0))
                                        .color(theme::WARNING),
                                    );
                                }
                                let half = self.settings.preview.playback_speed < 0.75;
                                if widgets::button(
                                    ui,
                                    &mut self.motion,
                                    Id::new("settings_speed"),
                                    None,
                                    format!(
                                        "Скорость демонстрации: {}",
                                        if half { "0.5×" } else { "1×" }
                                    ),
                                    ButtonStyle::Secondary,
                                    true,
                                    Vec2::new(ui.available_width(), 28.0),
                                )
                                .clicked()
                                {
                                    self.settings.preview.playback_speed =
                                        if half { 1.0 } else { 0.5 };
                                    changed = true;
                                }
                                ui.add_space(theme::space::MD);
                                settings_heading(ui, "Производительность");
                                changed |= setting_toggle(
                                    ui,
                                    &mut self.motion,
                                    "settings_effects",
                                    &mut self.settings.decorative_effects,
                                    "Дополнительные эффекты preview",
                                );
                                ui.label(
                                    RichText::new("Cursor trail и дополнительные slider points")
                                        .font(theme::body_font(10.5))
                                        .color(theme::TEXT_TERTIARY),
                                );
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "Текстур в кэше: {}",
                                            self.textures.len()
                                        ))
                                        .color(theme::TEXT_SECONDARY),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if widgets::button(
                                            ui,
                                            &mut self.motion,
                                            Id::new("clear_texture_cache"),
                                            None,
                                            "Очистить кэш",
                                            ButtonStyle::Ghost,
                                            self.textures.len() > 0,
                                            Vec2::new(112.0, 30.0),
                                        )
                                        .clicked()
                                        {
                                            self.textures.clear();
                                        }
                                    });
                                });
                                ui.add_space(theme::space::MD);
                            });
                        widgets::separator(ui);
                        ui.allocate_ui_with_layout(
                            Vec2::new(width - 24.0, 44.0),
                            Layout::right_to_left(Align::Center),
                            |ui| {
                                if widgets::button(
                                    ui,
                                    &mut self.motion,
                                    Id::new("settings_done"),
                                    None,
                                    "Готово",
                                    ButtonStyle::Secondary,
                                    true,
                                    Vec2::new(88.0, 28.0),
                                )
                                .clicked()
                                {
                                    self.settings_open = false;
                                }
                            },
                        );
                    });
            });
        if changed {
            self.project.preview = self.settings.preview.clone();
            self.motion.set_reduced_motion(self.settings.reduced_motion);
            if self.settings.reduced_motion {
                self.playback.playing = false;
            }
            self.save_settings(context);
        }
        if replay_intro {
            self.settings_open = false;
            self.intro = Some(Intro::new(self.settings.reduced_motion));
        }
    }
}

fn settings_heading(ui: &mut egui::Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .font(theme::display_font(14.0))
            .color(theme::TEXT),
    );
    ui.add_space(4.0);
    widgets::separator(ui);
    ui.add_space(8.0);
}

fn setting_toggle(
    ui: &mut egui::Ui,
    motion: &mut Motion,
    id: &'static str,
    value: &mut bool,
    label: &str,
) -> bool {
    if widgets::toggle(ui, motion, Id::new(id), *value, label).clicked() {
        *value = !*value;
        true
    } else {
        false
    }
}
