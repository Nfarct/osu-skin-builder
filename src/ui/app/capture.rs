use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use eframe::egui::{
    self, ColorImage, Id, UserData, ViewportCommand, containers::panel::PanelState,
};
use osu_skin_builder::core::{
    model::{Category, PreviewTab},
    registry,
};

use super::{BulkAction, SkinBuilderApp};
use crate::ui::{
    font_install_count, motion::timing, settings::UiSettings, texture::TextureMetrics,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scenario {
    Intro,
    IntroSkip,
    Workspace,
    Play,
    Pause,
    Soft,
    SettingsWrite,
    SettingsRead,
    Bulk,
    Stress,
    SourceClose,
    Resize,
    Scale,
    Responsive,
}

impl Scenario {
    fn parse(value: &str) -> Self {
        match value {
            "intro" => Self::Intro,
            "intro_skip" => Self::IntroSkip,
            "workspace" => Self::Workspace,
            "play" => Self::Play,
            "pause" => Self::Pause,
            "soft" => Self::Soft,
            "settings_write" => Self::SettingsWrite,
            "settings_read" => Self::SettingsRead,
            "bulk" => Self::Bulk,
            "stress" => Self::Stress,
            "source_close" => Self::SourceClose,
            "resize" => Self::Resize,
            "scale" => Self::Scale,
            "responsive" => Self::Responsive,
            other => panic!("Неизвестный capture-сценарий: {other}"),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Intro => "intro",
            Self::IntroSkip => "intro-skip",
            Self::Workspace => "workspace",
            Self::Play => "play",
            Self::Pause => "pause",
            Self::Soft => "soft",
            Self::SettingsWrite => "settings-write",
            Self::SettingsRead => "settings-read",
            Self::Bulk => "bulk",
            Self::Stress => "stress",
            Self::SourceClose => "source-close",
            Self::Resize => "resize",
            Self::Scale => "scale",
            Self::Responsive => "responsive",
        }
    }
}

pub struct Capture {
    scenario: Scenario,
    directory: PathBuf,
    started: Instant,
    deadline: Instant,
    stage: usize,
    pending: Option<String>,
    notes: Vec<String>,
    snapshot: Option<BTreeMap<String, u64>>,
    skipped: bool,
    first_update: bool,
    stress_count: usize,
    last_frame: Option<Instant>,
    frame_intervals: Vec<f32>,
    scale_index: usize,
    scale_baseline: Option<BTreeMap<&'static str, [f32; 2]>>,
    scale_screen: Option<[f32; 2]>,
    scale_textures: Option<TextureMetrics>,
    scale_fonts: usize,
    scale_hit_pending: bool,
    responsive_index: usize,
}

impl Capture {
    pub fn new() -> Option<Self> {
        let directory = std::env::var_os("OSB_CAPTURE_DIR").map(PathBuf::from)?;
        let scenario = Scenario::parse(
            &std::env::var("OSB_CAPTURE_SCENARIO").unwrap_or_else(|_| "workspace".into()),
        );
        fs::create_dir_all(&directory).expect("создать папку screenshots");
        let now = Instant::now();
        Some(Self {
            scenario,
            directory,
            started: now,
            deadline: now,
            stage: 0,
            pending: None,
            notes: Vec::new(),
            snapshot: None,
            skipped: false,
            first_update: true,
            stress_count: 0,
            last_frame: None,
            frame_intervals: Vec::new(),
            scale_index: 0,
            scale_baseline: None,
            scale_screen: None,
            scale_textures: None,
            scale_fonts: 0,
            scale_hit_pending: false,
            responsive_index: 0,
        })
    }

    pub fn update(&mut self, app: &mut SkinBuilderApp, context: &egui::Context) {
        if self.scenario == Scenario::Scale {
            let now = Instant::now();
            if let Some(previous) = self.last_frame {
                self.frame_intervals
                    .push(now.duration_since(previous).as_secs_f32() * 1000.0);
            }
            self.last_frame = Some(now);
        }
        if self.first_update {
            self.started = Instant::now();
            self.first_update = false;
        }
        self.receive_screenshots(context);
        if self.started.elapsed() > Duration::from_secs(45) {
            panic!(
                "Capture {} превысил 45 секунд: stage={}, pending={:?}, sources={}, busy={:?}, ready={}, init_error={:?}, status={}",
                self.scenario.name(),
                self.stage,
                self.pending,
                app.project.sources.len(),
                app.busy,
                app.init_ready,
                app.init_error,
                app.status,
            );
        }
        if self.stage == 999 {
            return;
        }
        if self.pending.is_some() {
            context.request_repaint_after(Duration::from_millis(16));
            return;
        }
        match self.scenario {
            Scenario::Intro | Scenario::IntroSkip => self.update_intro(app, context),
            _ => self.update_workspace(app, context),
        }
        context.request_repaint_after(Duration::from_millis(16));
    }

    fn update_intro(&mut self, app: &mut SkinBuilderApp, context: &egui::Context) {
        if self.scenario == Scenario::IntroSkip && !self.skipped && self.elapsed() >= 0.25 {
            context.input_mut(|input| {
                input.events.push(egui::Event::PointerButton {
                    pos: context.screen_rect().center(),
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                });
            });
            self.skipped = true;
            self.notes
                .push("Пропуск заставки отправлен настоящим pointer event.".into());
        }
        let schedule: &[(f32, &str)] = if self.scenario == Scenario::Intro {
            &[
                (0.10, "01-start"),
                (0.55, "02-assembly"),
                (1.05, "03-mark"),
                (1.40, "04-workspace"),
            ]
        } else {
            &[
                (0.18, "01-before-skip"),
                (0.33, "02-skip"),
                (0.65, "03-workspace"),
            ]
        };
        if self.stage < schedule.len() {
            let (time, label) = schedule[self.stage];
            if self.elapsed() >= time {
                self.request(context, label);
            }
        } else {
            if self.scenario == Scenario::IntroSkip {
                assert!(!app.intro.blocks_input(), "заставка не завершила пропуск");
                self.notes
                    .push("Workspace доступен после плавного пропуска.".into());
            }
            self.finish(context);
        }
    }

    fn update_workspace(&mut self, app: &mut SkinBuilderApp, context: &egui::Context) {
        match self.stage {
            0 => {
                app.intro.disable();
                let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/visual-fixtures");
                app.spawn_import(root.join("large"));
                app.spawn_import(root.join("soft"));
                self.stage = 1;
            }
            1 => {
                if !app.init_ready || app.project.sources.len() != 2 || app.busy.is_some() {
                    return;
                }
                if self.scenario == Scenario::SettingsRead {
                    assert!((app.settings.interface_scale - 1.10).abs() < 0.001);
                    assert!((app.settings.preview.circle_size - 5.5).abs() < 0.001);
                    assert!((app.settings.preview.background_dim - 0.42).abs() < 0.001);
                    assert!(!app.settings.decorative_effects);
                    assert!(app.project.selections.is_empty());
                    self.notes.push(
                        "Настройки загружены вторым процессом; проект остался пустым.".into(),
                    );
                }
                let source = if self.scenario == Scenario::Soft {
                    app.project.sources[1].id
                } else {
                    app.project.sources[0].id
                };
                for category in [
                    Category::Gameplay,
                    Category::Cursor,
                    Category::Numbers,
                    Category::SkinIni,
                    Category::Hitsounds,
                ] {
                    registry::take_all(&mut app.project, category, source);
                }
                app.selection_changed();
                app.active_skin = Some(source);
                app.toasts.clear();
                app.project.result_name = "Prism × Whisper".into();
                app.playback.playing = false;
                app.playback.time = 0.72;
                self.snapshot = Some(app.project.selections.clone());
                self.stage = 2;
                self.wait(1.8);
            }
            2 => {
                if Instant::now() < self.deadline {
                    return;
                }
                match self.scenario {
                    Scenario::Scale => {
                        app.ui_scale.set_immediate(1.0);
                        app.settings.interface_scale = 1.0;
                        self.stage = 20;
                        self.wait(1.0);
                        return;
                    }
                    Scenario::Play => {
                        app.playback.time = 3.68;
                        app.playback.playing = true;
                    }
                    Scenario::SettingsWrite => {
                        app.settings.interface_scale = 1.10;
                        app.ui_scale.set_immediate(1.10);
                        app.settings.preview.circle_size = 5.5;
                        app.settings.preview.background_dim = 0.42;
                        app.settings.decorative_effects = false;
                        app.project.preview = app.settings.preview.clone();
                        app.save_settings(context);
                        assert_eq!(Some(&app.project.selections), self.snapshot.as_ref());
                        let loaded = UiSettings::load(&app.settings_path)
                            .expect("прочитать сохранённые настройки");
                        assert!((loaded.interface_scale - 1.10).abs() < 0.001);
                        assert!((loaded.preview.circle_size - 5.5).abs() < 0.001);
                        self.notes
                            .push("Настройки сохранены; selections не изменились.".into());
                        app.settings.interface_scale = 1.0;
                        app.ui_scale.set_immediate(1.0);
                        self.open_settings(app, context);
                    }
                    Scenario::SettingsRead => self.open_settings(app, context),
                    Scenario::Bulk => {
                        let other = app.project.sources[1].id;
                        app.apply_bulk(context, BulkAction::TakeAll(other));
                        self.notes.push(
                            "Выполнено массовое заполнение Gameplay из второго скина.".into(),
                        );
                    }
                    Scenario::Stress => {
                        self.stress_count = 0;
                        self.deadline = Instant::now();
                        self.stage = 10;
                        return;
                    }
                    Scenario::SourceClose => {
                        let source = app.active_skin.expect("активный источник");
                        app.begin_close_source(context, source);
                        self.notes
                            .push("Запущено схлопывание вкладки активного источника.".into());
                    }
                    _ => {}
                }
                self.stage = 3;
                self.wait(0.35);
            }
            3 => {
                if Instant::now() >= self.deadline {
                    self.request(context, "main");
                }
            }
            4 => match self.scenario {
                Scenario::Bulk => {
                    let id = app
                        .toasts
                        .iter()
                        .rev()
                        .find(|toast| toast.undo.is_some())
                        .map(|toast| toast.id)
                        .expect("toast с undo");
                    app.undo_toast(context, id);
                    assert_eq!(Some(&app.project.selections), self.snapshot.as_ref());
                    self.notes
                        .push("Undo восстановило снимок selections полностью.".into());
                    self.stage = 6;
                    self.wait(0.35);
                }
                Scenario::SourceClose => {
                    assert_eq!(
                        app.project.sources.len(),
                        1,
                        "источник не удалён после анимации"
                    );
                    let id = app
                        .toasts
                        .iter()
                        .rev()
                        .find(|toast| toast.undo.is_some())
                        .map(|toast| toast.id)
                        .expect("toast закрытия с undo");
                    app.undo_toast(context, id);
                    assert_eq!(app.project.sources.len(), 2);
                    assert_eq!(Some(&app.project.selections), self.snapshot.as_ref());
                    assert_eq!(
                        app.active_skin,
                        app.project.sources.first().map(|source| source.id)
                    );
                    self.notes
                        .push("Undo восстановило источник, вкладку и все его selections.".into());
                    self.stage = 6;
                    self.wait(0.35);
                }
                Scenario::Resize => {
                    context.send_viewport_cmd(ViewportCommand::InnerSize(egui::Vec2::new(
                        1600.0, 900.0,
                    )));
                    self.stage = 6;
                    self.wait(1.2);
                }
                _ => self.finish(context),
            },
            6 => {
                if Instant::now() >= self.deadline {
                    let label = if self.scenario == Scenario::Resize {
                        "resized"
                    } else {
                        "undo"
                    };
                    self.request(context, label);
                }
            }
            7 => self.finish(context),
            20..=26 => self.update_scale(app, context),
            10 => {
                if Instant::now() < self.deadline {
                    return;
                }
                app.previous_category = Some(app.category);
                app.category = if app.category == Category::Gameplay {
                    Category::Spinner
                } else {
                    Category::Gameplay
                };
                app.previous_preview_tab = Some(app.preview_tab);
                app.preview_tab = if app.preview_tab == PreviewTab::Gameplay {
                    PreviewTab::Spinner
                } else {
                    PreviewTab::Gameplay
                };
                app.motion
                    .restart(context, egui::Id::new(("scene", "category")));
                app.motion
                    .restart(context, egui::Id::new(("scene", "preview")));
                app.playback.replay();
                self.stress_count += 1;
                if self.stress_count == 10 {
                    self.notes.push(
                        "10 переключений категории и preview с replay выполнены за один цикл."
                            .into(),
                    );
                    app.playback.playing = false;
                    app.playback.time = 0.72;
                    self.stage = 3;
                    self.wait(0.5);
                } else {
                    self.wait(0.045);
                }
            }
            _ => {}
        }
    }

    fn update_scale(&mut self, app: &mut SkinBuilderApp, context: &egui::Context) {
        if Instant::now() < self.deadline {
            return;
        }
        match self.stage {
            20 => {
                self.scale_baseline = Some(panel_geometry(context));
                let screen = context.screen_rect();
                self.scale_screen = Some([screen.width(), screen.height()]);
                self.scale_textures = Some(app.textures.metrics());
                self.scale_fonts = font_install_count();
                self.scale_index = 0;
                self.notes.push(format!(
                    "Scale baseline: {:?}; textures: {:?}; fonts: {}.",
                    self.scale_baseline, self.scale_textures, self.scale_fonts
                ));
                self.stage = 21;
            }
            21 => {
                const SEQUENCE: [f32; 6] = [0.8, 1.0, 1.5, 1.0, 0.8, 1.0];
                if self.scale_index == 60 {
                    app.ui_scale.set_immediate(1.25);
                    app.settings.interface_scale = 1.25;
                    self.stage = 22;
                    self.wait(0.2);
                    return;
                }
                let value = SEQUENCE[self.scale_index % SEQUENCE.len()];
                app.ui_scale.set_immediate(value);
                app.settings.interface_scale = value;
                let first_pass = self.scale_index < SEQUENCE.len();
                let screenshot = match (first_pass, value) {
                    (true, 0.8) => Some("scale-080"),
                    (true, 1.0) if self.scale_index == 1 => Some("scale-100"),
                    (true, 1.5) => Some("scale-150"),
                    _ => None,
                };
                self.scale_index += 1;
                self.wait(0.12);
                if let Some(label) = screenshot {
                    self.request(context, label);
                }
            }
            22 => {
                self.stage = 23;
                self.request(context, "scale-125");
            }
            23 => {
                app.ui_scale.set_immediate(1.0);
                app.settings.interface_scale = 1.0;
                self.stage = 24;
                self.wait(0.35);
            }
            24 => {
                let screen = context.screen_rect();
                let current_screen = [screen.width(), screen.height()];
                if self.scale_screen != Some(current_screen) {
                    self.wait(0.05);
                    return;
                }
                assert_eq!(self.scale_index, 60);
                assert!((app.settings.interface_scale - 1.0).abs() < f32::EPSILON);
                let final_geometry = panel_geometry(context);
                let baseline = self.scale_baseline.as_ref().expect("scale baseline");
                for (id, initial) in baseline {
                    let final_size = final_geometry.get(id).expect("панель после scale");
                    for axis in 0..2 {
                        assert!(
                            (initial[axis] - final_size[axis]).abs() < 0.01,
                            "Геометрия {id} изменилась: {initial:?} → {final_size:?}"
                        );
                    }
                }
                let initial = self.scale_textures.expect("texture baseline");
                let current = app.textures.metrics();
                assert_eq!(initial.requested, current.requested);
                assert_eq!(initial.uploads, current.uploads);
                assert_eq!(self.scale_fonts, font_install_count());
                self.notes.push(format!(
                    "60 изменений масштаба завершены; геометрия 100% совпала: {final_geometry:?}."
                ));
                self.notes.push(format!(
                    "Scale steady-state: texture requests +{}, uploads +{}, fonts +{}.",
                    current.requested - initial.requested,
                    current.uploads - initial.uploads,
                    font_install_count() - self.scale_fonts
                ));
                self.notes.push(self.frame_report());
                let response = context
                    .read_response(Id::new(("category", Category::Spinner)))
                    .expect("доступная кнопка категории");
                let position = response.rect.center();
                context.input_mut(|input| {
                    input.events.push(egui::Event::PointerMoved(position));
                    input.events.push(egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    });
                    input.events.push(egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    });
                });
                self.scale_hit_pending = true;
                self.stage = 25;
                self.wait(0.25);
            }
            25 => {
                assert!(self.scale_hit_pending);
                assert_eq!(app.category, Category::Spinner, "hit-test после scale 100%");
                self.notes
                    .push("Pointer hit-test после серии масштабов переключил категорию.".into());
                self.stage = 26;
                self.request(context, "scale-final-100");
            }
            26 => self.finish(context),
            _ => unreachable!(),
        }
    }

    fn frame_report(&self) -> String {
        let mut samples = self.frame_intervals.clone();
        samples.retain(|value| *value > 0.0);
        samples.sort_by(f32::total_cmp);
        if samples.is_empty() {
            return "Frame intervals: выборка пуста.".into();
        }
        let average = samples.iter().sum::<f32>() / samples.len() as f32;
        let p95 = samples[((samples.len() - 1) * 95) / 100];
        let worst = samples[samples.len() - 1];
        format!(
            "Frame intervals (CPU update cadence, capture активен): n={}, avg={average:.2} ms, p95={p95:.2} ms, worst={worst:.2} ms.",
            samples.len()
        )
    }

    fn open_settings(&self, app: &mut SkinBuilderApp, context: &egui::Context) {
        app.settings_open = true;
        app.motion
            .restart(context, egui::Id::new("settings_drawer"));
    }

    fn receive_screenshots(&mut self, context: &egui::Context) {
        let screenshots: Vec<(String, Arc<ColorImage>)> = context.input(|input| {
            input
                .events
                .iter()
                .filter_map(|event| {
                    let egui::Event::Screenshot {
                        user_data, image, ..
                    } = event
                    else {
                        return None;
                    };
                    let label = user_data.data.as_ref()?.downcast_ref::<String>()?.clone();
                    Some((label, image.clone()))
                })
                .collect()
        });
        for (label, image) in screenshots {
            if self.pending.as_deref() != Some(label.as_str()) {
                continue;
            }
            let path = self
                .directory
                .join(format!("{}-{label}.png", self.scenario.name()));
            image::save_buffer(
                &path,
                image.as_raw(),
                image.width() as u32,
                image.height() as u32,
                image::ColorType::Rgba8,
            )
            .expect("сохранить screenshot");
            self.notes.push(format!(
                "{} · {}×{}",
                path.display(),
                image.width(),
                image.height()
            ));
            self.pending = None;
            if self.scenario != Scenario::Scale {
                self.stage += 1;
            }
        }
    }

    fn request(&mut self, context: &egui::Context, label: &str) {
        let label = label.to_owned();
        let (width, height) = if self.scenario == Scenario::Resize && label == "resized" {
            (1600.0, 900.0)
        } else {
            (
                env_f32("OSB_WINDOW_WIDTH", 1280.0),
                env_f32("OSB_WINDOW_HEIGHT", 720.0),
            )
        };
        context.send_viewport_cmd(ViewportCommand::InnerSize(egui::Vec2::new(width, height)));
        context.send_viewport_cmd(ViewportCommand::Screenshot(UserData::new(label.clone())));
        self.pending = Some(label);
    }

    fn wait(&mut self, seconds: f32) {
        self.deadline = Instant::now() + Duration::from_secs_f32(seconds);
    }

    fn elapsed(&self) -> f32 {
        self.started.elapsed().as_secs_f32()
    }

    fn finish(&mut self, context: &egui::Context) {
        self.notes
            .push(format!("Motion toast: {:.0} мс.", timing::TOAST * 1000.0));
        fs::write(
            self.directory
                .join(format!("{}-report.txt", self.scenario.name())),
            self.notes.join("\n"),
        )
        .expect("сохранить capture report");
        self.stage = 999;
        context.send_viewport_cmd(ViewportCommand::Close);
    }
}

fn panel_geometry(context: &egui::Context) -> BTreeMap<&'static str, [f32; 2]> {
    ["categories", "elements_panel", "top_bar", "bottom_bar"]
        .into_iter()
        .map(|id| {
            let state = PanelState::load(context, Id::new(id))
                .unwrap_or_else(|| panic!("Панель {id} не создана"));
            let size = if matches!(id, "top_bar" | "bottom_bar") {
                [0.0, state.rect.height()]
            } else {
                [state.rect.width(), 0.0]
            };
            (id, size)
        })
        .collect()
}

fn env_f32(name: &str, fallback: f32) -> f32 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(fallback)
}
