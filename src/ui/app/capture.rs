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
    font_install_count, intro::Intro, motion::timing, settings::UiSettings, texture::TextureMetrics,
};
use osu_skin_builder::core::preview_engine::{
    BeatmapDocument, BeatmapSetDocument, PreviewMode, ReplayFrame, ReplayMetadata, ReplayTrack,
};

/// Неизменяемое undo/redo состояние реального предпросмотра: режим, время,
/// признак воспроизведения, карта, игрок реплея и настройки.
type PreservedPreview = (PreviewMode, f64, bool, String, String, f32, f32, bool);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scenario {
    Intro,
    IntroSkip,
    IntroSlow,
    IntroError,
    IntroReduced,
    IntroRepeat,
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
    History,
    RealMap,
}

impl Scenario {
    fn parse(value: &str) -> Self {
        match value {
            "intro" => Self::Intro,
            "intro_skip" => Self::IntroSkip,
            "intro_slow" => Self::IntroSlow,
            "intro_error" => Self::IntroError,
            "intro_reduced" => Self::IntroReduced,
            "intro_repeat" => Self::IntroRepeat,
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
            "history" => Self::History,
            "real_map" => Self::RealMap,
            other => panic!("Неизвестный capture-сценарий: {other}"),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Intro => "intro",
            Self::IntroSkip => "intro-skip",
            Self::IntroSlow => "intro-slow",
            Self::IntroError => "intro-error",
            Self::IntroReduced => "intro-reduced",
            Self::IntroRepeat => "intro-repeat",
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
            Self::History => "history",
            Self::RealMap => "real-map",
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
    scale_mismatch: u8,
    responsive_index: usize,
    history_after_bulk: Option<BTreeMap<String, u64>>,
    history_preserved: Option<PreservedPreview>,
    real_map: Option<PathBuf>,
    real_replay: Option<PathBuf>,
    real_seek_ms: f64,
    real_before_time: f64,
    real_replay_bound: bool,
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
            scale_mismatch: 0,
            responsive_index: 0,
            history_after_bulk: None,
            history_preserved: None,
            real_map: std::env::var_os("OSB_CAPTURE_MAP").map(PathBuf::from),
            real_replay: std::env::var_os("OSB_CAPTURE_REPLAY").map(PathBuf::from),
            real_seek_ms: env_f32("OSB_CAPTURE_SEEK_MS", 3000.0) as f64,
            real_before_time: 0.0,
            real_replay_bound: false,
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
            Scenario::Intro
            | Scenario::IntroSkip
            | Scenario::IntroSlow
            | Scenario::IntroError
            | Scenario::IntroReduced
            | Scenario::IntroRepeat => self.update_intro(app, context),
            Scenario::History => self.update_history(app, context),
            Scenario::RealMap => self.update_real_map(app, context),
            _ => self.update_workspace(app, context),
        }
        context.request_repaint_after(Duration::from_millis(16));
    }

    fn update_intro(&mut self, app: &mut SkinBuilderApp, context: &egui::Context) {
        if self.stage == 0 {
            self.stage = 1;
            self.deadline = Instant::now();
            app.settings_open = false;
            app.dialog = None;
            match self.scenario {
                Scenario::IntroSlow => {
                    app.init_ready = false;
                    app.init_error = None;
                    app.intro = Some(Intro::new(false));
                    self.notes.push(
                        "Медленная инициализация: ready=false до 2.05 с; заставка не должна ждать пустоту.".into(),
                    );
                }
                Scenario::IntroError => {
                    app.init_ready = false;
                    app.init_error = Some("Не удалось прочитать настройки: тестовый сбой".into());
                    app.intro = Some(Intro::new(false));
                    self.notes.push(
                        "Ошибка инициализации: после заставки должен остаться экран ошибки с «Повторить».".into(),
                    );
                }
                Scenario::IntroReduced => {
                    app.init_ready = true;
                    app.init_error = None;
                    app.intro = Some(Intro::new(true));
                    self.notes
                        .push("Reduced motion: статичный знак + crossfade 220 мс.".into());
                }
                _ => {
                    app.init_ready = true;
                    app.init_error = None;
                    app.intro = Some(Intro::new(false));
                }
            }
            return;
        }
        let intro = app.intro.as_ref().map(Intro::elapsed_secs);
        match self.scenario {
            Scenario::Intro => {
                const SCHEDULE: [(f32, &str); 7] = [
                    (0.10, "01-0.10-figures-dot"),
                    (0.30, "02-0.30-arc-brush"),
                    (0.50, "03-0.50-arc-brush"),
                    (0.75, "04-0.75-sign"),
                    (1.10, "05-1.10-hold"),
                    (1.40, "06-1.40-zoom"),
                    (1.58, "07-1.58-exit"),
                ];
                let steps = SCHEDULE.len() + 2;
                if self.stage <= SCHEDULE.len() {
                    let (time, label) = SCHEDULE[self.stage - 1];
                    if intro.unwrap_or(0.0) >= time {
                        self.request(context, label);
                    }
                } else if self.stage == steps - 1 {
                    if intro.is_none() {
                        self.notes.push(
                            "Заставка завершилась: состояние Intro удалено (intro = None).".into(),
                        );
                        self.request(context, "08-workspace");
                    }
                } else if self.stage >= steps {
                    assert!(app.intro.is_none(), "состояние заставки не удалено");
                    assert!(
                        !app.intro_transform_active,
                        "transform workspace не сброшен после заставки"
                    );
                    self.finish(context);
                }
            }
            Scenario::IntroReduced => {
                const SCHEDULE: [(f32, &str); 3] = [
                    (0.06, "01-0.06-reduced-mark"),
                    (0.26, "02-0.26-reduced-hold"),
                    (0.41, "03-0.41-reduced-crossfade"),
                ];
                let steps = SCHEDULE.len() + 2;
                if self.stage <= SCHEDULE.len() {
                    let (time, label) = SCHEDULE[self.stage - 1];
                    if intro.unwrap_or(0.0) >= time {
                        self.request(context, label);
                    }
                } else if self.stage == steps - 1 {
                    if intro.is_none() {
                        self.request(context, "04-workspace");
                    }
                } else if self.stage >= steps {
                    assert!(app.intro.is_none());
                    self.finish(context);
                }
            }
            Scenario::IntroSkip => match self.stage {
                1 => {
                    if intro.unwrap_or(0.0) >= 0.24 {
                        // Кликаем по реальной кнопке «Настройки» под заставкой:
                        // клик должен пропустить заставку, а не нажать кнопку.
                        let target = context
                            .read_response(Id::new("application_settings"))
                            .map(|response| response.rect.center())
                            .unwrap_or_else(|| context.screen_rect().center());
                        context.input_mut(|input| {
                            input.events.push(egui::Event::PointerMoved(target));
                            input.events.push(egui::Event::PointerButton {
                                pos: target,
                                button: egui::PointerButton::Primary,
                                pressed: true,
                                modifiers: egui::Modifiers::NONE,
                            });
                        });
                        self.notes.push(format!(
                            "Клик по кнопке «Настройки» ({:.0},{:.0}) под заставкой отправлен настоящим pointer event на {:.2} с.",
                            target.x,
                            target.y,
                            intro.unwrap_or(0.0)
                        ));
                        self.skipped = true;
                        self.wait(0.08);
                        self.stage = 2;
                    }
                }
                2 => {
                    if Instant::now() >= self.deadline {
                        self.request(context, "01-skip-fade");
                    }
                }
                3 => {
                    if intro.is_none() {
                        assert!(
                            !app.settings_open,
                            "невидимая кнопка «Настройки» под заставкой приняла клик"
                        );
                        self.notes.push(
                            "После пропуска: intro = None, settings_open = false (клик не прошёл в workspace)."
                                .into(),
                        );
                        self.request(context, "02-workspace");
                    }
                }
                4 => {
                    assert!(app.intro.is_none());
                    self.finish(context);
                }
                _ => {}
            },
            Scenario::IntroSlow => match self.stage {
                1 => {
                    if intro.unwrap_or(0.0) >= 1.10 {
                        self.request(context, "01-1.10-hold");
                    }
                }
                2 => {
                    if intro.unwrap_or(0.0) >= 1.72 {
                        self.request(context, "02-1.72-waiting");
                    }
                }
                3 => {
                    if self.elapsed() >= 2.05 {
                        app.init_ready = true;
                        self.notes.push(
                            "Инициализация завершилась на ~2.05 с (после 1.65 с): заставка уходит штатным zoom/fade."
                                .into(),
                        );
                        self.wait(0.22);
                        self.stage = 4;
                    }
                }
                4 => {
                    if Instant::now() >= self.deadline {
                        self.request(context, "03-2.27-exit");
                    }
                }
                5 => {
                    if intro.is_none() {
                        self.request(context, "04-workspace");
                    }
                }
                6 => {
                    assert!(app.intro.is_none());
                    self.finish(context);
                }
                _ => {}
            },
            Scenario::IntroError => {
                const SCHEDULE: [(f32, &str); 2] = [
                    (1.10, "01-1.10-error-timeline"),
                    (1.42, "02-1.42-error-exit"),
                ];
                if self.stage <= 2 {
                    let (time, label) = SCHEDULE[self.stage - 1];
                    if intro.unwrap_or(0.0) >= time {
                        self.request(context, label);
                    }
                } else if self.stage == 3 {
                    if intro.is_none() {
                        self.request(context, "03-error-screen");
                    }
                } else if self.stage >= 4 {
                    let retry = context.read_response(Id::new("retry_initialization_screen"));
                    assert!(
                        retry.is_some(),
                        "после заставки экран ошибки инициализации не показан"
                    );
                    assert!(app.init_error.is_some(), "ошибка инициализации скрыта");
                    self.notes.push(
                        "После заставки показан экран «Ошибка инициализации» с кнопкой «Повторить»; ошибка не скрыта."
                            .into(),
                    );
                    self.finish(context);
                }
            }
            Scenario::IntroRepeat => match self.stage {
                1 => {
                    if intro.unwrap_or(0.0) >= 1.10 {
                        self.request(context, "01-first-1.10-hold");
                    }
                }
                2 => {
                    if intro.is_none() {
                        // Повтор заставки той же кнопкой настроек: новое состояние Intro.
                        app.intro = Some(Intro::new(false));
                        self.notes
                            .push("Первый показ завершён; заставка запущена повторно.".into());
                        self.stage = 3;
                    }
                }
                3 => {
                    if intro.unwrap_or(0.0) >= 0.50 {
                        self.request(context, "02-repeat-0.50-arc");
                    }
                }
                4 => {
                    if intro.unwrap_or(0.0) >= 1.10 {
                        self.request(context, "03-repeat-1.10-hold");
                    }
                }
                5 => {
                    if intro.is_none() {
                        self.notes
                            .push("Повторная заставка завершилась и снова удалена.".into());
                        self.request(context, "04-workspace-after-repeat");
                    }
                }
                6 => {
                    assert!(app.intro.is_none());
                    self.finish(context);
                }
                _ => {}
            },
            _ => unreachable!("update_intro вызван для другого сценария"),
        }
    }

    /// Сценарий `history`: undo/redo через настоящие события клавиатуры
    /// (Ctrl+Z / Ctrl+Shift+Z) не должны менять карту, реплей и настройки.
    fn update_history(&mut self, app: &mut SkinBuilderApp, context: &egui::Context) {
        match self.stage {
            0 => self.stage = 100,
            100 => {
                app.disable_intro();
                let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/visual-fixtures");
                app.spawn_import(root.join("large"));
                app.spawn_import(root.join("soft"));
                self.stage = 101;
            }
            101 => {
                if !app.init_ready || app.project.sources.len() != 2 || app.busy.is_some() {
                    return;
                }
                let first = app.project.sources[0].id;
                for category in [
                    Category::Gameplay,
                    Category::Cursor,
                    Category::Numbers,
                    Category::SkinIni,
                    Category::Hitsounds,
                ] {
                    registry::take_all(&mut app.project, category, first);
                }
                app.selection_changed();
                app.active_skin = Some(first);
                app.toasts.clear();
                app.playback.playing = false;
                app.project.result_name = "Prism × Whisper".into();
                attach_history_preview(app);
                self.history_preserved = Some(preserved_preview(app));
                self.snapshot = Some(app.project.selections.clone());
                self.stage = 102;
                self.wait(0.9);
            }
            102 => {
                if Instant::now() < self.deadline {
                    return;
                }
                let other = app.project.sources[1].id;
                app.apply_bulk(context, BulkAction::TakeAll(other));
                self.history_after_bulk = Some(app.project.selections.clone());
                assert_ne!(
                    Some(&app.project.selections),
                    self.snapshot.as_ref(),
                    "массовое действие не изменило выбор"
                );
                self.notes.push(
                    "Массовое «Взять всё» из второго скина; карта и реплей привязаны.".into(),
                );
                self.stage = 103;
                self.wait(0.35);
            }
            103 => self.request(context, "history-bulk"),
            104 => {
                push_ctrl_key(context, egui::Key::Z, egui::Modifiers::CTRL);
                self.stage = 105;
                self.wait(0.2);
            }
            105 => {
                if Instant::now() < self.deadline {
                    return;
                }
                assert_eq!(
                    Some(&app.project.selections),
                    self.snapshot.as_ref(),
                    "Ctrl+Z не восстановил выбор"
                );
                assert_eq!(app.history_redo.len(), 1, "Ctrl+Z не записал повтор");
                let preserved = preserved_preview(app);
                assert_eq!(
                    Some(&preserved),
                    self.history_preserved.as_ref(),
                    "Ctrl+Z изменил карту, реплей или настройки"
                );
                self.notes.push(format!(
                    "Ctrl+Z (событие клавиатуры): выбор восстановлен; redo={}; status={}.",
                    app.history_redo.len(),
                    app.status
                ));
                self.request(context, "history-undo");
            }
            106 => {
                push_ctrl_key(
                    context,
                    egui::Key::Z,
                    egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
                );
                self.stage = 107;
                self.wait(0.2);
            }
            107 => {
                if Instant::now() < self.deadline {
                    return;
                }
                assert_eq!(
                    Some(&app.project.selections),
                    self.history_after_bulk.as_ref(),
                    "Ctrl+Shift+Z не повторил массовое действие"
                );
                assert_eq!(app.history_undo.len(), 1, "Ctrl+Shift+Z не вернул запись");
                let preserved = preserved_preview(app);
                assert_eq!(
                    Some(&preserved),
                    self.history_preserved.as_ref(),
                    "Ctrl+Shift+Z изменил карту, реплей или настройки"
                );
                self.notes.push(format!(
                    "Ctrl+Shift+Z (событие клавиатуры): выбор повторён; undo={}; status={}; карта, реплей и настройки не изменились.",
                    app.history_undo.len(),
                    app.status
                ));
                self.request(context, "history-redo");
            }
            108 => self.finish(context),
            _ => {}
        }
    }

    /// Сценарий `real_map`: открывает настоящую карту (`.osu`/`.osz`) из
    /// `OSB_CAPTURE_MAP`, по желанию реплей из `OSB_CAPTURE_REPLAY`, играет
    /// реальный предпросмотр и снимает скриншот с фактическим состоянием часов
    /// и аудио. Пути задаются окружением и не хранятся в коде.
    fn update_real_map(&mut self, app: &mut SkinBuilderApp, context: &egui::Context) {
        match self.stage {
            0 => self.stage = 200,
            200 => {
                app.disable_intro();
                if let Some(skin_path) = std::env::var_os("OSB_CAPTURE_SKIN").map(PathBuf::from)
                    && let Ok(source) = osu_skin_builder::core::importer::import_path(&skin_path, 1)
                {
                    let id = source.id;
                    app.project.sources.push(source);
                    app.active_skin = Some(id);
                    app.next_source_id = 2;
                    for category in Category::ALL {
                        registry::take_all(&mut app.project, category, id);
                    }
                    app.selection_changed();
                }
                let path = self
                    .real_map
                    .clone()
                    .expect("сценарий real_map требует OSB_CAPTURE_MAP=/путь/к/карте.osu|.osz");
                app.preview_tab = PreviewTab::Gameplay;
                app.spawn_map(path);
                self.stage = 201;
                self.wait(0.4);
            }
            201 => {
                if Instant::now() < self.deadline {
                    return;
                }
                if app.busy.is_some() {
                    return;
                }
                let Some(map) = app.preview_session.current_map().cloned() else {
                    panic!(
                        "Карта не загрузилась: status={}, init_error={:?}",
                        app.status, app.init_error
                    );
                };
                let audio = app.preview_session.audio_path();
                self.notes.push(format!(
                    "Карта: {} — {} [{}]; osu file format v{}; MD5 {}; AR {:.1}, CS {:.1}; аудио: {}.",
                    map.metadata.artist,
                    map.metadata.title,
                    map.metadata.difficulty_name,
                    map.format_version,
                    map.md5,
                    map.difficulty.approach_rate,
                    map.difficulty.circle_size,
                    audio
                        .as_ref()
                        .map(|path| path.display().to_string())
                        .unwrap_or_else(|| "не указано".into()),
                ));
                app.preview_session.set_mode(PreviewMode::Map);
                app.preview_session.seek(self.real_seek_ms);
                let hold = std::env::var_os("OSB_CAPTURE_PAUSE").is_some();
                app.preview_session.state.playing = !hold;
                if let Some(path) = self.real_replay.clone() {
                    match ReplayTrack::load(&path) {
                        Ok(replay) => {
                            let info = format!(
                                "{} · кадров {} · mods {} · MD5 {} · длительность {:.0} мс",
                                replay.metadata.player_name,
                                replay.frames.len(),
                                replay.metadata.mods,
                                replay.metadata.beatmap_md5,
                                replay.frames.last().map(|frame| frame.time).unwrap_or(0.0),
                            );
                            match app
                                .preview_session
                                .set_replay_with_path(replay, path.clone())
                            {
                                Ok(()) => {
                                    self.real_replay_bound = true;
                                    self.notes
                                        .push(format!("Реплей {info}: привязан по точному MD5."));
                                }
                                Err(reason) => {
                                    self.notes.push(format!(
                                        "Реплей {info} отклонён: {reason}. Показана карта без реплея."
                                    ));
                                }
                            }
                        }
                        Err(error) => self.notes.push(format!(
                            "Не удалось прочитать реплей {}: {error}. Показана карта без реплея.",
                            path.display()
                        )),
                    }
                }
                self.real_seek_ms = app.preview_session.state.time;
                self.real_before_time = app.preview_session.state.time;
                if hold {
                    self.notes.push(format!(
                        "Пауза на {:.0} мс для эталонного кадра.",
                        self.real_before_time
                    ));
                    self.stage = 203;
                    // Тост «Карта загружена» держится 5.5 с и закрывает низ playfield.
                    self.wait(6.2);
                } else {
                    self.notes.push(format!(
                        "Воспроизведение с {:.0} мс, скорость {:.2}, rate {:.2}; ожидание 0.9 с.",
                        self.real_before_time,
                        app.preview_session.audio_speed(),
                        app.preview_session.replay_rate()
                    ));
                    self.stage = 202;
                    self.wait(0.9);
                }
            }
            202 => {
                if Instant::now() < self.deadline {
                    return;
                }
                let time = app.preview_session.state.time;
                assert!(
                    time > self.real_before_time + 100.0,
                    "часы сессии не пошли: {:.1} → {:.1}",
                    self.real_before_time,
                    time
                );
                self.notes.push(format!(
                    "Часы: {:.0} → {:.0} мс (+{:.0}); режим {:?}; реплей привязан: {}.",
                    self.real_before_time,
                    time,
                    time - self.real_before_time,
                    app.preview_session.state.mode,
                    self.real_replay_bound
                ));
                let expected = app.preview_session.audio_position_ms();
                let loaded = app.preview_audio.is_loaded();
                match (app.preview_audio.position_ms(), app.preview_audio.error()) {
                    (Some(actual), error) => self.notes.push(format!(
                        "Аудио: loaded={loaded}, позиция {actual:.0} мс, цель {expected:.0} мс, расхождение {:+.0} мс, скорость {:.2}; ошибка: {}.",
                        actual - expected,
                        app.preview_session.audio_speed(),
                        error.unwrap_or("нет")
                    )),
                    (None, error) => self.notes.push(format!(
                        "Аудио не воспроизводится (loaded={loaded}): {}. Цель {expected:.0} мс.",
                        error.unwrap_or("файл не загружен (нет аудиоустройства или AudioFilename)")
                    )),
                }
                app.preview_session.state.playing = false;
                self.stage = 203;
                // Даём фоновому декодеру картинки собрать фон карты (в debug-сборке
                // большой JPEG декодируется заметно дольше одного кадра).
                self.wait(2.5);
            }
            203 => {
                if Instant::now() < self.deadline {
                    return;
                }
                self.request(context, "real-preview");
            }
            204 => self.finish(context),
            _ => {}
        }
    }

    fn update_workspace(&mut self, app: &mut SkinBuilderApp, context: &egui::Context) {
        match self.stage {
            0 => {
                app.disable_intro();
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
                    Scenario::Responsive => {
                        self.responsive_index = 0;
                        self.stage = 30;
                        self.wait(0.5);
                        return;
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
            30..=45 => self.update_responsive(app, context),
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
                // Первый проход прогревает ленивые превью-текстуры, которые
                // впервые стали видны при 80%. Дальше измеряем устойчивое состояние.
                if self.scale_index == SEQUENCE.len() {
                    let warmed = app.textures.metrics();
                    self.scale_textures = Some(warmed);
                    self.scale_fonts = font_install_count();
                    self.notes.push(format!(
                        "Steady-state baseline после прогрева: requested={}, uploads={}, fonts={}.",
                        warmed.requested, warmed.uploads, self.scale_fonts
                    ));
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
                // Пиксели окна округляются winit при смене масштаба, поэтому
                // сравниваем размер экрана с допуском в 1 px, а не побитово.
                let baseline_screen = self.scale_screen.expect("scale screen baseline");
                let screen_matches = (current_screen[0] - baseline_screen[0]).abs() <= 1.0
                    && (current_screen[1] - baseline_screen[1]).abs() <= 1.0;
                if !screen_matches {
                    self.scale_mismatch = self.scale_mismatch.saturating_add(1);
                    assert!(
                        self.scale_mismatch < 60,
                        "экран после сброса масштаба не вернулся к baseline: {baseline_screen:?} → {current_screen:?}, zoom={}, pixels_per_point={}",
                        context.zoom_factor(),
                        context.pixels_per_point()
                    );
                    self.wait(0.05);
                    return;
                }
                assert_eq!(self.scale_index, 60);
                assert!((app.settings.interface_scale - 1.0).abs() < f32::EPSILON);
                assert!(
                    (app.ui_scale.applied() - 1.0).abs() < f32::EPSILON
                        && !app.ui_scale.is_pending(),
                    "UI scale не сброшен на 100%: applied={}, pending={}",
                    app.ui_scale.applied(),
                    app.ui_scale.is_pending()
                );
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
                // Hit-test после серии масштабов: egui должен находить слой
                // боковой панели под центром кнопки категории и не путать его
                // с соседними панелями (координаты виджетов пересчитаны).
                let category_id = Id::new(("category", Category::Spinner));
                let spinner = context
                    .read_response(category_id)
                    .expect("доступная кнопка категории");
                let position = spinner.rect.center();
                let layer = context
                    .layer_id_at(position)
                    .expect("hit-test не находит слой под кнопкой категории");
                let panel_layer = context
                    .layer_id_at(egui::pos2(spinner.rect.left() + 2.0, position.y))
                    .expect("hit-test не находит слой боковой панели");
                assert_eq!(
                    layer, panel_layer,
                    "центр кнопки категории попадает в чужой слой"
                );
                assert!(
                    !spinner.rect.contains(context.screen_rect().center()),
                    "кнопка категории перекрывает центр сцены предпросмотра"
                );
                assert!(
                    spinner.rect.contains(position)
                        && context.screen_rect().contains_rect(spinner.rect),
                    "кнопка категории вне экрана после сброса масштаба: {:?}",
                    spinner.rect
                );
                let scene_layer = context
                    .layer_id_at(context.screen_rect().center())
                    .expect("hit-test не находит сцену предпросмотра");
                assert_eq!(
                    scene_layer, layer,
                    "сцена и панели должны жить в одном слое окна"
                );
                self.notes.push(
                    "Hit-test после серии масштабов: кнопка категории Spinner и сцена предпросмотра разрешаются hit-test'ом в пересчитанных координатах."
                        .into(),
                );
                self.stage = 26;
                self.request(context, "scale-final-100");
            }
            26 => self.finish(context),
            _ => unreachable!(),
        }
    }

    fn update_responsive(&mut self, _app: &mut SkinBuilderApp, context: &egui::Context) {
        if Instant::now() < self.deadline {
            return;
        }
        let total = RESPONSIVE_SIZES.len() * 2;
        let step = self.stage - 30;
        if step >= total {
            self.notes.push(format!(
                "Responsive: проверено размеров — {}; переполнений панелей нет.",
                RESPONSIVE_SIZES.len()
            ));
            self.finish(context);
            return;
        }
        let index = step / 2;
        self.responsive_index = index;
        let (width, height) = RESPONSIVE_SIZES[index];
        if step % 2 == 0 {
            context.send_viewport_cmd(ViewportCommand::InnerSize(egui::Vec2::new(width, height)));
            self.wait(0.55);
            self.stage += 1;
            return;
        }
        let screen = context.screen_rect();
        assert!(
            (screen.width() - width).abs() < 3.0 && (screen.height() - height).abs() < 3.0,
            "окно {width}×{height} не применилось: {screen:?}"
        );
        assert_responsive_layout(context, screen);
        self.notes.push(format!(
            "{width}×{height}: панели в пределах экрана; категория {:.0} px; {}",
            PanelState::load(context, Id::new("categories"))
                .map(|state| state.rect.width())
                .unwrap_or_default(),
            self.panel_summary(context)
        ));
        self.request(context, &format!("responsive-{width}x{height}"));
    }

    fn panel_summary(&self, context: &egui::Context) -> String {
        panel_geometry(context)
            .into_iter()
            .map(|(id, size)| format!("{id}={:.0}×{:.0}", size[0], size[1]))
            .collect::<Vec<_>>()
            .join(", ")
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
        } else if self.scenario == Scenario::Responsive {
            let (width, height) =
                RESPONSIVE_SIZES[self.responsive_index.min(RESPONSIVE_SIZES.len() - 1)];
            (width, height)
        } else {
            (
                env_f32("OSB_WINDOW_WIDTH", 1280.0),
                env_f32("OSB_WINDOW_HEIGHT", 720.0),
            )
        };
        // Scale-сценарий проверяет именно масштаб UI, поэтому размер окна не меняется:
        // иначе команда InnerSize изменила бы физический размер и baseline экрана.
        if self.scenario != Scenario::Scale {
            context.send_viewport_cmd(ViewportCommand::InnerSize(egui::Vec2::new(width, height)));
        }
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

const HISTORY_MAP: &str = "osu file format v14\n[General]\nAudioFilename: normal-hitnormal.wav\n[Difficulty]\nApproachRate:5\nCircleSize:4\n[HitObjects]\n256,192,1000,1,0\n";

fn attach_history_preview(app: &mut SkinBuilderApp) {
    let map = BeatmapDocument::parse(
        HISTORY_MAP.as_bytes(),
        PathBuf::from("album").join("history-fixture.osu"),
    )
    .expect("тестовая карта для history");
    let md5 = map.md5.clone();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/visual-fixtures/large");
    app.preview_session.set_map_set(BeatmapSetDocument {
        root,
        maps: vec![map],
    });
    let replay = ReplayTrack {
        metadata: ReplayMetadata {
            game_mode: 0,
            beatmap_md5: md5,
            player_name: "History Fixture".into(),
            mods: 0,
            ..Default::default()
        },
        frames: vec![
            ReplayFrame {
                time: 0.0,
                position: [320.0, 240.0],
                keys: 0,
            },
            ReplayFrame {
                time: 5000.0,
                position: [320.0, 240.0],
                keys: 0,
            },
        ],
        rng_seed: None,
    };
    app.preview_session
        .set_replay(replay)
        .expect("совместимый реплей для history");
    app.preview_session.set_mode(PreviewMode::Replay);
    app.preview_session.seek(750.0);
    app.preview_session.state.playing = false;
    app.preview_tab = PreviewTab::Gameplay;
    app.settings.preview.circle_size = 5.5;
    app.settings.preview.background_dim = 0.35;
    app.settings.reduced_motion = true;
    app.project.preview = app.settings.preview.clone();
}

fn preserved_preview(app: &SkinBuilderApp) -> PreservedPreview {
    (
        app.preview_session.state.mode,
        app.preview_session.state.time,
        app.preview_session.state.playing,
        app.preview_session
            .current_map()
            .map(|map| map.md5.clone())
            .unwrap_or_default(),
        app.preview_session
            .replay
            .as_ref()
            .map(|replay| replay.metadata.player_name.clone())
            .unwrap_or_default(),
        app.settings.interface_scale,
        app.settings.preview.circle_size,
        app.settings.reduced_motion,
    )
}

/// Отправляет настоящее событие нажатия клавиши в egui; `handle_shortcuts`
/// потребит его в этом же кадре.
fn push_ctrl_key(context: &egui::Context, key: egui::Key, modifiers: egui::Modifiers) {
    context.input_mut(|input| {
        input.events.push(egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        });
    });
}

const RESPONSIVE_SIZES: [(f32, f32); 4] = [
    (1024.0, 600.0),
    (1280.0, 720.0),
    (1600.0, 900.0),
    (1920.0, 1080.0),
];

fn assert_responsive_layout(context: &egui::Context, screen: egui::Rect) {
    let top = PanelState::load(context, Id::new("top_bar"))
        .expect("top_bar")
        .rect;
    let bottom = PanelState::load(context, Id::new("bottom_bar"))
        .expect("bottom_bar")
        .rect;
    let categories = PanelState::load(context, Id::new("categories"))
        .expect("categories")
        .rect;
    let elements = PanelState::load(context, Id::new("elements_panel"))
        .expect("elements_panel")
        .rect;
    assert!(
        (top.width() - screen.width()).abs() <= 2.0
            && (bottom.width() - screen.width()).abs() <= 2.0,
        "верхняя/нижняя панели не на всю ширину: screen={screen:?}, top={top:?}, bottom={bottom:?}"
    );
    assert!(
        top.min.x >= screen.min.x - 2.0
            && top.max.x <= screen.max.x + 2.0
            && top.max.y <= bottom.min.y + 0.5,
        "верхняя панель вне экрана или перекрывает нижнюю: {top:?}, {bottom:?}"
    );
    for (name, rect) in [("categories", categories), ("elements_panel", elements)] {
        assert!(
            rect.min.x >= screen.min.x - 2.0
                && rect.max.x <= screen.max.x + 2.0
                && rect.min.y >= screen.min.y - 2.0
                && rect.max.y <= screen.max.y + 2.0,
            "панель {name} выходит за экран {screen:?}: {rect:?}"
        );
    }
    assert!(
        categories.max.x <= elements.min.x + 2.0,
        "боковая панель перекрывает список элементов: {categories:?} vs {elements:?}"
    );
    let category = context
        .read_response(Id::new(("category", Category::Gameplay)))
        .expect("кнопка категории Gameplay не создана");
    assert!(
        category.rect.max.x <= 82.0 && category.rect.width() <= 64.0,
        "категория должна быть узкой иконкой в левой колонке: {:?}",
        category.rect
    );
    for id in [
        Id::new(("category", Category::Gameplay)),
        Id::new(("category", Category::Spinner)),
        Id::new("open_replay"),
    ] {
        let response = context
            .read_response(id)
            .unwrap_or_else(|| panic!("элемент {id:?} не создан"));
        assert!(
            screen.contains_rect(response.rect),
            "интерактивный элемент {id:?} вне экрана: {:?}",
            response.rect
        );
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
