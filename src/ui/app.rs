#[cfg(debug_assertions)]
mod capture;

use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    thread,
};

use eframe::egui::{
    self, Align, Align2, Color32, Id, Layout, RichText, Sense, Stroke, TextStyle, TextWrapMode,
    Vec2, WidgetText,
};
use osu_skin_builder::core::{
    exporter::{ExportReport, export_skin, validate_export},
    importer::import_path,
    model::{AssetKind, BackgroundMode, Category, PreviewTab, Project},
    preview_engine::{
        ReplayLibraryEntry, ReplayLibraryPrefs, ReplayTrack, SongsIndex, build_songs_index,
        load_replay_prefs, load_songs_index, replay_compatibility, save_replay_prefs,
        save_songs_index,
    },
    project::{load_project, save_project},
    registry::{self, KnownElement},
};

use super::{
    audio::AudioPlayer,
    icons::{self, Icon},
    intro::Intro,
    motion::{Easing, Motion, timing},
    preview::{self, Playback},
    preview_audio::PreviewAudio,
    preview_session::PreviewSession,
    scale::{self, UiScale},
    settings::UiSettings,
    texture::{AssetKey, TextureCache, TextureSnapshot},
    theme,
    widgets::{self, ButtonStyle},
};

pub struct SkinBuilderApp {
    project: Project,
    category: Category,
    category_scroll_offset: f32,
    previous_category: Option<Category>,
    preview_tab: PreviewTab,
    previous_preview_tab: Option<PreviewTab>,
    active_skin: Option<u64>,
    closing_sources: std::collections::HashSet<u64>,
    source_close_confirmation: Option<(u64, usize)>,
    next_source_id: u64,
    project_path: Option<PathBuf>,
    search: String,
    filter: ElementFilter,
    collapsing_cards: std::collections::HashSet<&'static str>,
    selection_version: u64,
    element_cache: Option<ElementCache>,
    include_credits: bool,
    ui_scale: UiScale,
    playback: Playback,
    preview_options_open: bool,
    reference: preview::ReferenceOverlay,
    preview_session: PreviewSession,
    preview_audio: PreviewAudio,
    replay_library_open: bool,
    replay_library_query: String,
    replay_library_prefs: ReplayLibraryPrefs,
    replay_library_prefs_path: PathBuf,
    renaming_replay: Option<(String, String)>,
    relocating_replay: Option<(String, PathBuf)>,
    replay_import_request: u64,
    songs_index: Option<SongsIndex>,
    songs_index_cache_path: PathBuf,
    songs_index_request: u64,
    history_undo: Vec<HistoryEntry>,
    history_redo: Vec<HistoryEntry>,
    settings: UiSettings,
    settings_path: PathBuf,
    settings_open: bool,
    intro: Option<Intro>,
    intro_transform_active: bool,
    init_ready: bool,
    init_error: Option<String>,
    clear_confirmation: Option<(Category, usize)>,
    #[cfg(debug_assertions)]
    capture: Option<capture::Capture>,
    audio: AudioPlayer,
    textures: TextureCache,
    motion: Motion,
    toasts: Vec<Toast>,
    next_toast_id: u64,
    sender: Sender<Message>,
    receiver: Receiver<Message>,
    busy: Option<&'static str>,
    status: String,
    dialog: Option<AppDialog>,
    export_report: Option<(PathBuf, ExportReport)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ElementFilter {
    All,
    Selected,
    Unselected,
}

impl ElementFilter {
    fn index(self) -> usize {
        match self {
            Self::All => 0,
            Self::Selected => 1,
            Self::Unselected => 2,
        }
    }

    fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Selected,
            2 => Self::Unselected,
            _ => Self::All,
        }
    }
}

#[derive(Clone, Copy)]
enum Severity {
    Info,
    Success,
    Warning,
    Error,
}

impl Severity {
    fn icon(self) -> Icon {
        match self {
            Self::Info => Icon::Info,
            Self::Success => Icon::Success,
            Self::Warning => Icon::Warning,
            Self::Error => Icon::Error,
        }
    }

    fn colour(self) -> Color32 {
        match self {
            Self::Info => theme::ACCENT,
            Self::Success => theme::SUCCESS,
            Self::Warning => theme::WARNING,
            Self::Error => theme::ERROR,
        }
    }
}

#[derive(Clone)]
struct AppDialog {
    title: String,
    text: String,
    severity: Severity,
}

/// Снимок изменяемого пользователем состояния проекта.
/// Настройки предпросмотра, карта, реплей и настройки окна сюда не входят.
#[derive(Clone)]
struct ProjectState {
    selections: std::collections::BTreeMap<String, u64>,
    sources: Vec<osu_skin_builder::core::model::ImportedSkin>,
    active_skin: Option<u64>,
}

impl ProjectState {
    fn equivalent(&self, other: &Self) -> bool {
        self.selections == other.selections
            && self.active_skin == other.active_skin
            && self.sources.len() == other.sources.len()
            && self
                .sources
                .iter()
                .zip(&other.sources)
                .all(|(a, b)| a.id == b.id)
    }
}

#[derive(Clone)]
struct HistoryEntry {
    label: &'static str,
    before: ProjectState,
    after: ProjectState,
    /// Менялся ли список скинов (удаление источника). Для обычного выбора
    /// источники не перезаписываются, чтобы отмена не откатывала импорт.
    sources_changed: bool,
}

#[derive(Clone)]
struct Toast {
    id: u64,
    title: String,
    detail: String,
    severity: Severity,
    expires: f64,
    undo: Option<HistoryEntry>,
}

const HISTORY_LIMIT: usize = 100;

#[derive(Clone, Copy)]
enum BulkAction {
    TakeAll(u64),
    Clear,
    RemoveSource(u64),
}

struct SourceOption {
    id: u64,
    name: String,
    available: bool,
    complete: bool,
    file_count: usize,
    has_hd: bool,
    frame_count: usize,
}

struct ReplayRow {
    id: String,
    display_name: String,
    player_name: String,
    path: PathBuf,
    available: bool,
    favorite: bool,
    matching: bool,
    /// Карта с тем же MD5, найденная в фоновом индексе `osu! Songs`.
    songs_map: Option<PathBuf>,
}

enum ReplayLibraryAction {
    Bind(PathBuf, bool),
    ToggleFavorite(String),
    StartRename(String, String),
    CommitRename(String, String),
    CancelRename,
    Remove(String),
    Relocate(String),
    BuildSongsIndex,
    OpenSongsMap(PathBuf),
}

fn replay_row(
    ui: &mut egui::Ui,
    row: &ReplayRow,
    renaming: &mut Option<(String, String)>,
    action: &mut Option<ReplayLibraryAction>,
) {
    ui.horizontal_wrapped(|ui| {
        if let Some((id, text)) = renaming.as_mut()
            && *id == row.id
        {
            ui.add(egui::TextEdit::singleline(text).desired_width(180.0));
            if ui.button("Сохранить").clicked() {
                *action = Some(ReplayLibraryAction::CommitRename(id.clone(), text.clone()));
            }
            if ui.button("Отмена").clicked() {
                *action = Some(ReplayLibraryAction::CancelRename);
            }
            return;
        }
        let title = if row.available {
            format!("{} · {}", row.display_name, row.player_name)
        } else {
            format!("{} · Источник не найден", row.display_name)
        };
        ui.label(RichText::new(title).font(theme::body_font(11.5)));
        if row.favorite {
            if ui
                .button("★")
                .on_hover_text("Убрать из избранного")
                .clicked()
            {
                *action = Some(ReplayLibraryAction::ToggleFavorite(row.id.clone()));
            }
        } else if ui
            .button("☆")
            .on_hover_text("Добавить в избранное")
            .clicked()
        {
            *action = Some(ReplayLibraryAction::ToggleFavorite(row.id.clone()));
        }
        if ui
            .button("✎")
            .on_hover_text("Переименовать запись библиотеки")
            .clicked()
        {
            *action = Some(ReplayLibraryAction::StartRename(
                row.id.clone(),
                row.display_name.clone(),
            ));
        }
        if row.available && ui.button("Привязать").clicked() {
            *action = Some(ReplayLibraryAction::Bind(row.path.clone(), !row.matching));
        }
        if !row.matching
            && let Some(map) = &row.songs_map
            && ui
                .button("Карта из Songs")
                .on_hover_text(format!("Открыть найденную по MD5 карту: {}", map.display()))
                .clicked()
        {
            *action = Some(ReplayLibraryAction::OpenSongsMap(map.clone()));
        }
        if !row.available
            && ui
                .button("Указать путь заново")
                .on_hover_text("Файл не найден по сохранённому пути")
                .clicked()
        {
            *action = Some(ReplayLibraryAction::Relocate(row.id.clone()));
        }
        if ui
            .button("Убрать")
            .on_hover_text("Убрать из библиотеки; файл .osr на диске останется")
            .clicked()
        {
            *action = Some(ReplayLibraryAction::Remove(row.id.clone()));
        }
    });
}

struct ElementCache {
    query: String,
    filter: ElementFilter,
    selection_version: u64,
    by_category: std::collections::HashMap<Category, Vec<&'static KnownElement>>,
}

impl ElementCache {
    fn new(query: String, filter: ElementFilter, selection_version: u64) -> Self {
        Self {
            query,
            filter,
            selection_version,
            by_category: std::collections::HashMap::new(),
        }
    }
}

enum Message {
    Initialized(Result<UiSettings, String>),
    Imported(
        u64,
        Result<osu_skin_builder::core::model::ImportedSkin, String>,
    ),
    ProjectLoaded(Result<(Project, PathBuf), String>),
    ProjectSaved(Result<PathBuf, String>),
    Exported(Result<(PathBuf, ExportReport), String>),
    MapLoaded(
        u64,
        Result<osu_skin_builder::core::preview_engine::BeatmapSetDocument, String>,
    ),
    ReplayLibraryLoaded(
        Result<
            (
                osu_skin_builder::core::preview_engine::ReplayLibrary,
                osu_skin_builder::core::preview_engine::ReplayLibraryPrefs,
            ),
            String,
        >,
    ),
    ReplayLoaded(
        u64,
        bool,
        Result<osu_skin_builder::core::preview_engine::ReplayTrack, String>,
    ),
    ReplaysImported(
        u64,
        Vec<(
            PathBuf,
            Result<osu_skin_builder::core::preview_engine::ReplayTrack, String>,
        )>,
    ),
    SongsIndexBuilt(u64, SongsIndex),
}

impl SkinBuilderApp {
    pub fn new() -> Self {
        let (sender, receiver) = mpsc::channel();
        let cache_dir = UiSettings::path()
            .parent()
            .unwrap_or_else(|| std::path::Path::new(""))
            .join("cache");
        let songs_index_cache_path = cache_dir.join("songs-index.json");
        let mut app = Self {
            project: Project::default(),
            category: Category::Gameplay,
            category_scroll_offset: 0.0,
            previous_category: None,
            preview_tab: PreviewTab::Gameplay,
            previous_preview_tab: None,
            active_skin: None,
            closing_sources: std::collections::HashSet::new(),
            source_close_confirmation: None,
            next_source_id: 1,
            project_path: None,
            search: String::new(),
            filter: ElementFilter::All,
            collapsing_cards: std::collections::HashSet::new(),
            selection_version: 0,
            element_cache: None,
            include_credits: true,
            ui_scale: UiScale::new(1.0),
            playback: Playback::default(),
            preview_options_open: false,
            reference: preview::ReferenceOverlay::default(),
            preview_session: PreviewSession::new(cache_dir.clone()),
            preview_audio: PreviewAudio::default(),
            replay_library_open: false,
            replay_library_query: String::new(),
            replay_library_prefs: ReplayLibraryPrefs::default(),
            replay_library_prefs_path: cache_dir.join("replay-library.json"),
            renaming_replay: None,
            relocating_replay: None,
            replay_import_request: 0,
            songs_index: load_songs_index(&songs_index_cache_path),
            songs_index_cache_path,
            songs_index_request: 0,
            history_undo: Vec::new(),
            history_redo: Vec::new(),
            settings: UiSettings::default(),
            settings_path: UiSettings::path(),
            settings_open: false,
            intro: Some(Intro::new(false)),
            intro_transform_active: false,
            init_ready: false,
            init_error: None,
            clear_confirmation: None,
            #[cfg(debug_assertions)]
            capture: capture::Capture::new(),
            audio: AudioPlayer::default(),
            textures: TextureCache::default(),
            motion: Motion::default(),
            toasts: Vec::new(),
            next_toast_id: 1,
            sender,
            receiver,
            busy: None,
            status: "Добавьте .osk, .zip или папку, чтобы начать.".into(),
            dialog: None,
            export_report: None,
        };
        app.spawn_initialization();
        app
    }

    fn spawn_initialization(&mut self) {
        self.init_ready = false;
        self.init_error = None;
        let path = self.settings_path.clone();
        let sender = self.sender.clone();
        thread::spawn(move || {
            let result = UiSettings::load(&path).map_err(|error| error.to_string());
            let _ = sender.send(Message::Initialized(result));
        });
    }

    /// Заставка блокирует ввод рабочего пространства, пока активна.
    fn intro_blocks_input(&self) -> bool {
        self.intro
            .as_ref()
            .is_some_and(Intro::blocks_input)
    }

    /// Синхронный прогресс проявления workspace (одинаков для всех панелей).
    fn intro_region_progress(&self, index: usize) -> f32 {
        self.intro
            .as_ref()
            .map_or(1.0, |intro| intro.region_progress(index))
    }

    /// Удалить состояние заставки (завершена, пропущена или отключена настройкой).
    pub(crate) fn disable_intro(&mut self) {
        self.intro = None;
    }

    /// Синхронное появление workspace: общий fade + scale 0.99 → 1 на слое
    /// фоновых панелей. Во время заставки ввод всё равно заблокирован.
    fn apply_intro_workspace_transform(&mut self, context: &egui::Context) {
        let scale = self.intro.as_ref().map_or(1.0, Intro::workspace_scale);
        if (scale - 1.0).abs() > 1.0e-4 {
            let centre = context.screen_rect().center();
            let translation = centre.to_vec2() * (1.0 - scale);
            context.set_transform_layer(
                egui::LayerId::background(),
                egui::emath::TSTransform::new(translation, scale),
            );
            self.intro_transform_active = true;
        } else if self.intro_transform_active {
            context.set_transform_layer(
                egui::LayerId::background(),
                egui::emath::TSTransform::IDENTITY,
            );
            self.intro_transform_active = false;
        }
    }

    fn receive_messages(&mut self, context: &egui::Context) {
        while let Ok(message) = self.receiver.try_recv() {
            self.busy = None;
            match message {
                Message::Initialized(result) => match result {
                    Ok(settings) => {
                        self.ui_scale.set_immediate(settings.interface_scale);
                        self.project.preview = settings.preview.clone();
                        self.motion.set_reduced_motion(settings.reduced_motion);
                        self.playback.playing = !settings.reduced_motion;
                        if let Some(intro) = self.intro.as_mut() {
                            intro.set_reduced_motion(settings.reduced_motion);
                        }
                        if !settings.show_intro {
                            self.disable_intro();
                        }
                        self.settings = settings;
                        self.init_ready = true;
                    }
                    Err(error) => {
                        self.init_error = Some(error);
                    }
                },
                Message::Imported(id, result) => match result {
                    Ok(source) => {
                        self.status = format!(
                            "Импортирован «{}»: {} файлов.",
                            source.name,
                            source.files.len()
                        );
                        self.push_toast(
                            context,
                            Severity::Success,
                            "Скин импортирован",
                            format!("{} · {} файлов", source.name, source.files.len()),
                        );
                        if !source.warnings.is_empty() {
                            self.push_dialog(
                                "Скин импортирован с замечаниями",
                                source.warnings.join("\n"),
                                Severity::Warning,
                                context,
                            );
                        }
                        self.active_skin = Some(id);
                        self.project.sources.push(source);
                        self.textures.clear();
                    }
                    Err(error) => self.show_error("Не удалось импортировать скин", error, context),
                },
                Message::ProjectLoaded(result) => match result {
                    Ok((project, path)) => {
                        self.audio.stop();
                        self.next_source_id = project.next_source_id();
                        self.active_skin = project.sources.first().map(|source| source.id);
                        self.project = project;
                        self.history_undo.clear();
                        self.history_redo.clear();
                        self.selection_changed();
                        self.project_path = Some(path.clone());
                        self.textures.clear();
                        self.status = format!("Проект открыт: {}", path.display());
                        self.push_toast(
                            context,
                            Severity::Success,
                            "Проект открыт",
                            path.display().to_string(),
                        );
                        self.motion.restart(context, Id::new(("scene", "category")));
                        self.motion.restart(context, Id::new(("scene", "preview")));
                    }
                    Err(error) => self.show_error("Не удалось открыть проект", error, context),
                },
                Message::ProjectSaved(result) => match result {
                    Ok(path) => {
                        self.project_path = Some(path.clone());
                        self.status = format!("Проект сохранён: {}", path.display());
                        self.push_toast(
                            context,
                            Severity::Success,
                            "Проект сохранён",
                            path.display().to_string(),
                        );
                    }
                    Err(error) => self.show_error("Не удалось сохранить проект", error, context),
                },
                Message::Exported(result) => match result {
                    Ok((path, report)) => {
                        self.status =
                            format!("Готово: {} ({} файлов).", path.display(), report.file_count);
                        self.push_toast(
                            context,
                            Severity::Success,
                            "Скин скомпилирован",
                            format!("{} файлов · {}", report.file_count, path.display()),
                        );
                        self.export_report = Some((path, report));
                        self.motion.restart(context, Id::new("export_dialog"));
                    }
                    Err(error) => self.show_error("Не удалось скомпилировать скин", error, context),
                },
                Message::MapLoaded(request, result) => {
                    if request != self.preview_session.map_request {
                        continue;
                    }
                    match result {
                        Ok(set) => {
                            let title = set
                                .maps
                                .first()
                                .map(|map| {
                                    format!("{} — {}", map.metadata.artist, map.metadata.title)
                                })
                                .unwrap_or_else(|| "Карта загружена".into());
                            self.preview_session.set_map_set(set);
                            self.playback.playing = false;
                            self.status = format!("{title}. Выберите сложность и реплей.");
                            self.push_toast(context, Severity::Success, "Карта загружена", title);
                        }
                        Err(error) => self.show_error("Не удалось открыть карту", error, context),
                    }
                }
                Message::ReplayLibraryLoaded(result) => match result {
                    Ok((mut library, prefs)) => {
                        library.apply_prefs(&prefs);
                        self.status = format!(
                            "Библиотека реплеев: {} записей, {} ошибок.",
                            library.entries.len(),
                            library.errors.len()
                        );
                        self.preview_session.replay_library = library;
                        self.replay_library_prefs = prefs;
                    }
                    Err(error) => {
                        self.show_error("Не удалось прочитать библиотеку реплеев", error, context)
                    }
                },
                Message::ReplayLoaded(request, manual, result) => {
                    if request != self.preview_session.replay_request {
                        continue;
                    }
                    match result {
                        Ok(replay) => {
                            let player = replay.metadata.player_name.clone();
                            let relocation = self.relocating_replay.take();
                            match if manual {
                                self.preview_session.set_replay_manual(replay)
                            } else {
                                self.preview_session.set_replay(replay)
                            } {
                                Ok(()) => {
                                    if let Some((id, path)) = relocation {
                                        self.relocate_replay_entry(&id, &path);
                                    }
                                    self.status = if manual {
                                        format!(
                                            "Реплей игрока {player} подобран вручную — синхронизация не гарантирована."
                                        )
                                    } else {
                                        format!("Реплей игрока {player} привязан по MD5 карты.")
                                    };
                                    if manual {
                                        self.push_toast(
                                            context,
                                            Severity::Warning,
                                            "Реплей подобран вручную",
                                            "Синхронизация с картой не гарантирована",
                                        );
                                    }
                                }
                                Err(reason) => {
                                    // Сессия не меняется: карта остаётся доступной без реплея.
                                    self.show_error("Реплей не подходит к карте", reason, context);
                                }
                            }
                        }
                        Err(error) => {
                            self.relocating_replay = None;
                            self.show_error("Не удалось открыть реплей", error, context);
                        }
                    }
                }
                Message::ReplaysImported(request, loaded) => {
                    if request != self.replay_import_request {
                        continue;
                    }
                    let mut tracks = Vec::new();
                    let mut errors = Vec::new();
                    for (path, result) in loaded {
                        match result {
                            Ok(replay) => {
                                self.add_replay_to_library(&path, &replay);
                                tracks.push(replay);
                            }
                            Err(error) => errors.push(format!("{}: {error}", path.display())),
                        }
                    }
                    if !errors.is_empty() {
                        self.push_dialog(
                            "Не все реплеи прочитаны",
                            errors.join("\n"),
                            Severity::Warning,
                            context,
                        );
                    }
                    if tracks.is_empty() {
                        self.status = "Реплеи не импортированы.".into();
                        continue;
                    }
                    let imported = tracks.len();
                    if imported == 1 {
                        // Одиночный выбор сохраняет прежнее поведение: сразу
                        // привязываем реплей или показываем конкретную причину отказа.
                        match self.preview_session.set_replay(tracks.remove(0)) {
                            Ok(()) => {
                                self.status =
                                    "Реплей импортирован в библиотеку и привязан по MD5 карты."
                                        .into();
                            }
                            Err(reason) => {
                                self.status = format!(
                                    "Реплей добавлен в библиотеку; привязка не выполнена (записей: {imported})."
                                );
                                self.show_error("Реплей не подходит к карте", reason, context);
                            }
                        }
                        continue;
                    }
                    let map = self.preview_session.current_map().cloned();
                    let compatible = map.as_ref().and_then(|map| {
                        tracks
                            .iter()
                            .position(|replay| replay_compatibility(map, replay).is_compatible())
                    });
                    self.replay_library_open = true;
                    if let Some(index) = compatible {
                        let replay = tracks.remove(index);
                        let player = replay.metadata.player_name.clone();
                        match self.preview_session.set_replay(replay) {
                            Ok(()) => {
                                self.status = format!(
                                    "В библиотеку добавлено реплеев: {imported}; привязан совместимый реплей игрока {player}."
                                );
                            }
                            Err(reason) => {
                                self.show_error("Реплей не подходит к карте", reason, context);
                            }
                        }
                    } else {
                        self.status = format!(
                            "В библиотеку добавлено реплеев: {imported}; совместимых с текущей картой нет."
                        );
                    }
                    self.push_toast(
                        context,
                        Severity::Info,
                        "Реплеи добавлены в библиотеку",
                        format!("Файлов: {imported}"),
                    );
                }
                Message::SongsIndexBuilt(request, index) => {
                    if request != self.songs_index_request {
                        continue;
                    }
                    self.status = format!(
                        "Индекс osu! Songs: {} карт (просмотрено .osu: {}).",
                        index.len(),
                        index.scanned
                    );
                    if !index.errors.is_empty() {
                        self.push_toast(
                            context,
                            Severity::Warning,
                            "Индекс osu! Songs собран с замечаниями",
                            format!("Карт: {} · замечаний: {}", index.len(), index.errors.len()),
                        );
                    }
                    self.songs_index = Some(index);
                }
            }
            context.request_repaint();
        }
        if self.busy.is_some() {
            context.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn push_toast(
        &mut self,
        context: &egui::Context,
        severity: Severity,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) {
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        let now = context.input(|input| input.time);
        self.toasts.push(Toast {
            id,
            title: title.into(),
            detail: detail.into(),
            severity,
            expires: if matches!(severity, Severity::Error) {
                f64::INFINITY
            } else {
                now + timing::TOAST
            },
            undo: None,
        });
        self.toasts.sort_by_key(|toast| toast.id);
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
        self.motion.restart(context, Id::new(("toast", id)));
    }

    fn push_dialog(
        &mut self,
        title: impl Into<String>,
        text: impl Into<String>,
        severity: Severity,
        context: &egui::Context,
    ) {
        self.dialog = Some(AppDialog {
            title: title.into(),
            text: text.into(),
            severity,
        });
        self.motion.restart(context, Id::new("app_dialog"));
    }

    fn show_error(&mut self, title: &str, error: String, context: &egui::Context) {
        self.status = error.clone();
        self.push_dialog(title, error, Severity::Error, context);
    }

    fn save_settings(&mut self, context: &egui::Context) {
        if let Err(error) = self.settings.save(&self.settings_path) {
            self.push_toast(
                context,
                Severity::Error,
                "Настройки не сохранены",
                error.to_string(),
            );
        }
    }

    fn import_archive(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Добавить скин")
            .add_filter("osu! skin / ZIP", &["osk", "zip"])
            .pick_file()
        else {
            return;
        };
        self.spawn_import(path);
    }

    fn import_folder(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Добавить папку скина")
            .pick_folder()
        else {
            return;
        };
        self.spawn_import(path);
    }

    fn spawn_import(&mut self, path: PathBuf) {
        let id = self.next_source_id;
        self.next_source_id += 1;
        self.busy = Some("Импорт скина…");
        self.status = format!("Импорт: {}", path.display());
        let sender = self.sender.clone();
        thread::spawn(move || {
            let result = import_path(&path, id).map_err(|error| error.to_string());
            let _ = sender.send(Message::Imported(id, result));
        });
    }

    fn open_project(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Открыть проект")
            .add_filter("osu! Skin Builder project", &["json"])
            .pick_file()
        else {
            return;
        };
        self.busy = Some("Открытие проекта…");
        let sender = self.sender.clone();
        thread::spawn(move || {
            let result = load_project(&path)
                .map(|project| (project, path))
                .map_err(|error| error.to_string());
            let _ = sender.send(Message::ProjectLoaded(result));
        });
    }

    fn save_project(&mut self, choose_path: bool) {
        let path = if choose_path {
            None
        } else {
            self.project_path.clone()
        };
        let Some(path) = path.or_else(|| {
            rfd::FileDialog::new()
                .set_title("Сохранить проект")
                .add_filter("osu! Skin Builder project", &["json"])
                .set_file_name(format!(
                    "{}.osb.json",
                    safe_file_name(&self.project.result_name)
                ))
                .save_file()
        }) else {
            return;
        };
        self.busy = Some("Сохранение проекта…");
        let project = self.project.clone();
        let sender = self.sender.clone();
        thread::spawn(move || {
            let result = save_project(&project, &path)
                .map(|()| path)
                .map_err(|error| error.to_string());
            let _ = sender.send(Message::ProjectSaved(result));
        });
    }

    fn compile_skin(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Скомпилировать .osk")
            .add_filter("osu! skin", &["osk"])
            .set_file_name(format!("{}.osk", safe_file_name(&self.project.result_name)))
            .save_file()
        else {
            return;
        };
        self.busy = Some("Компиляция .osk…");
        self.status = "Формирование архива…".into();
        let project = self.project.clone();
        let include_credits = self.include_credits;
        let sender = self.sender.clone();
        thread::spawn(move || {
            let result = export_skin(&project, &path, include_credits)
                .map(|report| (path, report))
                .map_err(|error| error.to_string());
            let _ = sender.send(Message::Exported(result));
        });
    }

    fn handle_shortcuts(&mut self, context: &egui::Context) {
        if self.intro_blocks_input() {
            return;
        }
        let escape =
            context.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if escape {
            if self.replay_library_open {
                self.replay_library_open = false;
            } else if self.settings_open {
                self.settings_open = false;
            } else if self.clear_confirmation.is_some() {
                self.clear_confirmation = None;
            } else if self.source_close_confirmation.is_some() {
                self.source_close_confirmation = None;
            } else if self.dialog.is_some() {
                self.dialog = None;
            } else if self.export_report.is_some() {
                self.export_report = None;
            }
        }
        let (open, save, save_as, zoom_in, zoom_out, zoom_reset) = context.input_mut(|input| {
            (
                input.consume_key(egui::Modifiers::CTRL, egui::Key::O),
                input.consume_key(egui::Modifiers::CTRL, egui::Key::S),
                input.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::S),
                input.consume_key(egui::Modifiers::CTRL, egui::Key::Plus)
                    || input.consume_key(egui::Modifiers::CTRL, egui::Key::Equals),
                input.consume_key(egui::Modifiers::CTRL, egui::Key::Minus),
                input.consume_key(egui::Modifiers::CTRL, egui::Key::Num0),
            )
        });
        if self.busy.is_none() {
            if open {
                self.open_project();
            } else if save || save_as {
                self.save_project(save_as);
            }
        }
        if zoom_in || zoom_out {
            self.settings.interface_scale =
                scale::step(self.settings.interface_scale, if zoom_in { 1 } else { -1 });
            self.ui_scale.set_immediate(self.settings.interface_scale);
        }
        if zoom_reset {
            self.settings.interface_scale = 1.0;
            self.ui_scale.set_immediate(1.0);
        }
        if zoom_in || zoom_out || zoom_reset {
            self.save_settings(context);
        }
        // Ctrl+Shift+Z / Ctrl+Y — повтор, Ctrl+Z — отмена. Работает только для
        // выбора и массовых действий; карта, реплей и настройки не меняются.
        let redo_key = context.input_mut(|input| {
            input.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::Z)
                || input.consume_key(egui::Modifiers::CTRL, egui::Key::Y)
        });
        let undo_key =
            context.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, egui::Key::Z));
        if redo_key {
            self.redo_history(context);
        } else if undo_key {
            self.undo_last(context);
        }
    }

    fn top_panel(&mut self, context: &egui::Context) {
        egui::TopBottomPanel::top("top_bar")
            .exact_height(theme::size::HEADER)
            .frame(
                egui::Frame::new()
                    .fill(theme::APP_BG)
                    .inner_margin(egui::Margin::symmetric(16, 7)),
            )
            .show(context, |ui| {
                if self.intro_blocks_input() {
                    ui.disable();
                }
                ui.set_opacity(self.intro_region_progress(0));
                let width = ui.available_width();
                let compact = width < 1120.0;
                let micro = width < 820.0;
                ui.horizontal(|ui| {
                    self.brand(ui, compact);
                    let brand_width = if compact { 52.0 } else { 194.0 };
                    let actions_width = if micro {
                        206.0
                    } else if compact {
                        400.0
                    } else {
                        588.0
                    };
                    let tabs_width = (width - brand_width - actions_width - 16.0).max(60.0);
                    let sources: Vec<_> = self
                        .project
                        .sources
                        .iter()
                        .map(|source| {
                            (
                                source.id,
                                source.name.clone(),
                                source.display_author().to_owned(),
                                source.origin.clone(),
                            )
                        })
                        .collect();
                    ui.allocate_ui_with_layout(
                        Vec2::new(tabs_width, 46.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            egui::ScrollArea::horizontal()
                                .id_salt("loaded_skin_tabs")
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    self.source_tabs(ui, &sources);
                                });
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::button(
                            ui,
                            &mut self.motion,
                            Id::new("application_settings"),
                            Some(Icon::Settings),
                            if micro { "" } else { "Настройки" },
                            ButtonStyle::Secondary,
                            true,
                            Vec2::new(if compact { 36.0 } else { 122.0 }, 34.0),
                        )
                        .clicked()
                        {
                            self.settings_open = true;
                            self.motion.restart(context, Id::new("settings_drawer"));
                        }
                        if widgets::button(
                            ui,
                            &mut self.motion,
                            Id::new("save_project"),
                            compact.then_some(Icon::File),
                            if micro { "" } else { "Сохранить" },
                            ButtonStyle::Ghost,
                            self.busy.is_none(),
                            Vec2::new(if micro { 36.0 } else { 106.0 }, 34.0),
                        )
                        .on_disabled_hover_text("Дождитесь завершения текущей операции")
                        .clicked()
                        {
                            self.save_project(false);
                        }
                        if widgets::button(
                            ui,
                            &mut self.motion,
                            Id::new("open_project"),
                            compact.then_some(Icon::Folder),
                            if micro { "" } else { "Открыть" },
                            ButtonStyle::Ghost,
                            self.busy.is_none(),
                            Vec2::new(if micro { 36.0 } else { 98.0 }, 34.0),
                        )
                        .on_disabled_hover_text("Дождитесь завершения текущей операции")
                        .clicked()
                        {
                            self.open_project();
                        }
                        if widgets::button(
                            ui,
                            &mut self.motion,
                            Id::new("import_folder"),
                            Some(Icon::Folder),
                            if compact { "" } else { "Папка" },
                            ButtonStyle::Secondary,
                            self.busy.is_none(),
                            Vec2::new(if compact { 36.0 } else { 88.0 }, 34.0),
                        )
                        .on_disabled_hover_text("Импорт уже выполняется")
                        .clicked()
                        {
                            self.import_folder();
                        }
                        if widgets::button(
                            ui,
                            &mut self.motion,
                            Id::new("import_archive"),
                            Some(Icon::Add),
                            if micro {
                                ""
                            } else if compact {
                                "Скин"
                            } else {
                                "Добавить скин"
                            },
                            ButtonStyle::AccentSurface,
                            self.busy.is_none(),
                            Vec2::new(
                                if micro {
                                    38.0
                                } else if compact {
                                    94.0
                                } else {
                                    150.0
                                },
                                34.0,
                            ),
                        )
                        .on_disabled_hover_text("Импорт уже выполняется")
                        .clicked()
                        {
                            self.import_archive();
                        }
                    });
                });
                let line = ui.available_rect_before_wrap();
                ui.painter().line_segment(
                    [line.left_bottom(), line.right_bottom()],
                    Stroke::new(1.0_f32, theme::DIVIDER),
                );
            });
    }

    fn brand(&self, ui: &mut egui::Ui, compact: bool) {
        let width = if compact { 52.0 } else { 194.0 };
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 46.0), Sense::hover());
        let centre = if compact {
            rect.center()
        } else {
            rect.left_center() + Vec2::new(16.0, 0.0)
        };
        let ring: Vec<egui::Pos2> = (0..=24)
            .map(|index| {
                let angle = index as f32 / 24.0 * std::f32::consts::TAU * (300.0 / 360.0);
                centre + Vec2::new(angle.cos(), angle.sin()) * 12.0
            })
            .collect();
        ui.painter()
            .add(egui::Shape::line(ring, Stroke::new(1.8_f32, theme::TEXT)));
        let direction = Vec2::angled(-35.0_f32.to_radians()) * 9.0;
        ui.painter().line_segment(
            [centre - direction, centre + direction],
            Stroke::new(2.0_f32, theme::ACCENT),
        );
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                centre + Vec2::new(11.0, -14.0),
                centre + Vec2::new(15.0, -10.0),
                centre + Vec2::new(11.0, -6.0),
                centre + Vec2::new(7.0, -10.0),
            ],
            theme::ACCENT,
            Stroke::NONE,
        ));
        if !compact {
            ui.painter().text(
                rect.left_center() + Vec2::new(40.0, -7.0),
                Align2::LEFT_CENTER,
                "Skin Builder",
                theme::display_font(17.0),
                theme::TEXT,
            );
            ui.painter().text(
                rect.left_center() + Vec2::new(40.0, 11.0),
                Align2::LEFT_CENTER,
                "для osu!stable",
                theme::body_font(10.5),
                theme::TEXT_TERTIARY,
            );
        }
    }

    fn source_tabs(&mut self, ui: &mut egui::Ui, sources: &[(u64, String, String, PathBuf)]) {
        if sources.is_empty() {
            ui.add_space(8.0);
            ui.label(
                RichText::new("Скины не загружены")
                    .color(theme::TEXT_TERTIARY)
                    .font(theme::body_font(theme::type_scale::SMALL)),
            );
            return;
        }
        let mut active_rect = egui::Rect::NOTHING;
        let mut close_requested = None;
        let mut completed = Vec::new();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for (id, name, author, origin) in sources {
                let tab_id = Id::new(("source_tab", id));
                let selected = self.active_skin == Some(*id);
                let closing = self.closing_sources.contains(id);
                let collapse = if closing {
                    self.motion.progress(
                        ui.ctx(),
                        Id::new(("close_source", id)),
                        timing::PANEL,
                        Easing::EaseInOutCubic,
                    )
                } else {
                    0.0
                };
                if collapse >= 1.0 {
                    completed.push(*id);
                    continue;
                }
                let full_width = (name.chars().count() as f32 * 7.1 + 69.0).clamp(128.0, 198.0);
                let width = full_width * (1.0 - collapse);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 40.0), Sense::hover());
                let response = ui.interact(rect, tab_id, Sense::click());
                let hover = self.motion.value(
                    ui.ctx(),
                    Id::new((tab_id, "hover")),
                    if response.hovered() { 1.0 } else { 0.0 },
                    timing::MICRO,
                    Easing::EaseOutCubic,
                );
                ui.painter().rect_filled(
                    rect,
                    7,
                    theme::mix(Color32::TRANSPARENT, theme::SURFACE_SECONDARY, hover),
                );
                if width >= 72.0 {
                    let colour = self.motion.colour(
                        ui.ctx(),
                        Id::new((tab_id, "colour")),
                        theme::source_colour(*id),
                        timing::CONTROL,
                    );
                    widgets::source_marker(
                        ui.painter(),
                        egui::Rect::from_center_size(
                            rect.left_center() + Vec2::new(13.0, 0.0),
                            Vec2::new(5.0, 14.0),
                        ),
                        colour,
                    );
                    let galley = WidgetText::from(
                        RichText::new(name).font(theme::body_font(theme::type_scale::BODY)),
                    )
                    .into_galley(
                        ui,
                        Some(TextWrapMode::Truncate),
                        (width - 69.0).max(12.0),
                        TextStyle::Body,
                    );
                    ui.painter().galley(
                        rect.left_center() + Vec2::new(26.0, -galley.size().y * 0.5),
                        galley,
                        if selected {
                            theme::TEXT
                        } else {
                            theme::TEXT_SECONDARY
                        },
                    );
                    if !closing {
                        let close_rect = egui::Rect::from_center_size(
                            rect.right_center() - Vec2::new(15.0, 0.0),
                            Vec2::splat(24.0),
                        );
                        let close = ui.interact(
                            close_rect,
                            Id::new(("close_source_tab", id)),
                            Sense::click(),
                        );
                        let close_hover = self.motion.value(
                            ui.ctx(),
                            Id::new(("close_source_tab_hover", id)),
                            if close.hovered() { 1.0 } else { 0.0 },
                            timing::MICRO,
                            Easing::EaseOutCubic,
                        );
                        ui.painter().rect_filled(
                            close_rect,
                            5,
                            theme::mix(Color32::TRANSPARENT, theme::SURFACE_RAISED, close_hover),
                        );
                        icons::draw(
                            ui.painter(),
                            Icon::Close,
                            close_rect.shrink(5.0),
                            theme::mix(theme::TEXT_TERTIARY, theme::TEXT, close_hover),
                        );
                        if close.clicked() {
                            close_requested = Some(*id);
                        }
                        close.on_hover_text(format!("Убрать «{name}» из проекта"));
                    }
                }
                if response.clicked() && close_requested != Some(*id) && !closing {
                    self.active_skin = Some(*id);
                }
                response.on_hover_text(format!("{author}\n{}", origin.display()));
                if selected {
                    active_rect = rect;
                }
            }
        });
        if let Some(id) = close_requested {
            let used = self
                .project
                .selections
                .values()
                .filter(|source| **source == id)
                .count();
            if used > 0 {
                self.source_close_confirmation = Some((id, used));
            } else {
                self.begin_close_source(ui.ctx(), id);
            }
        }
        for id in completed {
            self.remove_source_now(ui.ctx(), id);
        }
        if active_rect != egui::Rect::NOTHING {
            let target = egui::Rect::from_min_size(
                active_rect.left_bottom() - Vec2::new(10.0, 3.0),
                Vec2::new((active_rect.width() - 20.0).max(0.0), 2.0),
            );
            widgets::moving_marker(
                ui,
                &mut self.motion,
                Id::new("source_tab_indicator"),
                target,
                false,
                None,
                false,
            );
        }
    }

    fn begin_close_source(&mut self, context: &egui::Context, id: u64) {
        if self.closing_sources.insert(id) {
            self.motion.restart(context, Id::new(("close_source", id)));
        }
    }

    fn remove_source_now(&mut self, context: &egui::Context, id: u64) {
        let Some(index) = self
            .project
            .sources
            .iter()
            .position(|source| source.id == id)
        else {
            self.closing_sources.remove(&id);
            return;
        };
        let before = self.snapshot();
        let source = self.project.sources.remove(index);
        self.project.selections.retain(|_, source| *source != id);
        self.selection_changed();
        if self.active_skin == Some(id) {
            self.active_skin = self
                .project
                .sources
                .get(index)
                .or_else(|| self.project.sources.get(index.saturating_sub(1)))
                .or_else(|| self.project.sources.first())
                .map(|source| source.id);
        }
        self.closing_sources.remove(&id);
        self.audio.stop();
        self.status = format!("Скин «{}» убран из проекта.", source.name);
        self.push_toast(
            context,
            Severity::Info,
            "Скин убран",
            format!("«{}» · можно отменить", source.name),
        );
        let entry = self.record_history("удаление скина", before);
        if let Some(toast) = self.toasts.last_mut() {
            toast.undo = entry;
            toast.expires += 3.0;
        }
    }

    fn bottom_panel(&mut self, context: &egui::Context) {
        egui::TopBottomPanel::bottom("bottom_bar")
            .exact_height(theme::size::FOOTER)
            .frame(
                egui::Frame::new()
                    .fill(theme::APP_BG)
                    .inner_margin(egui::Margin::symmetric(18, 10)),
            )
            .show(context, |ui| {
                if self.intro_blocks_input() {
                    ui.disable();
                }
                ui.set_opacity(self.intro_region_progress(0));
                let selected = registry::total_selected(&self.project);
                let total = registry::REGISTRY.len();
                let compact = ui.available_width() < 900.0;
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(if compact { 116.0 } else { 184.0 }, 48.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.label(
                                RichText::new(format!("Выбрано {selected} из {total}"))
                                    .font(theme::body_font(theme::type_scale::BODY)),
                            );
                            if !compact {
                                ui.add_space(5.0);
                                widgets::progress_bar(
                                    ui,
                                    &mut self.motion,
                                    Id::new("total_progress"),
                                    selected as f32 / total as f32,
                                    176.0,
                                );
                            }
                        },
                    );
                    ui.add_space(12.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(if compact { 144.0 } else { 260.0 }, 50.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            if !compact {
                                ui.label(
                                    RichText::new("Название скина")
                                        .font(theme::body_font(10.5))
                                        .color(theme::TEXT_TERTIARY),
                                );
                            }
                            ui.add(
                                egui::TextEdit::singleline(&mut self.project.result_name)
                                    .desired_width(if compact { 136.0 } else { 248.0 })
                                    .hint_text("Название готового скина")
                                    .font(TextStyle::Body),
                            );
                        },
                    );
                    if widgets::toggle(
                        ui,
                        &mut self.motion,
                        Id::new("include_credits"),
                        self.include_credits,
                        "credits.txt",
                    )
                    .clicked()
                    {
                        self.include_credits = !self.include_credits;
                    }
                    if let Some(busy) = self.busy {
                        ui.add_space(8.0);
                        ui.spinner();
                        ui.label(
                            RichText::new(busy)
                                .color(theme::TEXT_SECONDARY)
                                .font(theme::body_font(theme::type_scale::SMALL)),
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::button(
                            ui,
                            &mut self.motion,
                            Id::new("compile_skin"),
                            Some(Icon::Compile),
                            if compact {
                                ""
                            } else {
                                "Скомпилировать скин"
                            },
                            ButtonStyle::Primary,
                            self.busy.is_none(),
                            Vec2::new(if compact { 44.0 } else { 214.0 }, 42.0),
                        )
                        .on_disabled_hover_text("Дождитесь завершения текущей операции")
                        .clicked()
                        {
                            self.compile_skin_with_context(context);
                        }
                    });
                });
                let line = ui.available_rect_before_wrap();
                ui.painter().line_segment(
                    [line.left_top(), line.right_top()],
                    Stroke::new(1.0_f32, theme::DIVIDER),
                );
            });
    }

    fn compile_skin_with_context(&mut self, context: &egui::Context) {
        let validation = validate_export(&self.project, self.include_credits);
        if !validation.errors.is_empty() {
            self.push_dialog(
                "Проверка перед экспортом",
                validation.errors.join("\n"),
                Severity::Error,
                context,
            );
            return;
        }
        self.compile_skin();
    }

    fn categories_panel(&mut self, context: &egui::Context) {
        let screen_width = context.screen_rect().width();
        let compact = screen_width < 1080.0;
        let width = if compact {
            if screen_width < 720.0 { 56.0 } else { 64.0 }
        } else {
            theme::size::NAV_WIDTH + ((screen_width - 1280.0) * 0.015).clamp(0.0, 14.0)
        };
        egui::SidePanel::left("categories")
            .exact_width(width)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::SURFACE)
                    .inner_margin(egui::Margin::symmetric(10, 12)),
            )
            .show(context, |ui| {
                if self.intro_blocks_input() {
                    ui.disable();
                }
                ui.set_opacity(self.intro_region_progress(1));
                if !compact {
                    ui.label(RichText::new("Библиотека элементов").font(theme::display_font(15.0)));
                    ui.add_space(12.0);
                }
                let groups: &[(&str, &[Category])] = &[
                    (
                        "Редактор",
                        &[
                            Category::Gameplay,
                            Category::Spinner,
                            Category::Cursor,
                            Category::Hitsounds,
                            Category::Numbers,
                            Category::SkinIni,
                        ],
                    ),
                    (
                        "Интерфейс",
                        &[
                            Category::Menu,
                            Category::SongSelect,
                            Category::Results,
                            Category::PauseFail,
                            Category::Mods,
                        ],
                    ),
                    (
                        "Игровые режимы",
                        &[Category::Taiko, Category::Catch, Category::Mania],
                    ),
                ];
                let mut active_rect = egui::Rect::NOTHING;
                let output = egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (group, categories) in groups {
                            ui.add_space(4.0);
                            if !compact {
                                ui.label(
                                    RichText::new(*group)
                                        .font(theme::body_font(10.5))
                                        .color(theme::TEXT_TERTIARY),
                                );
                                ui.add_space(4.0);
                            }
                            for category in *categories {
                                let selected = registry::selected_count(&self.project, *category);
                                let total = registry::elements_in(*category).count();
                                let response = if compact {
                                    widgets::nav_compact(
                                        ui,
                                        &mut self.motion,
                                        Id::new(("category", category)),
                                        category.label(),
                                        self.category == *category,
                                    )
                                } else {
                                    widgets::nav_row(
                                        ui,
                                        &mut self.motion,
                                        Id::new(("category", category)),
                                        category.label(),
                                        &format!("{selected}/{total}"),
                                        self.category == *category,
                                    )
                                };
                                if response.clicked() && self.category != *category {
                                    self.previous_category = Some(self.category);
                                    self.category = *category;
                                    self.motion.restart(context, Id::new(("scene", "category")));
                                }
                                if self.category == *category {
                                    active_rect = response.rect;
                                }
                                ui.add_space(2.0);
                            }
                            ui.add_space(8.0);
                        }
                    });
                let scroll_offset = output.state.offset.y;
                let scrolled = (scroll_offset - self.category_scroll_offset).abs() > f32::EPSILON;
                self.category_scroll_offset = scroll_offset;
                if active_rect != egui::Rect::NOTHING {
                    let target = egui::Rect::from_center_size(
                        active_rect.left_center() + Vec2::new(2.0, 0.0),
                        Vec2::new(3.0, 18.0),
                    );
                    widgets::moving_marker(
                        ui,
                        &mut self.motion,
                        Id::new("category_indicator"),
                        target,
                        true,
                        Some(output.inner_rect),
                        scrolled,
                    );
                }
            });
    }

    fn central_panel(&mut self, context: &egui::Context) {
        let screen_width = context.screen_rect().width();
        let width = if screen_width < 720.0 {
            224.0
        } else if screen_width < 1080.0 {
            260.0
        } else if screen_width < 1300.0 {
            288.0
        } else {
            theme::size::LIST_WIDTH
        };
        egui::SidePanel::left("elements_panel")
            .exact_width(width)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::APP_BG)
                    .inner_margin(egui::Margin::symmetric(12, 12)),
            )
            .show(context, |ui| {
                ui.painter().rect_filled(ui.max_rect(), 0.0, theme::APP_BG);
                if self.intro_blocks_input() {
                    ui.disable();
                }
                ui.set_opacity(self.intro_region_progress(2));
                let selected = registry::selected_count(&self.project, self.category);
                let total = registry::elements_in(self.category).count();
                ui.label(
                    RichText::new(self.category.label())
                        .font(theme::display_font(theme::type_scale::TITLE)),
                );
                ui.label(
                    RichText::new(format!("Выбрано {selected} из {total} элементов"))
                        .font(theme::body_font(theme::type_scale::SMALL))
                        .color(theme::TEXT_SECONDARY),
                );
                ui.add_space(14.0);
                if self.project.sources.is_empty() {
                    self.empty_sources(ui, context);
                    return;
                }
                self.source_summary(ui, context);
                ui.add_space(10.0);
                self.search_and_filter(ui, context);
                ui.add_space(12.0);
                let transition = self.motion.progress(
                    context,
                    Id::new(("scene", "category")),
                    timing::SCREEN,
                    Easing::EaseOutCubic,
                );
                let scene_rect = ui.available_rect_before_wrap();
                ui.allocate_rect(scene_rect, Sense::hover());
                if let Some(previous) = self.previous_category.filter(|_| transition < 1.0) {
                    let rect = scene_rect.translate(Vec2::new(-6.0 * (1.0 - transition), 0.0));
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |ui| {
                        ui.set_clip_rect(scene_rect.intersect(ui.clip_rect()));
                        ui.disable();
                        ui.set_opacity(1.0 - transition);
                        self.element_list(ui, context, previous);
                    });
                }
                let rect = scene_rect.translate(Vec2::new(8.0 * (1.0 - transition), 0.0));
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |ui| {
                    ui.set_clip_rect(scene_rect.intersect(ui.clip_rect()));
                    ui.set_opacity(transition);
                    self.element_list(ui, context, self.category);
                });
                if transition >= 1.0 {
                    self.previous_category = None;
                }
            });
    }

    fn empty_sources(&mut self, ui: &mut egui::Ui, _context: &egui::Context) {
        let available = ui.available_rect_before_wrap();
        let centre = available.center() - Vec2::new(0.0, 20.0);
        icons::draw(
            ui.painter(),
            Icon::Empty,
            egui::Rect::from_center_size(centre - Vec2::new(0.0, 66.0), Vec2::splat(54.0)),
            theme::TEXT_TERTIARY,
        );
        ui.painter().text(
            centre - Vec2::new(0.0, 18.0),
            Align2::CENTER_CENTER,
            "Начните с исходных скинов",
            theme::display_font(19.0),
            theme::TEXT,
        );
        ui.painter().text(
            centre + Vec2::new(0.0, 10.0),
            Align2::CENTER_CENTER,
            "Добавьте .osk, .zip или распакованную папку.",
            theme::body_font(theme::type_scale::BODY),
            theme::TEXT_SECONDARY,
        );
        let row_width = available.width().min(312.0).max(160.0);
        let stacked = row_width < 260.0;
        let buttons = egui::Rect::from_center_size(
            centre + Vec2::new(0.0, if stacked { 76.0 } else { 58.0 }),
            Vec2::new(row_width, if stacked { 80.0 } else { 36.0 }),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(buttons), |ui| {
            let gap = ui.spacing().item_spacing.x;
            let button_width = if stacked {
                row_width
            } else {
                ((row_width - gap) * 0.5).max(80.0)
            };
            let draw_buttons = |ui: &mut egui::Ui, app: &mut Self| {
                if widgets::button(
                    ui,
                    &mut app.motion,
                    Id::new("empty_add_archive"),
                    Some(Icon::Add),
                    "Добавить скин",
                    ButtonStyle::AccentSurface,
                    true,
                    Vec2::new(button_width, 36.0),
                )
                .clicked()
                {
                    app.import_archive();
                }
                if widgets::button(
                    ui,
                    &mut app.motion,
                    Id::new("empty_add_folder"),
                    Some(Icon::Folder),
                    "Выбрать папку",
                    ButtonStyle::Secondary,
                    true,
                    Vec2::new(button_width, 36.0),
                )
                .clicked()
                {
                    app.import_folder();
                }
            };
            if stacked {
                ui.vertical(|ui| draw_buttons(ui, self));
            } else {
                ui.horizontal(|ui| draw_buttons(ui, self));
            }
        });
    }

    fn source_summary(&mut self, ui: &mut egui::Ui, context: &egui::Context) {
        egui::Frame::new()
            .fill(theme::SURFACE)
            .corner_radius(6)
            .inner_margin(egui::Margin::symmetric(10, 7))
            .show(ui, |ui| {
                let active = self.active_skin.and_then(|id| self.project.source(id));
                let active_name = active
                    .map(|source| source.name.clone())
                    .unwrap_or_else(|| "Выбрать скин…".into());
                let mut choice = None;
                widgets::dropdown(
                    ui,
                    &mut self.motion,
                    Id::new("bulk_source"),
                    active_name,
                    self.active_skin.map(theme::source_colour),
                    ui.available_width(),
                    true,
                    |ui, motion| {
                        for source in &self.project.sources {
                            if widgets::menu_item(
                                ui,
                                motion,
                                Id::new(("bulk_source", source.id)),
                                &source.name,
                                self.active_skin == Some(source.id),
                                true,
                                Some(theme::source_colour(source.id)),
                            )
                            .clicked()
                            {
                                choice = Some(source.id);
                            }
                        }
                    },
                );
                if let Some(id) = choice {
                    self.active_skin = Some(id);
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let more_width = if self.active_skin.is_some() {
                        36.0
                    } else {
                        0.0
                    };
                    let take_width = (ui.available_width() - 78.0 - more_width - 8.0).max(84.0);
                    if widgets::button(
                        ui,
                        &mut self.motion,
                        Id::new("take_category_all"),
                        None,
                        "Взять всё",
                        ButtonStyle::AccentSurface,
                        self.active_skin.is_some(),
                        Vec2::new(take_width, 30.0),
                    )
                    .on_hover_text("Взять всё из выбранного скина")
                    .clicked()
                        && let Some(source) = self.active_skin
                    {
                        self.apply_bulk(context, BulkAction::TakeAll(source));
                    }
                    if widgets::button(
                        ui,
                        &mut self.motion,
                        Id::new("clear_category"),
                        None,
                        "Очистить",
                        ButtonStyle::Ghost,
                        true,
                        Vec2::new(78.0, 30.0),
                    )
                    .on_hover_text("Очистить категорию")
                    .clicked()
                    {
                        let selected = self
                            .project
                            .selections
                            .keys()
                            .filter(|id| {
                                registry::element_by_id(id)
                                    .is_some_and(|element| element.category == self.category)
                            })
                            .count();
                        if selected > 8 {
                            self.clear_confirmation = Some((self.category, selected));
                        } else {
                            self.apply_bulk(context, BulkAction::Clear);
                        }
                    }
                    let mut remove_source = false;
                    if self.active_skin.is_some() {
                        widgets::dropdown(
                            ui,
                            &mut self.motion,
                            Id::new("category_more"),
                            "⋯",
                            None,
                            32.0,
                            true,
                            |ui, motion| {
                                if widgets::menu_item(
                                    ui,
                                    motion,
                                    Id::new("remove_source_from_category"),
                                    "Убрать этот скин",
                                    false,
                                    true,
                                    None,
                                )
                                .on_hover_text(
                                    "Сбросить только элементы активного скина в этой категории",
                                )
                                .clicked()
                                {
                                    remove_source = true;
                                }
                            },
                        );
                    }
                    if remove_source && let Some(source) = self.active_skin {
                        self.apply_bulk(context, BulkAction::RemoveSource(source));
                    }
                });
            });
    }

    fn apply_bulk(&mut self, context: &egui::Context, action: BulkAction) {
        let before = self.snapshot();
        let (count, title, detail) = match action {
            BulkAction::TakeAll(source) => {
                let count = registry::take_all(&mut self.project, self.category, source);
                let name = self
                    .project
                    .source(source)
                    .map(|source| source.name.clone())
                    .unwrap_or_default();
                (
                    count,
                    "Категория заполнена",
                    format!("Из «{name}» изменено групп: {count}"),
                )
            }
            BulkAction::Clear => {
                let count = registry::clear_category(&mut self.project, self.category);
                (
                    count,
                    "Категория очищена",
                    format!("«{}» · сброшено групп: {count}", self.category.label()),
                )
            }
            BulkAction::RemoveSource(source) => {
                let count = registry::remove_source(&mut self.project, self.category, source);
                let name = self
                    .project
                    .source(source)
                    .map(|source| source.name.clone())
                    .unwrap_or_default();
                (
                    count,
                    "Источник убран из категории",
                    format!("«{name}» · сброшено групп: {count}"),
                )
            }
        };
        if count == 0 {
            return;
        }
        self.selection_changed();
        if registry::elements_in(self.category)
            .any(|element| element.asset_kind == AssetKind::Audio)
        {
            self.audio.stop();
        }
        for element in registry::elements_in(self.category) {
            self.motion
                .restart(context, Id::new(("card_flash", element.id)));
        }
        self.status = detail.clone();
        self.push_toast(context, Severity::Info, title, detail);
        let entry = self.record_history(title, before);
        if let Some(toast) = self.toasts.last_mut() {
            toast.undo = entry;
            toast.expires += 3.0;
        }
    }

    fn search_and_filter(&mut self, ui: &mut egui::Ui, _context: &egui::Context) {
        egui::Frame::new()
            .fill(theme::SURFACE_SECONDARY)
            .corner_radius(6)
            .inner_margin(egui::Margin::symmetric(9, 3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    icons::draw(
                        ui.painter(),
                        Icon::Search,
                        egui::Rect::from_center_size(
                            ui.cursor().min + Vec2::new(8.0, 12.0),
                            Vec2::splat(15.0),
                        ),
                        theme::TEXT_TERTIARY,
                    );
                    ui.add_space(22.0);
                    let clear_width = if self.search.is_empty() { 0.0 } else { 28.0 };
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .frame(false)
                            .desired_width((ui.available_width() - clear_width).max(80.0))
                            .hint_text("Поиск по названию или файлу")
                            .font(TextStyle::Body),
                    );
                    if !self.search.is_empty()
                        && widgets::button(
                            ui,
                            &mut self.motion,
                            Id::new("clear_search"),
                            Some(Icon::Close),
                            "",
                            ButtonStyle::Ghost,
                            true,
                            Vec2::new(24.0, 24.0),
                        )
                        .on_hover_text("Очистить поиск")
                        .clicked()
                    {
                        self.search.clear();
                    }
                });
            });
        ui.add_space(4.0);
        if let Some(index) = widgets::segmented(
            ui,
            &mut self.motion,
            Id::new("element_filter"),
            &["Все", "Выбрано", "Не выбрано"],
            self.filter.index(),
        ) {
            self.filter = ElementFilter::from_index(index);
        }
    }

    fn selection_changed(&mut self) {
        self.selection_version = self.selection_version.wrapping_add(1);
        self.element_cache = None;
    }

    fn snapshot(&self) -> ProjectState {
        ProjectState {
            selections: self.project.selections.clone(),
            sources: self.project.sources.clone(),
            active_skin: self.active_skin,
        }
    }

    /// Запоминает изменение выбора/источников для Ctrl+Z / Ctrl+Shift+Z.
    /// Карта, реплей, настройки окна и предпросмотра не затрагиваются.
    fn record_history(
        &mut self,
        label: &'static str,
        before: ProjectState,
    ) -> Option<HistoryEntry> {
        let after = self.snapshot();
        if before.equivalent(&after) {
            return None;
        }
        let sources_changed = before.sources.len() != after.sources.len();
        let entry = HistoryEntry {
            label,
            before,
            after,
            sources_changed,
        };
        self.history_undo.push(entry.clone());
        if self.history_undo.len() > HISTORY_LIMIT {
            self.history_undo.remove(0);
        }
        self.history_redo.clear();
        Some(entry)
    }

    fn restore_state(&mut self, context: &egui::Context, state: &ProjectState, sources: bool) {
        if sources {
            self.project.sources = state.sources.clone();
        }
        registry::restore_selections(&mut self.project, state.selections.clone());
        self.active_skin = state.active_skin;
        self.closing_sources.clear();
        self.collapsing_cards.clear();
        self.selection_changed();
        self.audio.stop();
        self.textures.clear();
        for element in registry::elements_in(self.category) {
            self.motion
                .restart(context, Id::new(("card_flash", element.id)));
        }
        context.request_repaint();
    }

    fn undo_history(&mut self, context: &egui::Context, entry: HistoryEntry) {
        self.restore_state(context, &entry.before, entry.sources_changed);
        self.status = format!("Отменено: {}.", entry.label);
        self.history_redo.push(entry);
        if self.history_redo.len() > HISTORY_LIMIT {
            self.history_redo.remove(0);
        }
    }

    fn redo_history(&mut self, context: &egui::Context) {
        let Some(entry) = self.history_redo.pop() else {
            self.status = "Повторять нечего.".into();
            return;
        };
        self.restore_state(context, &entry.after, entry.sources_changed);
        self.status = format!("Повторено: {}.", entry.label);
        self.history_undo.push(entry);
    }

    fn undo_last(&mut self, context: &egui::Context) {
        let Some(entry) = self.history_undo.pop() else {
            self.status = "Отменять нечего.".into();
            return;
        };
        self.undo_history(context, entry);
    }

    fn filtered_elements(&mut self, category: Category) -> Vec<&'static KnownElement> {
        let query = self.search.to_lowercase();
        let matches_cache = self.element_cache.as_ref().is_some_and(|cache| {
            cache.query == query
                && cache.filter == self.filter
                && cache.selection_version == self.selection_version
        });
        if !matches_cache {
            self.element_cache = Some(ElementCache::new(
                query.clone(),
                self.filter,
                self.selection_version,
            ));
        }
        let filter = self.filter;
        let selections = &self.project.selections;
        let cache = self
            .element_cache
            .as_mut()
            .expect("element cache initialized");
        cache
            .by_category
            .entry(category)
            .or_insert_with(|| {
                registry::elements_in(category)
                    .filter(|element| {
                        let matches_search = query.is_empty()
                            || element.label.to_lowercase().contains(&query)
                            || element.file_pattern.to_lowercase().contains(&query);
                        let selected = selections.contains_key(element.id);
                        matches_search
                            && match filter {
                                ElementFilter::All => true,
                                ElementFilter::Selected => selected,
                                ElementFilter::Unselected => !selected,
                            }
                    })
                    .collect()
            })
            .clone()
    }

    fn element_list(&mut self, ui: &mut egui::Ui, context: &egui::Context, category: Category) {
        let elements = if self.collapsing_cards.is_empty() {
            self.filtered_elements(category)
        } else {
            let query = self.search.to_lowercase();
            registry::elements_in(category)
                .filter(|element| {
                    let matches_search = query.is_empty()
                        || element.label.to_lowercase().contains(&query)
                        || element.file_pattern.to_lowercase().contains(&query);
                    let selected = self.project.selections.contains_key(element.id);
                    (matches_search || self.collapsing_cards.contains(element.id))
                        && match self.filter {
                            ElementFilter::All => true,
                            ElementFilter::Selected => selected,
                            ElementFilter::Unselected => {
                                !selected || self.collapsing_cards.contains(element.id)
                            }
                        }
                })
                .collect()
        };
        if elements.is_empty() {
            let rect = ui.available_rect_before_wrap();
            let centre = rect.center();
            icons::draw(
                ui.painter(),
                Icon::Search,
                egui::Rect::from_center_size(centre - Vec2::new(0.0, 44.0), Vec2::splat(32.0)),
                theme::TEXT_TERTIARY,
            );
            ui.painter().text(
                centre,
                Align2::CENTER_CENTER,
                "По текущему фильтру ничего не найдено",
                theme::body_font(theme::type_scale::BODY),
                theme::TEXT_SECONDARY,
            );
            let button_rect =
                egui::Rect::from_center_size(centre + Vec2::new(0.0, 42.0), Vec2::new(150.0, 32.0));
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(button_rect), |ui| {
                if widgets::button(
                    ui,
                    &mut self.motion,
                    Id::new("reset_filters"),
                    None,
                    "Сбросить фильтры",
                    ButtonStyle::Secondary,
                    true,
                    Vec2::new(150.0, 32.0),
                )
                .clicked()
                {
                    self.search.clear();
                    self.filter = ElementFilter::All;
                    self.motion.restart(context, Id::new(("scene", "category")));
                }
            });
            return;
        }
        let scroll = egui::ScrollArea::vertical()
            .id_salt(("element_cards", category))
            .auto_shrink([false, false]);
        if self.collapsing_cards.is_empty() {
            scroll.show_rows(ui, theme::size::CARD + 6.0, elements.len(), |ui, rows| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for row in rows {
                    self.element_card(ui, context, elements[row]);
                }
            });
        } else {
            scroll.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for element in elements {
                    if !self.element_card(ui, context, element) {
                        self.collapsing_cards.remove(element.id);
                    }
                }
            });
        }
    }

    fn element_card(
        &mut self,
        ui: &mut egui::Ui,
        context: &egui::Context,
        element: &KnownElement,
    ) -> bool {
        let collapsing = self.collapsing_cards.contains(element.id);
        let collapse = if collapsing {
            self.motion.progress(
                context,
                Id::new(("collapse_card", element.id)),
                timing::PANEL,
                Easing::EaseInOutCubic,
            )
        } else {
            0.0
        };
        let current = self.project.selections.get(element.id).copied();
        let sources: Vec<_> = self
            .project
            .sources
            .iter()
            .map(|source| {
                let assets = registry::resolve(source, element);
                SourceOption {
                    id: source.id,
                    name: source.name.clone(),
                    available: assets.available,
                    complete: assets.complete,
                    file_count: assets.files.len(),
                    has_hd: assets.has_hd,
                    frame_count: assets.frame_count,
                }
            })
            .collect();
        let selected_info = current.and_then(|id| sources.iter().find(|source| source.id == id));
        let selected = selected_info.is_some_and(|source| source.available);
        let flash_progress = self.motion.progress(
            context,
            Id::new(("card_flash", element.id)),
            timing::PANEL,
            Easing::EaseOutCubic,
        );
        let flash = 1.0 - flash_progress;
        let base = if selected {
            theme::ACCENT_SURFACE
        } else {
            theme::SURFACE
        };
        let fill = theme::mix(base, theme::ACCENT_SURFACE_HOVER, flash * 0.75);
        let rect = egui::Rect::from_min_size(
            ui.cursor().min,
            Vec2::new(ui.available_width(), theme::size::CARD * (1.0 - collapse)),
        );
        ui.allocate_rect(rect, Sense::hover());
        ui.painter()
            .rect_filled(rect, theme::size::RADIUS_CARD, fill);
        if selected {
            ui.painter().rect_filled(
                egui::Rect::from_min_size(
                    rect.min + Vec2::new(0.0, 12.0),
                    Vec2::new(3.0, rect.height() - 24.0),
                ),
                2,
                theme::ACCENT,
            );
        }

        let content = rect.shrink2(Vec2::new(10.0, 9.0));
        if collapse < 0.85 {
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(content), |ui| {
                ui.set_clip_rect(rect.intersect(ui.clip_rect()));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let narrow = rect.width() < 250.0;
                    if !narrow {
                        let thumbnail = egui::Rect::from_min_size(
                            ui.cursor().min,
                            Vec2::splat(theme::size::THUMBNAIL),
                        );
                        ui.allocate_rect(thumbnail, Sense::hover());
                        let image_key =
                            current
                                .and_then(|id| self.project.source(id))
                                .and_then(|source| {
                                    registry::first_image(source, element).map(|file| {
                                        AssetKey::thumbnail(
                                            source.id,
                                            source.generation,
                                            source.file_path(file),
                                            file.is_hd,
                                        )
                                    })
                                });
                        self.card_thumbnail(ui, context, element, thumbnail, image_key);
                        ui.add_space(10.0);
                    }
                    let audio_path = self.selected_audio_path(element);
                    let audio_width = if audio_path.is_some() { 34.0 } else { 0.0 };
                    let combo_width = if narrow { 78.0 } else { 104.0 };
                    let text_width =
                        (ui.available_width() - combo_width - audio_width - 18.0).max(42.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(text_width, 56.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.add(
                                egui::Label::new(
                                    RichText::new(element.label).font(theme::display_font(12.5)),
                                )
                                .truncate(),
                            )
                            .on_hover_text(element.label);
                            let file_name = selected_file_name(
                                self.project.selected_source(element.id),
                                element,
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&file_name)
                                        .font(theme::mono_font(theme::type_scale::MONO))
                                        .color(theme::TEXT_TERTIARY),
                                )
                                .truncate(),
                            )
                            .on_hover_text(file_name);
                            let state = element_state(selected_info, &sources, element);
                            let state_colour = if selected_info.is_some_and(|info| !info.complete) {
                                theme::WARNING
                            } else if selected {
                                theme::ACCENT
                            } else if sources.iter().all(|source| !source.available) {
                                theme::TEXT_TERTIARY
                            } else {
                                theme::TEXT_SECONDARY
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&state)
                                        .font(theme::body_font(10.8))
                                        .color(state_colour),
                                )
                                .truncate(),
                            )
                            .on_hover_text(state);
                        },
                    );
                    ui.add_space(8.0);
                    let selected_text = current
                        .and_then(|id| sources.iter().find(|source| source.id == id))
                        .map(|source| source.name.clone())
                        .unwrap_or_else(|| "Не выбрано".into());
                    let mut choice = None;
                    let dropdown = widgets::dropdown(
                        ui,
                        &mut self.motion,
                        Id::new(("element_source", element.id)),
                        selected_text.clone(),
                        current.map(theme::source_colour),
                        combo_width,
                        !sources.is_empty(),
                        |ui, motion| {
                            if widgets::menu_item(
                                ui,
                                motion,
                                Id::new(("source_none", element.id)),
                                "Не выбрано",
                                current.is_none(),
                                true,
                                None,
                            )
                            .clicked()
                            {
                                choice = Some(None);
                            }
                            for source in &sources {
                                let label = if source.available {
                                    source.name.clone()
                                } else {
                                    format!("{} (нет)", source.name)
                                };
                                if widgets::menu_item(
                                    ui,
                                    motion,
                                    Id::new(("source_option", element.id, source.id)),
                                    &label,
                                    current == Some(source.id),
                                    source.available,
                                    Some(theme::source_colour(source.id)),
                                )
                                .clicked()
                                {
                                    choice = Some(Some(source.id));
                                }
                            }
                        },
                    );
                    dropdown
                        .on_hover_text(selected_text)
                        .on_disabled_hover_text("Сначала импортируйте скин");
                    if let Some(path) = audio_path {
                        let playing = self.audio.is_playing(&path);
                        let play = widgets::button(
                            ui,
                            &mut self.motion,
                            Id::new(("play_audio", element.id)),
                            Some(if playing { Icon::Stop } else { Icon::Play }),
                            "",
                            if playing {
                                ButtonStyle::AccentSurface
                            } else {
                                ButtonStyle::Ghost
                            },
                            true,
                            Vec2::new(32.0, 32.0),
                        )
                        .on_hover_text(if playing {
                            "Остановить воспроизведение"
                        } else {
                            "Прослушать выбранный звук"
                        });
                        if play.clicked() {
                            match self.audio.toggle(&path) {
                                Ok(playing) => {
                                    if playing {
                                        // Звук элемента скина и аудио карты не должны
                                        // звучать одновременно: ставим карту на паузу.
                                        self.preview_session.state.playing = false;
                                        self.preview_audio.pause();
                                    }
                                    self.status = if playing {
                                        format!("Воспроизведение: {}", element.label)
                                    } else {
                                        "Воспроизведение остановлено.".into()
                                    };
                                    context.request_repaint();
                                }
                                Err(error) => {
                                    self.status = error.clone();
                                    self.push_toast(
                                        context,
                                        Severity::Error,
                                        "Не удалось воспроизвести звук",
                                        error,
                                    );
                                }
                            }
                        }
                    }
                    if let Some(choice) = choice {
                        self.select_source(context, element.id, choice);
                    }
                });
            });
        }
        collapse < 1.0
    }

    fn selected_audio_path(&self, element: &KnownElement) -> Option<PathBuf> {
        if element.asset_kind != AssetKind::Audio {
            return None;
        }
        let source = self.project.selected_source(element.id)?;
        let assets = registry::resolve(source, element);
        let file = assets
            .files
            .iter()
            .find(|file| !file.is_hd)
            .or_else(|| assets.files.first())?;
        Some(source.file_path(file))
    }

    fn card_thumbnail(
        &mut self,
        ui: &mut egui::Ui,
        context: &egui::Context,
        element: &KnownElement,
        rect: egui::Rect,
        image_key: Option<AssetKey>,
    ) {
        ui.painter()
            .rect_filled(rect, 6, Color32::from_rgb(20, 20, 24));
        if image_key.is_some() {
            let painter = ui.painter_at(rect);
            for row in 0..5 {
                for column in 0..5 {
                    if (row + column) % 2 == 0 {
                        let cell = egui::Rect::from_min_size(
                            rect.min + Vec2::new(column as f32 * 10.0, row as f32 * 10.0),
                            Vec2::splat(10.0),
                        );
                        painter.rect_filled(cell, 0.0, Color32::from_rgb(27, 27, 32));
                    }
                }
            }
        }
        let ready = image_key.as_ref().is_some_and(|path| {
            matches!(
                self.textures.state(context, path),
                TextureSnapshot::Ready(_)
            )
        });
        let mix = self.motion.texture(
            context,
            Id::new(("thumbnail", element.id)),
            image_key.as_ref(),
            ready,
        );
        let drawn = mix.paint(
            context,
            &self.textures,
            &ui.painter_at(rect),
            rect.shrink(4.0),
            Color32::WHITE,
            true,
        );
        if !drawn && mix.previous.is_none() {
            let (icon, colour) = if let Some(path) = &image_key {
                match self.textures.state(context, path) {
                    TextureSnapshot::Failed(error) => {
                        ui.interact(
                            rect,
                            Id::new(("thumbnail_error", element.id)),
                            Sense::hover(),
                        )
                        .on_hover_text(error);
                        (Icon::Warning, theme::WARNING)
                    }
                    _ => (Icon::Image, theme::TEXT_TERTIARY),
                }
            } else {
                match element.asset_kind {
                    AssetKind::Audio => (Icon::Audio, theme::TEXT_SECONDARY),
                    AssetKind::Ini => (Icon::File, theme::TEXT_SECONDARY),
                    _ => (Icon::Image, theme::TEXT_TERTIARY),
                }
            };
            icons::draw(
                ui.painter(),
                icon,
                egui::Rect::from_center_size(rect.center(), Vec2::splat(22.0)),
                colour,
            );
        }
    }

    fn select_source(
        &mut self,
        context: &egui::Context,
        element_id: &'static str,
        choice: Option<u64>,
    ) {
        let before = self.snapshot();
        if registry::element_by_id(element_id)
            .is_some_and(|element| element.asset_kind == AssetKind::Audio)
        {
            self.audio.stop();
        }
        if choice.is_some() && self.filter == ElementFilter::Unselected && self.search.is_empty() {
            self.collapsing_cards.insert(element_id);
            self.motion
                .restart(context, Id::new(("collapse_card", element_id)));
        }
        self.project.select(element_id, choice);
        self.record_history("выбор источника", before);
        self.selection_changed();
        self.motion
            .restart(context, Id::new(("card_flash", element_id)));
    }

    fn right_panel(&mut self, context: &egui::Context) {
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
                if self.preview_options_open {
                    self.preview_controls(ui, context);
                    self.parameter_sources(ui, context);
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
            });
    }

    fn preview_toolbar(&mut self, ui: &mut egui::Ui, context: &egui::Context) {
        egui::Frame::new()
            .fill(theme::SURFACE_SECONDARY)
            .inner_margin(egui::Margin::symmetric(8, 4))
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
                    if self.preview_tab == PreviewTab::Gameplay {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
                        });
                    }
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
                    });
                });
            });
    }

    fn preview_source_bar(&mut self, ui: &mut egui::Ui, _context: &egui::Context) {
        use osu_skin_builder::core::preview_engine::PreviewMode;

        egui::Frame::new()
            .fill(theme::SURFACE_SECONDARY)
            .inner_margin(egui::Margin::symmetric(8, 4))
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

    fn preview_controls(&mut self, ui: &mut egui::Ui, context: &egui::Context) {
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

    fn parameter_sources(&mut self, ui: &mut egui::Ui, context: &egui::Context) {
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

    fn choose_background(&mut self) {
        if let Some(path) = choose_background_path() {
            self.project.preview.custom_background = Some(path);
        }
    }

    fn choose_map(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Открыть карту или набор карт")
            .add_filter("osu! beatmap", &["osu", "osz"])
            .pick_file()
        {
            self.spawn_map(path);
        }
    }

    /// Открывает карту или набор .osz в фоне (без файлового I/O в UI-потоке).
    fn spawn_map(&mut self, path: PathBuf) {
        self.preview_session.map_request = self.preview_session.map_request.wrapping_add(1);
        let request = self.preview_session.map_request;
        let cache = self.preview_session.cache_root.clone();
        let sender = self.sender.clone();
        self.busy = Some("Анализ карты…");
        thread::spawn(move || {
            let result =
                osu_skin_builder::core::preview_engine::import_beatmap_source(&path, &cache)
                    .map_err(|error| error.to_string());
            let _ = sender.send(Message::MapLoaded(request, result));
        });
    }

    fn choose_replay(&mut self) {
        let Some(paths) = rfd::FileDialog::new()
            .set_title("Открыть реплей osu!stable (можно выбрать несколько)")
            .add_filter("osu! replay", &["osr"])
            .pick_files()
        else {
            return;
        };
        if !paths.is_empty() {
            // Любой выбор через «Реплей» (один или несколько файлов) попадает
            // в библиотеку; одиночный совместимый реплей сразу привязывается.
            self.import_selected_replays(paths);
        }
    }

    /// Импортирует несколько выбранных .osr в библиотеку и привязывает первый
    /// совместимый с текущей картой реплей. Файлы читаются в фоновом потоке.
    fn import_selected_replays(&mut self, paths: Vec<PathBuf>) {
        self.replay_import_request = self.replay_import_request.wrapping_add(1);
        let request = self.replay_import_request;
        let sender = self.sender.clone();
        self.busy = Some("Импорт реплеев в библиотеку…");
        thread::spawn(move || {
            let loaded = paths
                .into_iter()
                .map(|path| {
                    let result = osu_skin_builder::core::preview_engine::ReplayTrack::load(&path)
                        .map_err(|error| error.to_string());
                    (path, result)
                })
                .collect();
            let _ = sender.send(Message::ReplaysImported(request, loaded));
        });
    }

    fn add_replay_to_library(&mut self, path: &Path, replay: &ReplayTrack) -> ReplayLibraryEntry {
        let mut entry = ReplayLibraryEntry::from_track(path, replay);
        let id = entry.id.clone();
        // Явно выбранный файл снова показывается, даже если запись скрывали.
        self.replay_library_prefs.hidden.remove(&id);
        if let Some(name) = self.replay_library_prefs.custom_names.get(&id).cloned() {
            entry.display_name = name;
        }
        entry.favorite = self.replay_library_prefs.favorites.contains(&id);
        if let Some(existing) = self
            .preview_session
            .replay_library
            .entries
            .iter_mut()
            .find(|existing| existing.id == id)
        {
            *existing = entry.clone();
        } else {
            self.preview_session
                .replay_library
                .entries
                .push(entry.clone());
        }
        self.save_replay_prefs_now();
        entry
    }

    fn choose_songs_index(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Папка osu! Songs для фонового индекса")
            .pick_folder()
        {
            self.songs_index_request = self.songs_index_request.wrapping_add(1);
            let request = self.songs_index_request;
            let sender = self.sender.clone();
            let cache_path = self.songs_index_cache_path.clone();
            self.busy = Some("Индексация osu! Songs…");
            thread::spawn(move || {
                let mut index = build_songs_index(&path);
                if let Err(error) = save_songs_index(&cache_path, &index) {
                    index.errors.push(format!(
                        "Не удалось сохранить кэш индекса {}: {error}",
                        cache_path.display()
                    ));
                }
                let _ = sender.send(Message::SongsIndexBuilt(request, index));
            });
        }
    }

    fn choose_replay_library(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Папка с реплеями")
            .pick_folder()
        {
            let sender = self.sender.clone();
            let prefs_path = self.replay_library_prefs_path.clone();
            self.busy = Some("Сканирование реплеев…");
            thread::spawn(move || {
                let prefs = load_replay_prefs(&prefs_path);
                let mut library =
                    osu_skin_builder::core::preview_engine::scan_replay_library(&path);
                library.apply_prefs(&prefs);
                let _ = sender.send(Message::ReplayLibraryLoaded(Ok((library, prefs))));
            });
        }
    }

    fn spawn_replay(&mut self, path: PathBuf, manual: bool) {
        self.preview_session.replay_request = self.preview_session.replay_request.wrapping_add(1);
        let request = self.preview_session.replay_request;
        let sender = self.sender.clone();
        self.busy = Some("Чтение реплея…");
        thread::spawn(move || {
            let result = osu_skin_builder::core::preview_engine::ReplayTrack::load(&path)
                .map_err(|error| error.to_string());
            let _ = sender.send(Message::ReplayLoaded(request, manual, result));
        });
    }

    fn relocate_replay_entry(&mut self, id: &str, path: &std::path::Path) {
        self.replay_library_prefs
            .relocated
            .insert(id.to_owned(), path.to_string_lossy().into_owned());
        self.replay_library_prefs.hidden.remove(id);
        if let Some(entry) = self.preview_session.replay_library.entry_mut(id) {
            entry.path = path.to_path_buf();
            entry.available = path.is_file();
        }
        self.save_replay_prefs_now();
    }

    fn save_replay_prefs_now(&mut self) {
        if let Err(error) =
            save_replay_prefs(&self.replay_library_prefs_path, &self.replay_library_prefs)
        {
            self.status = format!("Не удалось сохранить пометки библиотеки: {error}");
        }
    }

    /// Убирает запись из библиотеки и скрывает её в сохранённых пометках.
    /// Файл .osr на диске не трогается.
    fn remove_replay_from_library(&mut self, id: &str) {
        self.preview_session
            .replay_library
            .entries
            .retain(|entry| entry.id != id);
        self.replay_library_prefs.hidden.insert(id.to_owned());
        self.replay_library_prefs.favorites.remove(id);
        self.replay_library_prefs.custom_names.remove(id);
        if self
            .renaming_replay
            .as_ref()
            .is_some_and(|(renaming, _)| renaming == id)
        {
            self.renaming_replay = None;
        }
        self.save_replay_prefs_now();
    }

    fn replay_library_dialog(&mut self, context: &egui::Context) {
        if !self.replay_library_open {
            return;
        }
        let map_md5 = self
            .preview_session
            .current_map()
            .map(|map| map.md5.to_lowercase());
        let rows: Vec<ReplayRow> = {
            let songs_index = self.songs_index.as_ref();
            self.preview_session
                .replay_library
                .search(&self.replay_library_query)
                .into_iter()
                .map(|entry| ReplayRow {
                    id: entry.id.clone(),
                    display_name: entry.display_name.clone(),
                    player_name: entry.player_name.clone(),
                    path: entry.path.clone(),
                    available: entry.available,
                    favorite: entry.favorite,
                    matching: entry.game_mode == 0
                        && map_md5
                            .as_ref()
                            .is_some_and(|md5| entry.beatmap_md5.eq_ignore_ascii_case(md5)),
                    songs_map: songs_index
                        .and_then(|index| index.find(&entry.beatmap_md5))
                        .map(Path::to_path_buf),
                })
                .collect()
        };
        let total = self.preview_session.replay_library.entries.len();
        let dir = self
            .preview_session
            .replay_library
            .directory
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "файлы выбраны вручную".into());
        let mut open = self.replay_library_open;
        let mut action: Option<ReplayLibraryAction> = None;
        egui::Window::new("Библиотека реплеев")
            .open(&mut open)
            .default_size([560.0, 440.0])
            .show(context, |ui| {
                ui.label(
                    RichText::new(format!(
                        "Папка: {dir} · записей: {total} · показано: {}",
                        rows.len()
                    ))
                    .font(theme::body_font(10.5))
                    .color(theme::TEXT_TERTIARY),
                );
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button("Индексировать osu! Songs…")
                        .on_hover_text(
                            "Фоновый индекс всех .osu по точному MD5; позволяет найти карту для записи библиотеки",
                        )
                        .clicked()
                    {
                        action = Some(ReplayLibraryAction::BuildSongsIndex);
                    }
                    match &self.songs_index {
                        Some(index) => {
                            ui.label(
                                RichText::new(format!(
                                    "Songs: {} карт · {}",
                                    index.len(),
                                    index.root.display()
                                ))
                                .font(theme::body_font(10.5))
                                .color(theme::TEXT_SECONDARY),
                            )
                            .on_hover_text(format!(
                                "Просмотрено .osu: {} · замечаний: {}",
                                index.scanned,
                                index.errors.len()
                            ));
                        }
                        None => {
                            ui.label(
                                RichText::new("Индекс osu! Songs не построен")
                                    .font(theme::body_font(10.5))
                                    .color(theme::TEXT_TERTIARY),
                            );
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Поиск");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.replay_library_query)
                            .desired_width(260.0)
                            .hint_text("имя, игрок, файл или MD5"),
                    );
                    if !self.replay_library_query.is_empty() && ui.button("Очистить").clicked() {
                        self.replay_library_query.clear();
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("replay_library_list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let matching: Vec<_> = rows.iter().filter(|row| row.matching).collect();
                        let others: Vec<_> = rows.iter().filter(|row| !row.matching).collect();
                        ui.label(
                            RichText::new("Подходящие к текущей карте (точный MD5)")
                                .font(theme::display_font(12.0))
                                .color(theme::ACCENT),
                        );
                        if matching.is_empty() {
                            ui.label(
                                RichText::new("Нет записей, подходящих к выбранной карте")
                                    .font(theme::body_font(11.0))
                                    .color(theme::TEXT_TERTIARY),
                            );
                        }
                        for row in matching {
                            replay_row(ui, row, &mut self.renaming_replay, &mut action);
                        }
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Другие карты")
                                .font(theme::display_font(12.0))
                                .color(theme::TEXT_SECONDARY),
                        );
                        if others.is_empty() {
                            ui.label(
                                RichText::new("Других записей нет")
                                    .font(theme::body_font(11.0))
                                    .color(theme::TEXT_TERTIARY),
                            );
                        }
                        for row in others {
                            replay_row(ui, row, &mut self.renaming_replay, &mut action);
                        }
                        if !self.preview_session.replay_library.errors.is_empty() {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!(
                                    "Ошибок чтения: {}",
                                    self.preview_session.replay_library.errors.len()
                                ))
                                .font(theme::body_font(10.5))
                                .color(theme::WARNING),
                            );
                            for error in self
                                .preview_session
                                .replay_library
                                .errors
                                .iter()
                                .take(5)
                            {
                                ui.label(
                                    RichText::new(error)
                                        .font(theme::body_font(10.0))
                                        .color(theme::TEXT_TERTIARY),
                                );
                            }
                        }
                    });
            });
        self.replay_library_open = open;
        match action {
            Some(ReplayLibraryAction::Bind(path, manual)) => self.spawn_replay(path, manual),
            Some(ReplayLibraryAction::ToggleFavorite(id)) => {
                let favorite = !self.replay_library_prefs.favorites.contains(&id);
                if favorite {
                    self.replay_library_prefs.favorites.insert(id.clone());
                } else {
                    self.replay_library_prefs.favorites.remove(&id);
                }
                if let Some(entry) = self.preview_session.replay_library.entry_mut(&id) {
                    entry.favorite = favorite;
                }
                self.save_replay_prefs_now();
            }
            Some(ReplayLibraryAction::StartRename(id, name)) => {
                self.renaming_replay = Some((id, name));
            }
            Some(ReplayLibraryAction::CommitRename(id, name)) => {
                let name = name.trim().to_owned();
                if name.is_empty() {
                    self.replay_library_prefs.custom_names.remove(&id);
                } else {
                    self.replay_library_prefs
                        .custom_names
                        .insert(id.clone(), name.clone());
                }
                if let Some(entry) = self.preview_session.replay_library.entry_mut(&id) {
                    if !name.is_empty() {
                        entry.display_name = name;
                    }
                }
                self.renaming_replay = None;
                self.save_replay_prefs_now();
            }
            Some(ReplayLibraryAction::CancelRename) => self.renaming_replay = None,
            Some(ReplayLibraryAction::Remove(id)) => self.remove_replay_from_library(&id),
            Some(ReplayLibraryAction::Relocate(id)) => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Указать путь к реплею заново")
                    .add_filter("osu! replay", &["osr"])
                    .pick_file()
                {
                    self.relocating_replay = Some((id, path.clone()));
                    self.spawn_replay(path, true);
                }
            }
            Some(ReplayLibraryAction::BuildSongsIndex) => self.choose_songs_index(),
            Some(ReplayLibraryAction::OpenSongsMap(path)) => {
                // Карта откроется в фоне; диалог библиотеки остаётся открытым,
                // и запись реплея автоматически перейдёт в «Подходящие».
                self.spawn_map(path);
            }
            None => {}
        }
    }

    fn reference_comparison_panel(&mut self, ui: &mut egui::Ui, _context: &egui::Context) {
        egui::Frame::new()
            .fill(theme::SURFACE)
            .corner_radius(6)
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut self.reference.enabled, "Наложение");
                    if widgets::button(
                        ui,
                        &mut self.motion,
                        Id::new("reference_pick_screenshot"),
                        Some(Icon::Folder),
                        "Скриншот…",
                        ButtonStyle::Secondary,
                        true,
                        Vec2::new(104.0, 26.0),
                    )
                    .clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("Изображения", &["png", "jpg", "jpeg", "webp"])
                            .pick_file()
                    {
                        self.reference.screenshot_path = Some(path);
                        self.reference.enabled = true;
                    }
                    ui.label(
                        RichText::new("Время (мс):")
                            .font(theme::mono_font(11.0))
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.add(
                        egui::DragValue::new(&mut self.reference.timestamp_ms)
                            .speed(10.0)
                            .range(0.0..=600_000.0),
                    );
                    if widgets::button(
                        ui,
                        &mut self.motion,
                        Id::new("reference_seek_pause"),
                        None,
                        "К времени и пауза",
                        ButtonStyle::Secondary,
                        true,
                        Vec2::new(124.0, 26.0),
                    )
                    .clicked()
                    {
                        self.preview_session.state.playing = false;
                        self.preview_session.seek(self.reference.timestamp_ms);
                        self.reference.enabled = true;
                    }
                    ui.label(
                        RichText::new("Прозрачность:")
                            .font(theme::mono_font(11.0))
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.add(egui::Slider::new(&mut self.reference.opacity, 0.0..=1.0).show_value(false));
                    ui.checkbox(&mut self.reference.show_playfield_bounds, "Playfield");
                    ui.checkbox(&mut self.reference.show_object_centers, "Центры");
                    ui.checkbox(&mut self.reference.difference_mode, "Разница");
                });
                if !self.reference.cases.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Эталоны:")
                                .font(theme::body_font(11.0))
                                .color(theme::TEXT_SECONDARY),
                        );
                        let mut chosen: Option<usize> = None;
                        egui::ComboBox::from_id_salt("reference_cases_combo")
                            .selected_text("Выбрать из reference_cases.json")
                            .show_ui(ui, |ui| {
                                for (index, case) in self.reference.cases.iter().enumerate() {
                                    let label = format!("{} @ {:.0} мс", case.notes, case.time_ms);
                                    if ui.selectable_label(false, label).clicked() {
                                        chosen = Some(index);
                                    }
                                }
                            });
                        if let Some(index) = chosen
                            && let Some(case) = self.reference.cases.get(index).cloned()
                        {
                            self.reference.screenshot_path = Some(case.screenshot_path);
                            self.reference.timestamp_ms = case.time_ms;
                            self.reference.enabled = true;
                            self.preview_session.state.playing = false;
                            self.preview_session.seek(case.time_ms);
                        }
                    });
                }
            });
    }

    fn settings_drawer(&mut self, context: &egui::Context) {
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
        let width = 360.0_f32.min(screen.width() - 32.0);
        let height = screen.height() - theme::size::HEADER;
        let position = egui::pos2(
            screen.right() - width + (1.0 - openness) * 16.0,
            screen.top() + theme::size::HEADER,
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
                    .inner_margin(egui::Margin::symmetric(16, 0))
                    .show(ui, |ui| {
                        ui.set_width(width - 32.0);
                        ui.set_height(height);
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(width - 32.0, 48.0),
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
                                            Vec2::new(32.0, 32.0),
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
                            .max_height(height - 110.0)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.add_space(12.0);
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
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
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
                                    Vec2::new(ui.available_width(), 34.0),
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
                                ui.add_space(16.0);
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
                                        Vec2::new(ui.available_width(), 34.0),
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
                                    Vec2::new(ui.available_width(), 34.0),
                                )
                                .clicked()
                                {
                                    self.settings.preview.playback_speed =
                                        if half { 1.0 } else { 0.5 };
                                    changed = true;
                                }
                                ui.add_space(16.0);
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
                                ui.add_space(20.0);
                            });
                        widgets::separator(ui);
                        ui.allocate_ui_with_layout(
                            Vec2::new(width - 32.0, 54.0),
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
                                    Vec2::new(96.0, 34.0),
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

    fn show_dialogs(&mut self, context: &egui::Context) {
        if let Some((id, count)) = self.source_close_confirmation {
            let name = self
                .project
                .source(id)
                .map(|source| source.name.clone())
                .unwrap_or_default();
            let mut decision = None;
            egui::Window::new("Убрать исходный скин")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .frame(
                    egui::Frame::new()
                        .fill(theme::SURFACE_SECONDARY)
                        .corner_radius(10)
                        .inner_margin(18.0),
                )
                .show(context, |ui| {
                    ui.set_width(390.0);
                    ui.label(format!(
                        "Убрать «{name}» и сбросить {count} выбранных групп?"
                    ));
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Остальные источники и их элементы сохранятся.")
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        if widgets::button(
                            ui,
                            &mut self.motion,
                            Id::new("confirm_close_source"),
                            None,
                            "Убрать скин",
                            ButtonStyle::Primary,
                            true,
                            Vec2::new(140.0, 34.0),
                        )
                        .clicked()
                        {
                            decision = Some(true);
                        }
                        if widgets::button(
                            ui,
                            &mut self.motion,
                            Id::new("cancel_close_source"),
                            None,
                            "Отмена",
                            ButtonStyle::Secondary,
                            true,
                            Vec2::new(100.0, 34.0),
                        )
                        .clicked()
                        {
                            decision = Some(false);
                        }
                    });
                });
            match decision {
                Some(true) => {
                    self.source_close_confirmation = None;
                    self.begin_close_source(context, id);
                }
                Some(false) => self.source_close_confirmation = None,
                None => {}
            }
        }
        if let Some((category, count)) = self.clear_confirmation {
            let mut decision = None;
            egui::Window::new("Очистить категорию")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .frame(
                    egui::Frame::new()
                        .fill(theme::SURFACE_SECONDARY)
                        .corner_radius(10)
                        .inner_margin(18.0),
                )
                .show(context, |ui| {
                    ui.set_width(400.0);
                    ui.label(
                        RichText::new(format!(
                            "Сбросить {count} элементов в «{}»?",
                            category.label()
                        ))
                        .font(theme::body_font(theme::type_scale::BODY)),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Действие можно отменить через уведомление.")
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        if widgets::button(
                            ui,
                            &mut self.motion,
                            Id::new("confirm_clear"),
                            None,
                            "Очистить категорию",
                            ButtonStyle::Primary,
                            true,
                            Vec2::new(170.0, 34.0),
                        )
                        .clicked()
                        {
                            decision = Some(true);
                        }
                        if widgets::button(
                            ui,
                            &mut self.motion,
                            Id::new("cancel_clear"),
                            None,
                            "Отмена",
                            ButtonStyle::Secondary,
                            true,
                            Vec2::new(100.0, 34.0),
                        )
                        .clicked()
                        {
                            decision = Some(false);
                        }
                    });
                });
            match decision {
                Some(true) => {
                    self.clear_confirmation = None;
                    self.apply_bulk(context, BulkAction::Clear);
                }
                Some(false) => self.clear_confirmation = None,
                None => {}
            }
        }
        if let Some(dialog) = self.dialog.clone() {
            let close = modal(
                context,
                &mut self.motion,
                Id::new("app_dialog"),
                &dialog.title,
                dialog.severity,
                |ui| {
                    ui.label(
                        RichText::new(dialog.text)
                            .font(theme::body_font(theme::type_scale::BODY))
                            .color(theme::TEXT_SECONDARY),
                    );
                },
            );
            if close {
                self.dialog = None;
            }
        }
        if let Some((path, report)) = self.export_report.clone() {
            let close = modal(
                context,
                &mut self.motion,
                Id::new("export_dialog"),
                "Скин скомпилирован",
                Severity::Success,
                |ui| {
                    ui.label(
                        RichText::new(path.display().to_string())
                            .font(theme::mono_font(theme::type_scale::MONO))
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.add_space(8.0);
                    ui.label(format!(
                        "Записано файлов: {} · невыбранных элементов: {}",
                        report.file_count, report.unselected_count
                    ));
                    if !report.warnings.is_empty() {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Замечания")
                                .color(theme::WARNING)
                                .font(theme::display_font(14.0)),
                        );
                        for warning in &report.warnings {
                            ui.label(format!("• {warning}"));
                        }
                    }
                    if !report.skipped.is_empty() {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Пропущено")
                                .color(theme::WARNING)
                                .font(theme::display_font(14.0)),
                        );
                        for skipped in &report.skipped {
                            ui.label(format!("• {skipped}"));
                        }
                    }
                },
            );
            if close {
                self.export_report = None;
            }
        }
    }

    fn show_toasts(&mut self, context: &egui::Context) {
        let now = context.input(|input| input.time);
        self.toasts.retain(|toast| toast.expires > now);
        let toasts = self.toasts.clone();
        let mut close = None;
        let mut undo = None;
        for (index, toast) in toasts.iter().enumerate() {
            let enter = self.motion.progress(
                context,
                Id::new(("toast", toast.id)),
                0.180,
                Easing::EaseOutCubic,
            );
            let remaining = toast.expires - now;
            let exit = (remaining / 0.12).clamp(0.0, 1.0) as f32;
            let opacity = enter * exit;
            let size = Vec2::new(348.0, if toast.undo.is_some() { 92.0 } else { 66.0 });
            let position = context.screen_rect().right_bottom()
                - Vec2::new(
                    size.x + 18.0,
                    theme::size::FOOTER + 18.0 + (toasts.len() - index) as f32 * 74.0,
                )
                + Vec2::new((1.0 - enter) * 16.0, 0.0);
            egui::Area::new(Id::new(("toast_area", toast.id)))
                .order(egui::Order::Foreground)
                .fixed_pos(position)
                .show(context, |ui| {
                    ui.set_opacity(opacity);
                    egui::Frame::new()
                        .fill(theme::SURFACE_RAISED)
                        .stroke(Stroke::new(1.0_f32, theme::DIVIDER_STRONG))
                        .corner_radius(8)
                        .inner_margin(11.0)
                        .show(ui, |ui| {
                            ui.set_min_size(size - Vec2::new(22.0, 22.0));
                            ui.horizontal(|ui| {
                                icons::draw(
                                    ui.painter(),
                                    toast.severity.icon(),
                                    egui::Rect::from_center_size(
                                        ui.cursor().min + Vec2::new(9.0, 16.0),
                                        Vec2::splat(19.0),
                                    ),
                                    toast.severity.colour(),
                                );
                                ui.add_space(26.0);
                                ui.vertical(|ui| {
                                    ui.set_width(246.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&toast.title)
                                                .font(theme::display_font(13.0)),
                                        )
                                        .truncate(),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&toast.detail)
                                                .font(theme::body_font(10.5))
                                                .color(theme::TEXT_SECONDARY),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(&toast.detail);
                                    if toast.undo.is_some()
                                        && widgets::button(
                                            ui,
                                            &mut self.motion,
                                            Id::new(("undo_toast", toast.id)),
                                            Some(Icon::Undo),
                                            "Отменить",
                                            ButtonStyle::Ghost,
                                            true,
                                            Vec2::new(98.0, 24.0),
                                        )
                                        .clicked()
                                    {
                                        undo = Some(toast.id);
                                    }
                                });
                                ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                                    if widgets::button(
                                        ui,
                                        &mut self.motion,
                                        Id::new(("close_toast", toast.id)),
                                        Some(Icon::Close),
                                        "",
                                        ButtonStyle::Ghost,
                                        true,
                                        Vec2::new(24.0, 24.0),
                                    )
                                    .clicked()
                                    {
                                        close = Some(toast.id);
                                    }
                                });
                            });
                        });
                });
            if enter >= 1.0 && remaining.is_finite() {
                context.request_repaint_after(std::time::Duration::from_secs_f64(
                    (remaining - 0.12).max(0.05),
                ));
            }
        }
        if let Some(id) = close {
            self.toasts.retain(|toast| toast.id != id);
        }
        if let Some(id) = undo {
            self.undo_toast(context, id);
        }
    }

    fn undo_toast(&mut self, context: &egui::Context, id: u64) {
        let entry = self
            .toasts
            .iter()
            .find(|toast| toast.id == id)
            .and_then(|toast| toast.undo.clone());
        let Some(entry) = entry else {
            return;
        };
        self.undo_history(context, entry);
        self.toasts.retain(|toast| toast.id != id);
        self.status = "Действие отменено.".into();
        context.request_repaint();
    }
}

impl eframe::App for SkinBuilderApp {
    fn update(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(debug_assertions)]
        {
            let mut capture = self.capture.take();
            if let Some(capture) = capture.as_mut() {
                capture.update(self, context);
            }
            self.capture = capture;
        }
        self.receive_messages(context);
        self.apply_intro_workspace_transform(context);
        self.ui_scale.sync(context);
        self.handle_shortcuts(context);
        self.top_panel(context);
        self.bottom_panel(context);
        self.categories_panel(context);
        self.central_panel(context);
        self.right_panel(context);
        self.settings_drawer(context);
        self.replay_library_dialog(context);
        self.show_dialogs(context);
        self.show_toasts(context);
        let mut intro_finished = false;
        if let Some(intro) = self.intro.as_mut() {
            let output = intro.show(context, self.init_ready, self.init_error.as_deref());
            intro_finished = output.finished;
        }
        if intro_finished {
            // Состояние анимации заставки удаляется после завершения.
            self.intro = None;
        }
        self.apply_intro_workspace_transform(context);
        if self.intro.is_none() {
            if let Some(error) = self.init_error.clone() {
                // Ошибка инициализации не скрывается заставкой: после неё
                // показывается обычный экран ошибки с кнопкой «Повторить».
                let mut retry = false;
                super::intro::init_error_screen(context, &error, &mut retry);
                if retry {
                    self.spawn_initialization();
                }
            }
        }
        if self.audio.is_active() {
            context.request_repaint_after(std::time::Duration::from_millis(100));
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

fn choose_background_path() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Фон предпросмотра")
        .add_filter("Изображения", &["png", "jpg", "jpeg"])
        .pick_file()
}

fn selected_file_name(
    source: Option<&osu_skin_builder::core::model::ImportedSkin>,
    element: &KnownElement,
) -> String {
    if element.asset_kind == AssetKind::Ini {
        return "skin.ini".into();
    }
    let Some(source) = source else {
        return element.file_pattern.to_owned();
    };
    if matches!(element.kind, registry::ElementKind::Single) {
        registry::resolve(source, element)
            .files
            .first()
            .map(|file| file.file_name.clone())
            .unwrap_or_else(|| element.file_pattern.to_owned())
    } else {
        element.file_pattern.to_owned()
    }
}

fn element_state(
    selected: Option<&SourceOption>,
    sources: &[SourceOption],
    element: &KnownElement,
) -> String {
    if let Some(info) = selected {
        if !info.available {
            return "Элемент отсутствует в источнике".into();
        }
        if element.asset_kind == AssetKind::Ini {
            return match element.kind {
                registry::ElementKind::IniGeneral => "Общие настройки и остальные секции".into(),
                registry::ElementKind::IniColours => "Combo1…N из секции [Colours]".into(),
                registry::ElementKind::IniHitCircle => "HitCirclePrefix и HitCircleOverlap".into(),
                _ => "Настройки skin.ini".into(),
            };
        }
        if !info.complete {
            return format!("Неполный набор · {} файлов", info.file_count);
        }
        let mut details = vec![format!("{} файлов", info.file_count)];
        if info.has_hd {
            details.push("@2x".into());
        }
        if element.kind == registry::ElementKind::Animated {
            details.push(format!("{} кадров", info.frame_count));
        }
        return details.join(" · ");
    }
    let available = sources.iter().filter(|source| source.available).count();
    if available == 0 {
        "Отсутствует во всех источниках".into()
    } else {
        format!("Не выбрано · доступно в {available} скинах")
    }
}

fn modal(
    context: &egui::Context,
    motion: &mut Motion,
    id: Id,
    title: &str,
    severity: Severity,
    content: impl FnOnce(&mut egui::Ui),
) -> bool {
    let enter = motion.progress(
        context,
        Id::new((id, "enter")),
        timing::PANEL,
        Easing::EaseOutCubic,
    );
    let screen = context.screen_rect();
    egui::Area::new(Id::new((id, "backdrop")))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(context, |ui| {
            let response = ui.allocate_rect(screen, Sense::click());
            ui.painter().rect_filled(
                response.rect,
                0.0,
                Color32::from_black_alpha((150.0 * enter) as u8),
            );
        });
    let size = Vec2::new(
        (screen.width() - 48.0).min(540.0),
        (screen.height() - 72.0).min(390.0),
    ) * (0.97 + enter * 0.03);
    let rect = egui::Rect::from_center_size(screen.center(), size);
    let mut close = false;
    egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .show(context, |ui| {
            ui.set_opacity(enter);
            egui::Frame::new()
                .fill(theme::SURFACE_SECONDARY)
                .stroke(Stroke::new(1.0_f32, theme::DIVIDER_STRONG))
                .corner_radius(10)
                .inner_margin(18.0)
                .show(ui, |ui| {
                    ui.set_min_size(size - Vec2::new(36.0, 36.0));
                    ui.set_max_size(size - Vec2::new(36.0, 36.0));
                    ui.horizontal(|ui| {
                        icons::draw(
                            ui.painter(),
                            severity.icon(),
                            egui::Rect::from_center_size(
                                ui.cursor().min + Vec2::new(9.0, 11.0),
                                Vec2::splat(20.0),
                            ),
                            severity.colour(),
                        );
                        ui.add_space(26.0);
                        ui.label(RichText::new(title).font(theme::display_font(18.0)));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::button(
                                ui,
                                motion,
                                Id::new((id, "close_icon")),
                                Some(Icon::Close),
                                "",
                                ButtonStyle::Ghost,
                                true,
                                Vec2::new(28.0, 28.0),
                            )
                            .on_hover_text("Закрыть")
                            .clicked()
                            {
                                close = true;
                            }
                        });
                    });
                    ui.add_space(12.0);
                    egui::ScrollArea::vertical()
                        .max_height(size.y - 126.0)
                        .show(ui, content);
                    ui.add_space(12.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::button(
                            ui,
                            motion,
                            Id::new((id, "close")),
                            None,
                            "Закрыть",
                            ButtonStyle::Secondary,
                            true,
                            Vec2::new(96.0, 32.0),
                        )
                        .clicked()
                        {
                            close = true;
                        }
                    });
                });
        });
    close
}

fn safe_file_name(name: &str) -> String {
    let sanitized: String = name
        .trim()
        .chars()
        .map(|character| match character {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            character => character,
        })
        .collect();
    if sanitized.is_empty() {
        "mixed-skin".into()
    } else {
        sanitized
    }
}

#[cfg(test)]
mod tests {
    use osu_skin_builder::core::{
        importer::import_path,
        preview_engine::{
            BeatmapDocument, BeatmapSetDocument, PreviewMode, ReplayFrame, ReplayMetadata,
            ReplayTrack,
        },
    };

    use super::*;

    const MAP: &str = "osu file format v14\n[General]\nAudioFilename: song.mp3\n[Difficulty]\nApproachRate:5\n[HitObjects]\n256,192,1000,1,0\n";

    fn app_with_fixtures() -> SkinBuilderApp {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let mut app = SkinBuilderApp::new();
        app.disable_intro();
        app.project.sources = vec![
            import_path(&root.join("skin_a"), 1).expect("skin_a"),
            import_path(&root.join("skin_b"), 2).expect("skin_b"),
        ];
        app
    }

    /// Привязывает карту и подходящий ей реплей: история не должна их трогать.
    fn attach_real_preview(app: &mut SkinBuilderApp) {
        let map =
            BeatmapDocument::parse(MAP.as_bytes(), PathBuf::from("album").join("fixture.osu"))
                .expect("fixture map");
        let md5 = map.md5.clone();
        app.preview_session.set_map_set(BeatmapSetDocument {
            root: PathBuf::from("album"),
            maps: vec![map],
        });
        app.preview_session.set_mode(PreviewMode::Replay);
        app.preview_session
            .set_replay(ReplayTrack {
                metadata: ReplayMetadata {
                    game_mode: 0,
                    beatmap_md5: md5,
                    player_name: "Fixture".into(),
                    ..Default::default()
                },
                frames: vec![
                    ReplayFrame {
                        time: 0.0,
                        position: [0.0, 0.0],
                        keys: 0,
                    },
                    ReplayFrame {
                        time: 5000.0,
                        position: [320.0, 240.0],
                        keys: 0,
                    },
                ],
                rng_seed: None,
            })
            .expect("совместимый реплей");
        app.preview_session.seek(750.0);
        app.preview_session.state.playing = true;
        app.settings.interface_scale = 1.25;
        app.settings.preview.circle_size = 5.5;
        app.settings.reduced_motion = true;
    }

    /// Всё, что не является выбором/источниками и не должно меняться от undo/redo.
    fn preserved_state(
        app: &SkinBuilderApp,
    ) -> (String, String, PreviewMode, f64, bool, f64, f32, f32, bool) {
        let map = app
            .preview_session
            .current_map()
            .expect("карта")
            .md5
            .clone();
        let replay = app
            .preview_session
            .replay
            .as_ref()
            .map(|replay| replay.metadata.beatmap_md5.clone())
            .expect("реплей");
        (
            map,
            replay,
            app.preview_session.state.mode,
            app.preview_session.state.time,
            app.preview_session.state.playing,
            app.preview_session.state.speed,
            app.settings.interface_scale,
            app.settings.preview.circle_size,
            app.settings.reduced_motion,
        )
    }

    #[test]
    fn undo_redo_selection_and_bulk_keep_map_replay_and_settings() {
        let context = egui::Context::default();
        let mut app = app_with_fixtures();
        attach_real_preview(&mut app);
        let preserved = preserved_state(&app);

        // Выбор источника записывает историю; повтор того же выбора — нет.
        app.select_source(&context, "hitcircle", Some(1));
        app.select_source(&context, "hitcircle", Some(1));
        assert_eq!(app.project.selections.get("hitcircle"), Some(&1));
        assert_eq!(
            app.history_undo.len(),
            1,
            "повторный выбор не создаёт запись"
        );
        assert!(app.history_redo.is_empty());

        app.undo_last(&context);
        assert_eq!(app.project.selections.get("hitcircle"), None);
        assert_eq!(app.history_redo.len(), 1);
        assert_eq!(
            preserved_state(&app),
            preserved,
            "undo не меняет карту/реплей/настройки"
        );

        app.redo_history(&context);
        assert_eq!(app.project.selections.get("hitcircle"), Some(&1));
        assert_eq!(app.history_undo.len(), 1);
        assert_eq!(
            preserved_state(&app),
            preserved,
            "redo не меняет карту/реплей/настройки"
        );

        // Массовое действие и его отмена/повтор.
        app.category = Category::Gameplay;
        app.apply_bulk(&context, BulkAction::TakeAll(2));
        let after_bulk = app.project.selections.clone();
        assert_ne!(
            app.project.selections.get("hitcircle"),
            Some(&1),
            "TakeAll из второго скина должен перезаписать hitcircle"
        );
        assert_eq!(app.history_undo.len(), 2);

        app.undo_last(&context);
        assert_eq!(app.project.selections.get("hitcircle"), Some(&1));
        assert_eq!(preserved_state(&app), preserved);
        app.redo_history(&context);
        assert_eq!(app.project.selections, after_bulk);
        assert_eq!(preserved_state(&app), preserved);

        app.apply_bulk(&context, BulkAction::Clear);
        assert!(
            registry::elements_in(Category::Gameplay)
                .all(|element| !app.project.selections.contains_key(element.id))
        );
        app.undo_last(&context);
        assert_eq!(app.project.selections, after_bulk);
        assert_eq!(preserved_state(&app), preserved);
        app.redo_history(&context);
        assert!(
            registry::elements_in(Category::Gameplay)
                .all(|element| !app.project.selections.contains_key(element.id))
        );
        assert_eq!(preserved_state(&app), preserved);
    }

    #[test]
    fn undo_source_removal_restores_sources_and_keeps_preview() {
        let context = egui::Context::default();
        let mut app = app_with_fixtures();
        attach_real_preview(&mut app);
        app.select_source(&context, "hitcircle", Some(2));
        let preserved = preserved_state(&app);
        let selections = app.project.selections.clone();

        app.remove_source_now(&context, 2);
        assert_eq!(app.project.sources.len(), 1);
        assert!(!app.project.selections.contains_key("hitcircle"));
        assert_eq!(
            preserved_state(&app),
            preserved,
            "удаление источника не трогает карту/реплей"
        );

        app.undo_last(&context);
        assert_eq!(app.project.sources.len(), 2);
        assert_eq!(app.project.selections, selections);
        assert_eq!(
            preserved_state(&app),
            preserved,
            "undo удаления не трогает карту/реплей"
        );

        app.redo_history(&context);
        assert_eq!(app.project.sources.len(), 1);
        assert!(!app.project.selections.contains_key("hitcircle"));
        assert_eq!(
            preserved_state(&app),
            preserved,
            "redo удаления не трогает карту/реплей"
        );

        app.undo_last(&context);
        assert_eq!(app.project.sources.len(), 2);
        assert_eq!(app.project.selections, selections);
    }
}
