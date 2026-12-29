use eframe::egui::{self, Align, Id, Layout, Order, RichText, Sense, Stroke, Vec2};
use osu_skin_builder::core::{
    model::{BackgroundMode, PreviewTab},
    registry,
};

use super::{
    super::{
        icons::Icon,
        motion::{Easing, timing},
        preview, theme,
        widgets::{self, ButtonStyle},
    },
    SkinBuilderApp,
};

impl SkinBuilderApp {
    pub(super) fn right_panel(&mut self, context: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::PREVIEW_DARK))
            .show(context, |ui| {
                ui.painter()
                    .rect_filled(ui.max_rect(), 0.0, theme::PREVIEW_DARK);
                let entrance = self.intro_region_progress(3);
                if self.intro_blocks_input() {
                    ui.disable();
                }
                ui.set_opacity(entrance);
                self.preview_toolbar(ui, context);
                self.preview_source_bar(ui, context);
                let real_mode = self.preview_session.state.mode
                    != osu_skin_builder::core::preview_engine::PreviewMode::Layout;
                if self.preview_tab == PreviewTab::Gameplay && real_mode {
                    self.preview_seek_bar(ui, context);
                }
                let transition = self.motion.progress(
                    context,
                    Id::new(("scene", "preview")),
                    timing::PANEL,
                    Easing::EaseOutCubic,
                );
                if !real_mode {
                    self.playback
                        .advance(context, self.project.preview.playback_speed);
                } else {
                    self.preview_session.advance(context);
                }
                // Аудио карты звучит только в реальном предпросмотре на вкладке
                // Gameplay. Позиция и скорость берутся из часов сессии, поэтому
                // seek, пауза, DT/HT/NC и смена реплея не рассинхронизируют звук.
                let audio_on = real_mode && self.preview_tab == PreviewTab::Gameplay;
                let audio_path = audio_on
                    .then(|| self.preview_session.audio_path())
                    .flatten();
                let should_play = audio_on && self.preview_session.state.playing;
                if should_play && audio_path.is_some() && self.audio.is_active() {
                    self.audio.stop();
                }
                self.preview_audio.set_volume(self.settings.preview_volume);
                let audio_pending = self.preview_audio.sync(
                    audio_path.as_deref(),
                    if audio_on {
                        self.preview_session.audio_position_ms()
                    } else {
                        0.0
                    },
                    if audio_on {
                        self.preview_session.audio_speed()
                    } else {
                        1.0
                    },
                    should_play,
                );
                if audio_pending {
                    context.request_repaint_after(std::time::Duration::from_millis(25));
                } else if should_play
                    && !self.preview_audio.is_empty()
                    && let Some(pos_ms) = self.preview_audio.position_ms()
                    && (pos_ms - self.preview_session.audio_position_ms()).abs() <= 140.0
                {
                    self.preview_session.sync_from_audio(pos_ms);
                }
                let scene_rect = ui.available_rect_before_wrap();
                ui.allocate_rect(scene_rect, Sense::hover());
                if let Some(previous) = self.previous_preview_tab.filter(|_| transition < 1.0) {
                    let rect = scene_rect.translate(Vec2::new(-5.0 * (1.0 - transition), 0.0));
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |ui| {
                        ui.set_opacity(entrance * (1.0 - transition));
                        preview::show(
                            ui,
                            context,
                            &self.project,
                            previous,
                            Some(&self.preview_session),
                            &mut self.textures,
                            &mut self.motion,
                            &mut self.playback,
                            self.settings.decorative_effects,
                        );
                    });
                }
                let rect = scene_rect.translate(Vec2::new(6.0 * (1.0 - transition), 0.0));
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |ui| {
                    ui.set_opacity(entrance * transition);
                    preview::show_with_reference(
                        ui,
                        context,
                        &self.project,
                        self.preview_tab,
                        Some(&self.preview_session),
                        &mut self.textures,
                        &mut self.motion,
                        &mut self.playback,
                        self.settings.decorative_effects,
                        Some(&self.reference),
                    );
                });
                if transition >= 1.0 {
                    self.previous_preview_tab = None;
                }
                if self.preview_options_open
                    && scene_rect.width() > 80.0
                    && scene_rect.height() > 80.0
                {
                    let overlay_width = (scene_rect.width() - 24.0).clamp(240.0, 420.0);
                    let pos = egui::pos2(
                        scene_rect.right() - overlay_width - 12.0,
                        scene_rect.top() + 10.0,
                    );
                    egui::Area::new(Id::new("preview_options_overlay"))
                        .order(Order::Foreground)
                        .fixed_pos(pos)
                        .show(context, |ui| {
                            egui::Frame::new()
                                .fill(theme::SURFACE)
                                .stroke(Stroke::new(1.0_f32, theme::DIVIDER_STRONG))
                                .corner_radius(theme::size::RADIUS_CARD)
                                .inner_margin(egui::Margin::same(10))
                                .show(ui, |ui| {
                                    ui.set_min_width(overlay_width - 20.0);
                                    ui.set_max_width(overlay_width - 20.0);
                                    egui::ScrollArea::vertical()
                                        .max_height((scene_rect.height() - 24.0).max(120.0))
                                        .show(ui, |ui| {
                                            self.preview_controls(ui, context);
                                            ui.add_space(6.0);
                                            self.parameter_sources(ui, context);
                                        });
                                });
                        });
                }
            });
    }

    fn preview_toolbar(&mut self, ui: &mut egui::Ui, context: &egui::Context) {
        egui::Frame::new()
            .fill(theme::SURFACE_SECONDARY)
            .stroke(Stroke::new(1.0_f32, theme::DIVIDER))
            .inner_margin(egui::Margin::symmetric(8, 2))
            .show(ui, |ui| {
                let compact = ui.available_width() < 650.0;
                let real_mode = self.preview_session.state.mode
                    != osu_skin_builder::core::preview_engine::PreviewMode::Layout;
                let playing = if real_mode {
                    self.preview_session.state.playing
                } else {
                    self.playback.playing
                };
                ui.horizontal(|ui| {
                    let active = PreviewTab::ALL
                        .iter()
                        .position(|tab| *tab == self.preview_tab)
                        .unwrap_or(0);
                    let controls_width = if self.preview_tab == PreviewTab::Gameplay {
                        if compact { 224.0 } else { 268.0 }
                    } else {
                        34.0
                    };
                    let tabs_width = (ui.available_width() - controls_width - 8.0).max(72.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(tabs_width, 32.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            egui::ScrollArea::horizontal()
                                .id_salt("preview_tabs")
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    let labels: [&str; 6] = if compact {
                                        ["Игра", "Спиннер", "Песни", "Итог", "Пауза", "Моды"]
                                    } else {
                                        [
                                            "Gameplay",
                                            "Spinner",
                                            "Выбор песни",
                                            "Результаты",
                                            "Пауза",
                                            "Моды",
                                        ]
                                    };
                                    if let Some(index) = widgets::tab_bar(
                                        ui,
                                        &mut self.motion,
                                        Id::new("preview_tabs"),
                                        &labels,
                                        active,
                                    ) {
                                        self.previous_preview_tab = Some(self.preview_tab);
                                        self.preview_tab = PreviewTab::ALL[index];
                                        self.motion.restart(context, Id::new(("scene", "preview")));
                                    }
                                });
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::button(
                            ui,
                            &mut self.motion,
                            Id::new("preview_options_toggle"),
                            Some(Icon::Settings),
                            "",
                            if self.preview_options_open {
                                ButtonStyle::AccentSurface
                            } else {
                                ButtonStyle::Ghost
                            },
                            true,
                            Vec2::new(30.0, 30.0),
                        )
                        .on_hover_text("Параметры сцены (фон, CS, Dim, эталон, skin.ini)")
                        .clicked()
                        {
                            self.preview_options_open = !self.preview_options_open;
                        }
                        if self.preview_tab == PreviewTab::Gameplay {
                            if widgets::button(
                                ui,
                                &mut self.motion,
                                Id::new("preview_fit"),
                                Some(Icon::Fit),
                                "",
                                ButtonStyle::Ghost,
                                true,
                                Vec2::new(30.0, 30.0),
                            )
                            .on_hover_text("Вписать сцену")
                            .clicked()
                            {
                                self.playback.zoom = None;
                            }
                            if widgets::button(
                                ui,
                                &mut self.motion,
                                Id::new("preview_zoom_in"),
                                Some(Icon::Add),
                                "",
                                ButtonStyle::Ghost,
                                true,
                                Vec2::new(30.0, 30.0),
                            )
                            .on_hover_text("Увеличить")
                            .clicked()
                            {
                                self.playback.zoom =
                                    Some((self.playback.zoom.unwrap_or(1.0) + 0.15).min(3.0));
                            }
                            if widgets::button(
                                ui,
                                &mut self.motion,
                                Id::new("preview_zoom_out"),
                                None,
                                "−",
                                ButtonStyle::Ghost,
                                true,
                                Vec2::new(30.0, 30.0),
                            )
                            .on_hover_text("Уменьшить")
                            .clicked()
                            {
                                self.playback.zoom =
                                    Some((self.playback.zoom.unwrap_or(1.0) - 0.15).max(0.35));
                            }
                            if !compact {
                                ui.label(
                                    RichText::new(format!(
                                        "{:.0}%",
                                        self.playback.zoom.unwrap_or(1.0) * 100.0
                                    ))
                                    .font(theme::mono_font(11.0))
                                    .color(theme::TEXT_SECONDARY),
                                );
                            }
                            if widgets::button(
                                ui,
                                &mut self.motion,
                                Id::new("preview_replay"),
                                Some(Icon::Replay),
                                "",
                                ButtonStyle::Ghost,
                                true,
                                Vec2::new(30.0, 30.0),
                            )
                            .on_hover_text("Воспроизвести с начала")
                            .clicked()
                            {
                                if real_mode {
                                    self.preview_session.replay_from_start();
                                } else {
                                    self.playback.replay();
                                    self.playback.playing = true;
                                }
                            }
                            if widgets::button(
                                ui,
                                &mut self.motion,
                                Id::new("preview_play_pause"),
                                Some(if playing { Icon::Pause } else { Icon::Play }),
                                "",
                                ButtonStyle::AccentSurface,
                                true,
                                Vec2::new(32.0, 32.0),
                            )
                            .on_hover_text(if playing {
                                "Пауза"
                            } else {
                                "Продолжить"
                            })
                            .clicked()
                            {
                                if real_mode {
                                    self.preview_session.toggle_playing();
                                } else {
                                    self.playback.playing = !self.playback.playing;
                                }
                            }
                        }
                    });
                });
            });
    }

    fn preview_source_bar(&mut self, ui: &mut egui::Ui, _context: &egui::Context) {
        use osu_skin_builder::core::preview_engine::PreviewMode;

        egui::Frame::new()
            .fill(theme::SURFACE_SECONDARY)
            .stroke(Stroke::new(1.0_f32, theme::DIVIDER))
            .inner_margin(egui::Margin::symmetric(8, 2))
            .show(ui, |ui| {
                egui::ScrollArea::horizontal()
                    .id_salt("preview_source_bar")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (mode, label) in [
                                (PreviewMode::Layout, "Макет"),
                                (PreviewMode::Map, "Карта"),
                                (PreviewMode::Replay, "Реплей"),
                            ] {
                                let selected = self.preview_session.state.mode == mode;
                                let hint = match mode {
                                    PreviewMode::Layout => {
                                        "Демонстрационный макет скина: примерные цифры HUD, не данные игры"
                                    }
                                    PreviewMode::Map => {
                                        "Реальный предпросмотр карты: объекты и время из .osu, без выдуманного HUD"
                                    }
                                    PreviewMode::Replay => {
                                        "Карта с курсором и нажатиями из .osr; live score, combo и judgement'ы не выдумываются"
                                    }
                                };
                                if widgets::button(
                                    ui,
                                    &mut self.motion,
                                    Id::new(("preview_mode", label)),
                                    None,
                                    label,
                                    if selected {
                                        ButtonStyle::AccentSurface
                                    } else {
                                        ButtonStyle::Ghost
                                    },
                                    true,
                                    Vec2::new(72.0, 28.0),
                                )
                                .on_hover_text(hint)
                                .clicked()
                                {
                                    if mode == PreviewMode::Map
                                        && self.preview_session.current_map().is_none()
                                    {
                                        self.choose_map();
                                    } else if mode == PreviewMode::Replay
                                        && self.preview_session.replay.is_none()
                                    {
                                        self.choose_replay();
                                    } else {
                                        self.preview_session.set_mode(mode);
                                    }
                                }
                            }
                            widgets::separator(ui);
                            if widgets::button(
                                ui,
                                &mut self.motion,
                                Id::new("open_beatmap"),
                                Some(Icon::File),
                                "Карта",
                                ButtonStyle::Secondary,
                                self.busy.is_none(),
                                Vec2::new(92.0, 28.0),
                            )
                            .on_hover_text("Открыть .osu или .osz")
                            .clicked()
                            {
                                self.choose_map();
                            }
                            let difficulties: Vec<String> = self
                                .preview_session
                                .map_set
                                .as_ref()
                                .map(|set| {
                                    set.maps
                                        .iter()
                                        .map(|map| {
                                            if map.metadata.difficulty_name.is_empty() {
                                                map.md5.chars().take(8).collect()
                                            } else {
                                                map.metadata.difficulty_name.clone()
                                            }
                                        })
                                        .collect()
                                })
                                .unwrap_or_default();
                            if !difficulties.is_empty() {
                                let selected = difficulties
                                    .get(self.preview_session.map_index)
                                    .cloned()
                                    .unwrap_or_default();
                                egui::ComboBox::from_id_salt("beatmap_difficulty")
                                    .selected_text(selected)
                                    .width(150.0)
                                    .show_ui(ui, |ui| {
                                        for (index, name) in difficulties.iter().enumerate() {
                                            if ui
                                                .selectable_label(
                                                    self.preview_session.map_index == index,
                                                    name,
                                                )
                                                .clicked()
                                            {
                                                self.preview_session.select_map(index);
                                            }
                                        }
                                    });
                            }
                            if widgets::button(
                                ui,
                                &mut self.motion,
                                Id::new("open_replay"),
                                Some(Icon::Play),
                                "Реплей",
                                ButtonStyle::Secondary,
                                self.busy.is_none() && self.preview_session.current_map().is_some(),
                                Vec2::new(96.0, 28.0),
                            )
                            .on_hover_text("Открыть .osr")
                            .clicked()
                            {
                                self.choose_replay();
                            }
                            if widgets::button(
                                ui,
                                &mut self.motion,
                                Id::new("replay_library"),
                                Some(Icon::Folder),
                                "",
                                ButtonStyle::Ghost,
                                self.busy.is_none(),
                                Vec2::new(30.0, 28.0),
                            )
                            .on_hover_text("Выбрать папку библиотеки реплеев")
                            .clicked()
                            {
                                self.choose_replay_library();
                            }
                            let (matching, others_count) = self
                                .preview_session
                                .current_map()
                                .map(|map| {
                                    let groups = self
                                        .preview_session
                                        .replay_library
                                        .groups_for_map(map);
                                    (
                                        groups
                                            .matching
                                            .into_iter()
                                            .map(|entry| {
                                                (
                                                    entry.path.clone(),
                                                    entry.display_name.clone(),
                                                    entry.player_name.clone(),
                                                    entry.available,
                                                )
                                            })
                                            .collect::<Vec<_>>(),
                                        groups.others.len(),
                                    )
                                })
                                .unwrap_or_default();
                            if !matching.is_empty() {
                                let selected = self
                                    .preview_session
                                    .replay
                                    .as_ref()
                                    .map(|replay| replay.metadata.player_name.clone())
                                    .unwrap_or_else(|| "Подходящие к карте".into());
                                egui::ComboBox::from_id_salt("matching_replays")
                                    .selected_text(selected)
                                    .width(190.0)
                                    .show_ui(ui, |ui| {
                                        ui.label(
                                            RichText::new("Подходящие к текущей карте")
                                                .font(theme::body_font(10.5))
                                                .color(theme::TEXT_TERTIARY),
                                        );
                                        for (path, display_name, player_name, available) in
                                            matching
                                        {
                                            let label = if available {
                                                format!("{display_name} · {player_name}")
                                            } else {
                                                format!("{display_name} · источник не найден")
                                            };
                                            if ui.selectable_label(false, label).clicked() {
                                                self.spawn_replay(path, false);
                                            }
                                        }
                                    });
                            } else if self.preview_session.current_map().is_some()
                                && self.preview_session.replay.is_none()
                            {
                                ui.label(
                                    RichText::new("Нет совместимых реплеев")
                                        .font(theme::body_font(10.5))
                                        .color(theme::TEXT_TERTIARY),
                                );
                            }
                            if self.preview_session.replay_library.directory.is_some()
                                || !self.preview_session.replay_library.entries.is_empty()
                            {
                                let count = self.preview_session.replay_library.entries.len();
                                if widgets::button(
                                    ui,
                                    &mut self.motion,
                                    Id::new("open_replay_library"),
                                    Some(Icon::Folder),
                                    &format!("Библиотека · {count}"),
                                    ButtonStyle::Ghost,
                                    true,
                                    Vec2::new(132.0, 28.0),
                                )
                                .on_hover_text(format!(
                                    "Всего записей: {count}, других карт: {others_count}"
                                ))
                                .clicked()
                                {
                                    self.replay_library_open = true;
                                }
                            }
                            if self.preview_session.replay_manual {
                                ui.label(
                                    RichText::new(
                                        "Подобрана вручную — синхронизация не гарантирована",
                                    )
                                    .font(theme::body_font(10.5))
                                    .color(theme::WARNING),
                                );
                            }
                        });
                    });
            });
    }

    fn preview_seek_bar(&mut self, ui: &mut egui::Ui, context: &egui::Context) {
        egui::Frame::new()
            .fill(theme::SURFACE)
            .inner_margin(egui::Margin::symmetric(10, 2))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let duration = self.preview_session.duration();
                    let mut time = self.preview_session.state.time as f32;
                    let audio_error = self.preview_audio.error().map(str::to_owned);
                    let audio_hint = match &audio_error {
                        Some(error) => error.clone(),
                        None => match self.preview_session.audio_path() {
                            Some(path) => format!("Аудио: {}", path.display()),
                            None => "У карты не указан AudioFilename".into(),
                        },
                    };
                    ui.label(
                        RichText::new(format!("{:.2} s", time / 1000.0))
                            .font(theme::mono_font(10.5))
                            .color(if audio_error.is_some() {
                                theme::WARNING
                            } else {
                                theme::TEXT_SECONDARY
                            }),
                    )
                    .on_hover_text(audio_hint);
                    let width = (ui.available_width() - 208.0).max(64.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(width, 24.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            if widgets::slider(
                                ui,
                                &mut self.motion,
                                Id::new("real_preview_seek"),
                                &mut time,
                                0.0..=duration.max(1.0) as f32,
                            ) {
                                self.preview_session.seek(f64::from(time));
                            }
                        },
                    );
                    ui.label(
                        RichText::new(format!("{:.2} s", duration / 1000.0))
                            .font(theme::mono_font(10.5))
                            .color(theme::TEXT_TERTIARY),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("{:.0}%", self.settings.preview_volume * 100.0))
                            .font(theme::mono_font(10.5))
                            .color(theme::TEXT_SECONDARY),
                    )
                    .on_hover_text("Громкость музыки карты");
                    let mut vol = self.settings.preview_volume * 100.0;
                    ui.allocate_ui_with_layout(
                        Vec2::new(66.0, 24.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            if widgets::slider(
                                ui,
                                &mut self.motion,
                                Id::new("preview_audio_volume"),
                                &mut vol,
                                0.0..=100.0,
                            ) {
                                self.settings.preview_volume = (vol / 100.0).clamp(0.0, 1.0);
                                self.preview_audio.set_volume(self.settings.preview_volume);
                                self.save_settings(context);
                            }
                        },
                    );
                });
            });
    }

    pub(super) fn preview_controls(&mut self, ui: &mut egui::Ui, context: &egui::Context) {
        let compact = ui.available_width() < 650.0;
        let real_mode = self.preview_session.state.mode
            != osu_skin_builder::core::preview_engine::PreviewMode::Layout;
        egui::Frame::new()
            .fill(theme::SURFACE)
            .inner_margin(egui::Margin::symmetric(10, 5))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Фон")
                            .font(theme::body_font(11.5))
                            .color(theme::TEXT_SECONDARY),
                    );
                    let current = self.project.preview.background;
                    let label = match current {
                        BackgroundMode::Dark => "Тёмный",
                        BackgroundMode::Medium => "Средний",
                        BackgroundMode::Custom => "Свой",
                    };
                    let mut selected = current;
                    widgets::dropdown(
                        ui,
                        &mut self.motion,
                        Id::new("background_mode"),
                        label,
                        None,
                        if compact { 88.0 } else { 116.0 },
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
                                    Id::new(("background_option", text)),
                                    text,
                                    current == mode,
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
                    if selected != current {
                        self.project.preview.background = selected;
                        if selected == BackgroundMode::Custom
                            && self.project.preview.custom_background.is_none()
                        {
                            self.choose_background();
                        }
                    }
                    if self.project.preview.background == BackgroundMode::Custom
                        && widgets::button(
                            ui,
                            &mut self.motion,
                            Id::new("choose_background"),
                            None,
                            if compact { "…" } else { "Выбрать" },
                            ButtonStyle::Ghost,
                            true,
                            Vec2::new(if compact { 30.0 } else { 68.0 }, 30.0),
                        )
                        .clicked()
                    {
                        self.choose_background();
                    }
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("CS")
                            .font(theme::mono_font(11.0))
                            .color(theme::TEXT_SECONDARY),
                    );
                    let map_cs = self
                        .preview_session
                        .current_map()
                        .filter(|_| real_mode)
                        .map(|map| map.difficulty.circle_size);
                    if let Some(circle_size) = map_cs {
                        ui.label(
                            RichText::new(format!("{circle_size:.1}"))
                                .font(theme::mono_font(11.0))
                                .color(theme::TEXT),
                        );
                    } else {
                        ui.allocate_ui_with_layout(
                            Vec2::new(if compact { 64.0 } else { 154.0 }, 28.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                widgets::slider(
                                    ui,
                                    &mut self.motion,
                                    Id::new("circle_size"),
                                    &mut self.project.preview.circle_size,
                                    0.0..=10.0,
                                );
                            },
                        );
                    }
                    ui.label(
                        RichText::new("Dim")
                            .font(theme::mono_font(11.0))
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.allocate_ui_with_layout(
                        Vec2::new(if compact { 60.0 } else { 142.0 }, 28.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let mut dim = self.project.preview.background_dim * 100.0;
                            if widgets::slider(
                                ui,
                                &mut self.motion,
                                Id::new("background_dim"),
                                &mut dim,
                                0.0..=100.0,
                            ) {
                                self.project.preview.background_dim = dim / 100.0;
                            }
                        },
                    );
                    let speed_half = if real_mode {
                        self.preview_session.state.speed < 0.75
                    } else {
                        self.project.preview.playback_speed < 0.75
                    };
                    if widgets::button(
                        ui,
                        &mut self.motion,
                        Id::new("preview_speed"),
                        None,
                        if speed_half { "0.5×" } else { "1×" },
                        ButtonStyle::Secondary,
                        true,
                        Vec2::new(if compact { 46.0 } else { 54.0 }, 30.0),
                    )
                    .on_hover_text("Скорость демонстрации")
                    .clicked()
                    {
                        if real_mode {
                            self.preview_session.state.speed = if speed_half { 1.0 } else { 0.5 };
                        } else {
                            self.project.preview.playback_speed =
                                if speed_half { 1.0 } else { 0.5 };
                        }
                    }
                    if widgets::button(
                        ui,
                        &mut self.motion,
                        Id::new("preview_reference_toggle"),
                        None,
                        "Эталон",
                        if self.reference.enabled {
                            ButtonStyle::AccentSurface
                        } else {
                            ButtonStyle::Secondary
                        },
                        true,
                        Vec2::new(if compact { 58.0 } else { 66.0 }, 30.0),
                    )
                    .on_hover_text("Сравнить с эталонным скриншотом из игры")
                    .clicked()
                    {
                        self.reference.open = !self.reference.open;
                    }
                });
                if !compact {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("danser:")
                                .font(theme::body_font(11.0))
                                .color(theme::TEXT_SECONDARY),
                        );
                        let danser_label = self
                            .settings
                            .danser_path
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .and_then(|n| n.to_str())
                            .unwrap_or("Выбрать danser-cli.exe…");
                        if widgets::button(
                            ui,
                            &mut self.motion,
                            Id::new("pick_danser_exe"),
                            Some(Icon::Folder),
                            danser_label,
                            ButtonStyle::Ghost,
                            true,
                            Vec2::new(150.0, 26.0),
                        )
                        .clicked()
                            && let Some(path) = rfd::FileDialog::new()
                                .set_title("Выберите danser-cli.exe")
                                .add_filter("Executable", &["exe"])
                                .pick_file()
                        {
                            self.settings.danser_path = Some(path);
                            self.save_settings(context);
                        }
                        let has_danser = self.settings.resolved_danser_path().is_some();
                        if !has_danser {
                            ui.label(
                                RichText::new("нет danser-cli")
                                    .font(theme::body_font(11.0))
                                    .color(theme::WARNING),
                            )
                            .on_hover_text(
                                "Укажите путь к danser-cli.exe. Обычно это E:\\danser\\danser-cli.exe.",
                            );
                        }
                        if widgets::button(
                            ui,
                            &mut self.motion,
                            Id::new("danser_snap_frame"),
                            None,
                            "Кадр danser",
                            ButtonStyle::Secondary,
                            has_danser && self.busy.is_none() && real_mode,
                            Vec2::new(96.0, 26.0),
                        )
                        .on_hover_text("Снять точный кадр через danser-cli (-ss)")
                        .clicked()
                            && let Some(danser_exe) = self.settings.resolved_danser_path()
                        {
                            let project = self.project.clone();
                            let map_md5 = self
                                .preview_session
                                .current_map()
                                .map(|m| m.md5.clone());
                            let replay_path = self.preview_session.replay_path.clone();
                            let time_sec = self.preview_session.state.time / 1000.0;
                            let sender = self.sender.clone();
                            self.busy = Some("Рендер кадра danser…");
                            std::thread::spawn(move || {
                                let res = super::super::danser::export_skin_to_danser(
                                    &project,
                                    &danser_exe,
                                )
                                .and_then(|skin| {
                                    super::super::danser::render_danser_screenshot(
                                        &danser_exe,
                                        map_md5.as_deref(),
                                        replay_path.as_deref(),
                                        time_sec,
                                        &skin,
                                    )
                                });
                                let _ = sender.send(super::Message::DanserFrameReady(res));
                            });
                        }
                        if widgets::button(
                            ui,
                            &mut self.motion,
                            Id::new("danser_launch_live"),
                            Some(Icon::Play),
                            "Запустить danser",
                            ButtonStyle::Ghost,
                            has_danser && self.busy.is_none() && real_mode,
                            Vec2::new(124.0, 26.0),
                        )
                        .on_hover_text("Открыть активную карту/реплей в отдельном окне danser")
                        .clicked()
                            && let Some(danser_exe) = self.settings.resolved_danser_path()
                        {
                            let project = self.project.clone();
                            let map_md5 = self
                                .preview_session
                                .current_map()
                                .map(|m| m.md5.clone());
                            let replay_path = self.preview_session.replay_path.clone();
                            let sender = self.sender.clone();
                            self.busy = Some("Запуск danser…");
                            std::thread::spawn(move || {
                                let res = super::super::danser::export_skin_to_danser(
                                    &project,
                                    &danser_exe,
                                )
                                .and_then(|skin| {
                                    super::super::danser::launch_danser_live(
                                        &danser_exe,
                                        map_md5.as_deref(),
                                        replay_path.as_deref(),
                                        &skin,
                                    )
                                });
                                let _ = sender.send(super::Message::DanserLaunched(res));
                            });
                        }
                    });
                }
                if self.reference.open {
                    self.reference_comparison_panel(ui, context);
                }
                if self.preview_tab == PreviewTab::Gameplay && !real_mode {
                    ui.horizontal(|ui| {
                        for (id, label, value) in [
                            (
                                "preview_approach",
                                "Approach circles",
                                self.project.preview.show_approach,
                            ),
                            (
                                "preview_slider",
                                "Слайдер",
                                self.project.preview.show_slider,
                            ),
                            ("preview_hud", "HUD", self.project.preview.show_hud),
                        ] {
                            if widgets::toggle(ui, &mut self.motion, Id::new(id), value, label)
                                .clicked()
                            {
                                match id {
                                    "preview_approach" => {
                                        self.project.preview.show_approach = !value
                                    }
                                    "preview_slider" => self.project.preview.show_slider = !value,
                                    _ => self.project.preview.show_hud = !value,
                                }
                            }
                        }
                        if !compact {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new("Приблизительный preview")
                                        .font(theme::body_font(10.5))
                                        .color(theme::TEXT_TERTIARY),
                                );
                            });
                        }
                    });
                }
            });
    }

    pub(super) fn parameter_sources(&mut self, ui: &mut egui::Ui, context: &egui::Context) {
        let selected = [
            registry::INI_GENERAL,
            registry::INI_COLOURS,
            registry::INI_HIT_CIRCLE,
            "default",
            "normal-hitnormal",
        ]
        .iter()
        .filter(|id| self.project.selections.contains_key(**id))
        .count();
        egui::CollapsingHeader::new(
            RichText::new(format!("Источники параметров · {selected}"))
                .font(theme::body_font(theme::type_scale::BODY)),
        )
        .default_open(false)
        .show(ui, |ui| {
            ui.add_space(6.0);
            self.parameter_selector(ui, context, registry::INI_GENERAL, "skin.ini");
            self.parameter_selector(ui, context, registry::INI_COLOURS, "Combo colours");
            self.parameter_selector(ui, context, registry::INI_HIT_CIRCLE, "Hitcircle");
            self.parameter_selector(ui, context, "default", "Цифры");
            self.parameter_selector(ui, context, "normal-hitnormal", "Хитсаунд");
        });
    }

    fn parameter_selector(
        &mut self,
        ui: &mut egui::Ui,
        context: &egui::Context,
        element_id: &'static str,
        label: &str,
    ) {
        let Some(element) = registry::element_by_id(element_id) else {
            return;
        };
        let sources: Vec<_> = self
            .project
            .sources
            .iter()
            .filter(|source| registry::resolve(source, element).available)
            .map(|source| (source.id, source.name.clone()))
            .collect();
        let current = self.project.selections.get(element_id).copied();
        let selected_text = current
            .and_then(|id| self.project.source(id))
            .map(|source| source.name.clone())
            .unwrap_or_else(|| "Не выбрано".into());
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(112.0, 32.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(label)
                                .font(theme::body_font(theme::type_scale::SMALL))
                                .color(theme::TEXT_SECONDARY),
                        )
                        .truncate(),
                    );
                },
            );
            let width = (ui.available_width() - 4.0).max(130.0);
            let mut choice = None;
            widgets::dropdown(
                ui,
                &mut self.motion,
                Id::new(("parameter", element_id)),
                selected_text.clone(),
                current.map(theme::source_colour),
                width,
                true,
                |ui, motion| {
                    if widgets::menu_item(
                        ui,
                        motion,
                        Id::new(("parameter_none", element_id)),
                        "Не выбрано",
                        current.is_none(),
                        true,
                        None,
                    )
                    .clicked()
                    {
                        choice = Some(None);
                    }
                    for (id, name) in &sources {
                        if widgets::menu_item(
                            ui,
                            motion,
                            Id::new(("parameter_source", element_id, id)),
                            name,
                            current == Some(*id),
                            true,
                            Some(theme::source_colour(*id)),
                        )
                        .clicked()
                        {
                            choice = Some(Some(*id));
                        }
                    }
                },
            )
            .on_hover_text(selected_text);
            if let Some(choice) = choice {
                self.select_source(context, element_id, choice);
            }
        });
        ui.add_space(4.0);
    }
}
