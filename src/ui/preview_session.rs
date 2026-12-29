use std::path::{Path, PathBuf};

use eframe::egui;
use osu_skin_builder::core::preview_engine::{
    BeatmapDocument, BeatmapSetDocument, PlaybackState, PreviewMode, ReplayLibrary, ReplayTrack,
};

pub struct PreviewSession {
    pub state: PlaybackState,
    pub map_set: Option<BeatmapSetDocument>,
    pub map_index: usize,
    pub replay: Option<ReplayTrack>,
    /// Исходный путь к активному файлу `.osr` (библиотека реплеев и повторная синхронизация).
    pub replay_path: Option<PathBuf>,
    /// Реплей выбран вручную из библиотеки: MD5 мог не совпасть,
    /// поэтому в интерфейсе показывается предупреждение.
    pub replay_manual: bool,
    pub replay_library: ReplayLibrary,
    pub cache_root: PathBuf,
    pub map_generation: u64,
    pub replay_generation: u64,
    pub map_request: u64,
    pub replay_request: u64,
    last_frame: Option<f64>,
    last_audio_pos_ms: Option<f64>,
}

impl PreviewSession {
    pub fn new(cache_root: PathBuf) -> Self {
        Self {
            state: PlaybackState::default(),
            map_set: None,
            map_index: 0,
            replay: None,
            replay_path: None,
            replay_manual: false,
            replay_library: ReplayLibrary::default(),
            cache_root,
            map_generation: 0,
            replay_generation: 0,
            map_request: 0,
            replay_request: 0,
            last_frame: None,
            last_audio_pos_ms: None,
        }
    }

    pub fn current_map(&self) -> Option<&BeatmapDocument> {
        self.map_set.as_ref()?.maps.get(self.map_index)
    }

    pub fn set_map_set(&mut self, set: BeatmapSetDocument) {
        self.map_generation = self.map_generation.wrapping_add(1);
        self.map_set = Some(set);
        self.map_index = 0;
        self.replay = None;
        self.replay_path = None;
        self.replay_manual = false;
        self.replay_generation = self.replay_generation.wrapping_add(1);
        self.state.mode = PreviewMode::Map;
        self.state.time = 0.0;
        self.state.playing = false;
        self.last_frame = None;
        self.last_audio_pos_ms = None;
    }

    pub fn select_map(&mut self, index: usize) {
        if self.map_index == index
            || self
                .map_set
                .as_ref()
                .is_none_or(|set| index >= set.maps.len())
        {
            return;
        }
        self.map_generation = self.map_generation.wrapping_add(1);
        self.map_index = index;
        self.replay = None;
        self.replay_path = None;
        self.replay_manual = false;
        self.replay_generation = self.replay_generation.wrapping_add(1);
        self.state.time = 0.0;
        self.state.playing = false;
        self.last_frame = None;
        self.last_audio_pos_ms = None;
    }

    pub fn set_replay(&mut self, replay: ReplayTrack) -> Result<(), String> {
        self.bind_replay(replay, None, false)
    }

    pub fn set_replay_with_path(
        &mut self,
        replay: ReplayTrack,
        path: PathBuf,
    ) -> Result<(), String> {
        self.bind_replay(replay, Some(path), false)
    }

    /// Ручная привязка из библиотеки: MD5 не проверяется, но режим реплея
    /// по-прежнему должен быть osu!standard. Время и воспроизведение сохраняются.
    #[cfg(test)]
    pub fn set_replay_manual(&mut self, replay: ReplayTrack) -> Result<(), String> {
        self.bind_replay(replay, None, true)
    }

    pub fn set_replay_manual_with_path(
        &mut self,
        replay: ReplayTrack,
        path: PathBuf,
    ) -> Result<(), String> {
        self.bind_replay(replay, Some(path), true)
    }

    fn bind_replay(
        &mut self,
        replay: ReplayTrack,
        path: Option<PathBuf>,
        manual: bool,
    ) -> Result<(), String> {
        let Some(map) = self.current_map() else {
            return Err("Карта не выбрана: сначала откройте .osu или .osz, затем реплей.".into());
        };
        use osu_skin_builder::core::preview_engine::{ReplayCompatibility, replay_compatibility};
        let compatibility = replay_compatibility(map, &replay);
        if let ReplayCompatibility::UnsupportedMode(_) = compatibility {
            let reason = compatibility.reason().unwrap_or_default();
            return Err(format!(
                "{reason}\n\nРеплей не привязан. Можно продолжить просмотр карты без реплея — \
                 выберите режим «Карта»."
            ));
        }
        if !manual && !compatibility.is_compatible() {
            let reason = compatibility.reason().unwrap_or_default();
            return Err(format!(
                "Реплей не подходит к карте: {reason}\n\nРеплей не привязан. \
                 Можно продолжить просмотр карты без реплея — выберите режим «Карта»."
            ));
        }
        // Смена реплея не перезапускает карту: время сохраняется и только
        // ограничивается длительностью выбранного реплея. Воспроизведение не сбрасывается.
        self.replay_generation = self.replay_generation.wrapping_add(1);
        self.replay = Some(replay);
        self.replay_path = path;
        self.replay_manual = manual;
        self.state.mode = PreviewMode::Replay;
        let duration = self.duration();
        self.state.seek(self.state.time, duration);
        if self.state.playing && self.state.time >= duration {
            self.state.playing = false;
        }
        self.last_frame = None;
        self.last_audio_pos_ms = None;
        Ok(())
    }

    pub fn set_mode(&mut self, mode: PreviewMode) {
        if mode == PreviewMode::Map && self.current_map().is_none()
            || mode == PreviewMode::Replay && self.replay.is_none()
        {
            return;
        }
        if self.state.mode == mode {
            return;
        }
        self.state.mode = mode;
        let duration = self.duration();
        self.state.seek(self.state.time, duration);
        self.last_frame = None;
    }

    fn map_end_ms(&self) -> f64 {
        self.current_map()
            .and_then(|map| map.hit_objects.last())
            .map_or(0.0, |object| object.end_time + 1000.0)
    }

    /// Скорость карты от модов привязанного реплея (1.0 без реплея).
    pub fn replay_rate(&self) -> f64 {
        if self.state.mode != PreviewMode::Replay {
            return 1.0;
        }
        self.replay.as_ref().map_or(1.0, |track| {
            osu_skin_builder::core::preview_engine::replay_rate(track.metadata.mods)
        })
    }

    pub fn duration(&self) -> f64 {
        let map_end = self.map_end_ms();
        match self.state.mode {
            PreviewMode::Layout => 6000.0,
            PreviewMode::Map => map_end,
            PreviewMode::Replay => {
                // В формате .osr метки кадров записаны в таймлайне карты,
                // поэтому обе длительности переводятся в реальное время делением на rate.
                let replay_end = self.replay.as_ref().map_or(0.0, ReplayTrack::duration);
                map_end.max(replay_end) / self.replay_rate()
            }
        }
    }

    pub fn toggle_playing(&mut self) {
        if self.duration() > 0.0 && self.state.time >= self.duration() {
            self.state.time = 0.0;
        }
        self.state.playing = !self.state.playing;
        self.last_frame = None;
        self.last_audio_pos_ms = None;
    }

    pub fn replay_from_start(&mut self) {
        self.state.time = 0.0;
        self.state.playing = true;
        self.last_frame = None;
        self.last_audio_pos_ms = None;
    }

    pub fn seek(&mut self, time: f64) {
        self.state.seek(time, self.duration());
        self.last_frame = None;
        self.last_audio_pos_ms = None;
    }

    pub fn advance(&mut self, context: &egui::Context) {
        if self.state.mode == PreviewMode::Layout {
            self.last_frame = None;
            return;
        }
        let now = context.input(|input| input.time);
        let elapsed = self
            .last_frame
            .map_or(0.0, |last| (now - last).clamp(0.0, 2.0));
        self.last_frame = Some(now);
        let duration = self.duration();
        self.state.advance(elapsed * 1000.0, duration);
        if self.state.playing {
            context.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }

    /// Подтягивает часы сцены к фактической позиции воспроизводимого аудио
    /// (audio master clock), чтобы при просадках FPS не возникал рассинхрон.
    pub fn sync_from_audio(&mut self, audio_position_ms: f64) {
        if !self.state.playing || !audio_position_ms.is_finite() {
            return;
        }
        if self
            .last_audio_pos_ms
            .is_some_and(|prev| (prev - audio_position_ms).abs() < 1.0)
        {
            return;
        }
        self.last_audio_pos_ms = Some(audio_position_ms);
        let target = audio_position_ms / self.replay_rate();
        let duration = self.duration();
        if duration > 0.0 && target >= duration {
            self.state.time = duration;
            self.state.playing = false;
        } else {
            self.state.seek(target, duration);
        }
    }

    pub fn evaluated_scene(
        &self,
    ) -> Option<osu_skin_builder::core::preview_engine::EvaluatedScene<'_>> {
        let map = self.current_map()?;
        (self.state.mode != PreviewMode::Layout).then(|| {
            osu_skin_builder::core::preview_engine::evaluate_scene_with_manual(
                map,
                self.replay.as_ref(),
                &self.state,
                self.replay_manual,
            )
        })
    }

    pub fn background_path(&self) -> Option<PathBuf> {
        let map = self.current_map()?;
        let relative = map.background_file.as_ref()?;
        Some(map.directory().unwrap_or(Path::new("")).join(relative))
    }

    /// Абсолютный путь к аудиофайлу карты (AudioFilename относительно папки набора).
    pub fn audio_path(&self) -> Option<PathBuf> {
        let map = self.current_map()?;
        let relative = map.audio_file.as_ref()?;
        Some(map.directory().unwrap_or(Path::new("")).join(relative))
    }

    /// Позиция на таймлайне карты для синхронизации аудио: `t * rate`.
    /// Скорость модов (DT/NC/HT) учитывается ровно один раз, как и в сцене.
    pub fn audio_position_ms(&self) -> f64 {
        self.state.time * self.replay_rate()
    }

    /// Скорость воспроизведения аудио с учётом демо-скорости и модов.
    pub fn audio_speed(&self) -> f32 {
        (self.state.speed.clamp(0.1, 4.0) * self.replay_rate()) as f32
    }
}

#[cfg(test)]
mod tests {
    use osu_skin_builder::core::preview_engine::{ReplayFrame, ReplayMetadata};

    use super::*;

    const MAP: &str = "osu file format v14\n[General]\nAudioFilename: song.mp3\n[Difficulty]\nApproachRate:5\n[HitObjects]\n256,192,1000,1,0\n";

    fn session() -> PreviewSession {
        let map =
            BeatmapDocument::parse(MAP.as_bytes(), PathBuf::from("album").join("fixture.osu"))
                .unwrap();
        let mut session = PreviewSession::new(PathBuf::from("cache"));
        session.set_map_set(BeatmapSetDocument {
            root: PathBuf::from("album"),
            maps: vec![map],
        });
        session
    }

    fn replay(md5: &str, mode: u8, mods: u32, last_frame: f64) -> ReplayTrack {
        ReplayTrack {
            metadata: ReplayMetadata {
                game_mode: mode,
                beatmap_md5: md5.into(),
                mods,
                ..Default::default()
            },
            frames: vec![
                ReplayFrame {
                    time: 0.0,
                    position: [0.0, 0.0],
                    keys: 1,
                },
                ReplayFrame {
                    time: last_frame,
                    position: [100.0, 100.0],
                    keys: 0,
                },
            ],
            rng_seed: None,
        }
    }

    #[test]
    fn changing_replay_or_mode_keeps_time_and_playback() {
        let mut session = session();
        session.set_mode(PreviewMode::Map);
        session.state.playing = true;
        session.seek(800.0);
        let md5 = session.current_map().unwrap().md5.clone();
        assert!(session.set_replay(replay(&md5, 0, 0, 5000.0)).is_ok());
        assert_eq!(session.state.mode, PreviewMode::Replay);
        assert_eq!(session.state.time, 800.0);
        assert!(session.state.playing, "смена реплея не ставит на паузу");

        // Переключение режима не сбрасывает время и не останавливает карту.
        session.set_mode(PreviewMode::Map);
        assert_eq!(session.state.time, 800.0);
        session.set_mode(PreviewMode::Replay);
        assert_eq!(session.state.time, 800.0);

        // Время предыдущего реплея (1700) сохраняется, если новый реплей это позволяет.
        session.seek(1700.0);
        session.set_replay(replay(&md5, 0, 0, 5000.0)).unwrap();
        assert_eq!(session.state.time, 1700.0);
    }

    #[test]
    fn new_replay_clamps_time_to_its_duration_and_mods_rate() {
        let mut session = session();
        let md5 = session.current_map().unwrap().md5.clone();
        session.set_mode(PreviewMode::Map);
        session.seek(1800.0);
        // Карта заканчивается на 2000 мс, кадры реплея в таймлайне карты до 2250 мс;
        // при DT (1.5x) это 2250 / 1.5 = 1500 мс реального времени.
        session.set_replay(replay(&md5, 0, 64, 2250.0)).unwrap();
        assert!((session.duration() - 1500.0).abs() < 1e-6);
        assert!((session.state.time - 1500.0).abs() < 1e-6);
        assert_eq!(session.replay_rate(), 1.5);

        session.seek(1400.0);
        session.set_replay(replay(&md5, 0, 0, 5000.0)).unwrap();
        assert_eq!(session.state.time, 1400.0);
        assert_eq!(session.replay_rate(), 1.0);

        // HT растягивает карту: 2000 / 0.75 = 2666.7 мс.
        session.set_replay(replay(&md5, 0, 256, 1000.0)).unwrap();
        assert!((session.duration() - 2000.0 / 0.75).abs() < 1e-6);
        assert_eq!(session.state.time, 1400.0);
    }

    #[test]
    fn incompatible_replay_is_rejected_without_changing_state() {
        let mut session = session();
        session.set_mode(PreviewMode::Map);
        session.seek(700.0);
        let md5 = session.current_map().unwrap().md5.clone();
        let error = session
            .set_replay(replay("ffffffffffffffffffffffffffffffff", 0, 0, 5000.0))
            .unwrap_err();
        assert!(error.contains("MD5"), "{error}");
        assert!(session.replay.is_none());
        assert_eq!(session.state.mode, PreviewMode::Map);
        assert_eq!(session.state.time, 700.0);

        let error = session.set_replay(replay(&md5, 2, 0, 5000.0)).unwrap_err();
        assert!(error.contains("osu!catch"), "{error}");
        assert!(error.contains("без реплея"), "{error}");
        assert!(session.replay.is_none());
        assert!(!session.replay_manual);
        assert_eq!(session.state.mode, PreviewMode::Map);
        assert_eq!(session.state.time, 700.0);
    }

    #[test]
    fn manual_binding_accepts_other_md5_with_warning_flag_and_keeps_time() {
        let mut session = session();
        session.set_mode(PreviewMode::Map);
        session.seek(600.0);
        let md5 = session.current_map().unwrap().md5.clone();
        assert!(!session.replay_manual);
        session
            .set_replay_manual(replay("ffffffffffffffffffffffffffffffff", 0, 64, 5000.0))
            .unwrap();
        assert!(session.replay_manual);
        assert_eq!(session.state.mode, PreviewMode::Replay);
        assert_eq!(session.state.time, 600.0);
        let scene = session.evaluated_scene().unwrap();
        assert_eq!(scene.map_time, 900.0);
        assert!(
            scene.cursor.is_some(),
            "ручная привязка всё равно даёт курсор"
        );

        // Автоматическая привязка снова снимает пометку «вручную».
        session.set_replay(replay(&md5, 0, 0, 5000.0)).unwrap();
        assert!(!session.replay_manual);

        // Неподдерживаемый режим нельзя привязать даже вручную.
        let error = session
            .set_replay_manual(replay(&md5, 3, 0, 5000.0))
            .unwrap_err();
        assert!(error.contains("osu!mania"), "{error}");
        assert!(!session.replay_manual);
    }

    #[test]
    fn audio_position_and_speed_follow_map_timeline_once() {
        let mut session = session();
        session.set_mode(PreviewMode::Map);
        session.seek(1000.0);
        session.state.speed = 0.5;
        assert_eq!(session.audio_position_ms(), 1000.0);
        assert_eq!(session.audio_speed(), 0.5);
        let expected_audio = session
            .map_set
            .as_ref()
            .expect("набор карт")
            .root
            .join("song.mp3");
        assert_eq!(session.audio_path(), Some(expected_audio));

        // DT: позиция на таймлайне карты в 1.5 раза дальше, аудио играет в 1.5×
        // быстрее демо-скорости, но скорость не удваивается.
        let md5 = session.current_map().unwrap().md5.clone();
        session.set_replay(replay(&md5, 0, 64, 5000.0)).unwrap();
        assert_eq!(session.audio_position_ms(), 1500.0);
        assert_eq!(session.audio_speed(), 0.75);

        // HT: 0.75×, с демо-скоростью 0.5 → 0.375×.
        session.set_replay(replay(&md5, 0, 256, 5000.0)).unwrap();
        assert_eq!(session.audio_position_ms(), 750.0);
        assert_eq!(session.audio_speed(), 0.375);

        // В макете аудио карты не должно играть: позиция не масштабируется модами.
        session.state.speed = 1.0;
        session.set_mode(PreviewMode::Layout);
        assert_eq!(session.replay_rate(), 1.0);
        assert_eq!(session.audio_position_ms(), 1000.0);
        assert_eq!(session.audio_speed(), 1.0);
    }
}
