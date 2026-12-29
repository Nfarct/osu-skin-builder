mod beatmap;
mod curve;
mod library;
mod replay;
mod songs_index;

pub use beatmap::{
    BeatmapDifficulty, BeatmapDocument, BeatmapError, BeatmapMetadata, HitObject, HitObjectKind,
    SliderData, TimingPoint,
};
pub use curve::{CurveKind, SliderPath};
pub use library::{
    BeatmapSetDocument, LibraryError, ReplayGroups, ReplayLibrary, ReplayLibraryEntry,
    ReplayLibraryPrefs, import_beatmap_source, load_replay_prefs, matching_replays,
    replay_entry_id, save_replay_prefs, scan_replay_library,
};
pub use replay::{CursorSample, ReplayError, ReplayFrame, ReplayMetadata, ReplayTrack};
pub use songs_index::{SongsIndex, build_songs_index, load_songs_index, save_songs_index};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewMode {
    Layout,
    Map,
    Replay,
}

#[derive(Debug, Clone)]
pub struct PlaybackState {
    pub mode: PreviewMode,
    pub time: f64,
    pub playing: bool,
    pub speed: f64,
}

impl Default for PlaybackState {
    fn default() -> Self {
        Self {
            mode: PreviewMode::Layout,
            time: 0.0,
            playing: false,
            speed: 1.0,
        }
    }
}

impl PlaybackState {
    pub fn seek(&mut self, time: f64, duration: f64) {
        self.time = if time.is_finite() {
            time.clamp(0.0, duration.max(0.0))
        } else {
            0.0
        };
    }

    pub fn advance(&mut self, elapsed_ms: f64, duration: f64) {
        if !self.playing || !elapsed_ms.is_finite() {
            return;
        }
        let next = self.time + elapsed_ms.max(0.0) * self.speed.clamp(0.1, 4.0);
        if duration > 0.0 && next >= duration {
            self.time = duration;
            self.playing = false;
        } else {
            self.seek(next, duration);
        }
    }
}

#[derive(Debug)]
pub struct EvaluatedObject<'a> {
    pub object: &'a HitObject,
    pub position: [f32; 2],
    pub stack_offset: [f32; 2],
    pub alpha: f32,
    pub hit_scale: f32,
    pub approach_scale: Option<f32>,
    pub approach_alpha: f32,
    pub slider_progress: Option<f64>,
    pub slider_angle: Option<f32>,
}

#[derive(Debug)]
pub struct EvaluatedScene<'a> {
    /// Время воспроизведения (реальные миллисекунды от начала реплея/карты).
    pub time: f64,
    /// Время на таймлайне карты: к `time` один раз применена скорость модов (DT/HT/NC).
    pub map_time: f64,
    /// Множитель скорости от модов: 1.5 для DT/NC, 0.75 для HT, иначе 1.0.
    pub rate: f64,
    /// Эффективный CS с учётом HR/EZ.
    pub circle_size: f32,
    /// Включён ли HardRock (инверсия Y объектов и слайдеров).
    pub hard_rock: bool,
    pub objects: Vec<EvaluatedObject<'a>>,
    pub cursor: Option<CursorSample>,
    pub cursor_trail: Vec<CursorSample>,
}

pub const MOD_EASY: u32 = 2;
pub const MOD_HARD_ROCK: u32 = 16;
pub const MOD_DOUBLE_TIME: u32 = 64;
pub const MOD_HALF_TIME: u32 = 256;
pub const MOD_NIGHT_CORE: u32 = 512;

/// Скорость карты от модов. DT и NC (который включает DT) дают 1.5, HT — 0.75.
/// Биты DT и NC вместе не перемножаются: скорость учитывается ровно один раз.
pub fn replay_rate(mods: u32) -> f64 {
    if mods & (MOD_DOUBLE_TIME | MOD_NIGHT_CORE) != 0 {
        1.5
    } else if mods & MOD_HALF_TIME != 0 {
        0.75
    } else {
        1.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayCompatibility {
    Compatible,
    NoMap,
    BeatmapMismatch { expected: String, actual: String },
    UnsupportedMode(u8),
}

impl ReplayCompatibility {
    pub fn is_compatible(&self) -> bool {
        matches!(self, Self::Compatible)
    }

    pub fn reason(&self) -> Option<String> {
        match self {
            Self::Compatible => None,
            Self::NoMap => Some("Карта не выбрана: сначала откройте .osu или .osz.".into()),
            Self::BeatmapMismatch { expected, actual } => Some(format!(
                "MD5 карты не совпадает с реплеем: у карты {expected}, в реплее {actual}."
            )),
            Self::UnsupportedMode(mode) => Some(format!(
                "Реплей записан в режиме {}, а поддерживается только osu!standard (mode 0).",
                mode_name(*mode)
            )),
        }
    }
}

fn mode_name(mode: u8) -> &'static str {
    match mode {
        1 => "osu!taiko",
        2 => "osu!catch",
        3 => "osu!mania",
        _ => "неизвестный режим",
    }
}

/// Проверяет, можно ли воспроизвести реплей на выбранной карте.
/// Автосопоставление идёт только по точному MD5 и только для режима osu!standard.
pub fn replay_compatibility(map: &BeatmapDocument, replay: &ReplayTrack) -> ReplayCompatibility {
    if replay.metadata.game_mode != 0 {
        return ReplayCompatibility::UnsupportedMode(replay.metadata.game_mode);
    }
    if !map.md5.eq_ignore_ascii_case(&replay.metadata.beatmap_md5) {
        return ReplayCompatibility::BeatmapMismatch {
            expected: map.md5.clone(),
            actual: replay.metadata.beatmap_md5.clone(),
        };
    }
    ReplayCompatibility::Compatible
}

pub fn evaluate_scene<'a>(
    map: &'a BeatmapDocument,
    replay: Option<&ReplayTrack>,
    state: &PlaybackState,
) -> EvaluatedScene<'a> {
    evaluate_scene_with_manual(map, replay, state, false)
}

/// Как [`evaluate_scene`], но при `manual = true` реплей принимается без проверки MD5:
/// так работает ручная привязка из библиотеки (с предупреждением в интерфейсе).
/// Неподдерживаемый режим (не osu!standard) отклоняется всегда.
pub fn evaluate_scene_with_manual<'a>(
    map: &'a BeatmapDocument,
    replay: Option<&ReplayTrack>,
    state: &PlaybackState,
    manual: bool,
) -> EvaluatedScene<'a> {
    if state.mode == PreviewMode::Layout {
        return EvaluatedScene {
            time: state.time,
            map_time: state.time,
            rate: 1.0,
            circle_size: map.difficulty.circle_size,
            hard_rock: false,
            objects: Vec::new(),
            cursor: None,
            cursor_trail: Vec::new(),
        };
    }
    let compatible_replay = (state.mode == PreviewMode::Replay)
        .then(|| {
            replay.filter(|track| {
                track.metadata.game_mode == 0
                    && (manual || map.md5.eq_ignore_ascii_case(&track.metadata.beatmap_md5))
            })
        })
        .flatten();
    let mods = compatible_replay.map_or(0, |track| track.metadata.mods);
    let rate = replay_rate(mods);
    let hard_rock = mods & MOD_HARD_ROCK != 0;
    let easy = mods & MOD_EASY != 0;
    let circle_size = if hard_rock {
        (map.difficulty.circle_size * 1.3).min(10.0)
    } else if easy {
        map.difficulty.circle_size * 0.5
    } else {
        map.difficulty.circle_size
    };
    let approach_rate = if hard_rock {
        (map.difficulty.approach_rate * 1.4).min(10.0)
    } else if easy {
        map.difficulty.approach_rate * 0.5
    } else {
        map.difficulty.approach_rate
    };
    let map_time = state.time * rate;
    let preempt = approach_preempt(approach_rate);
    // stable HitObjectManager.FadeIn = 400; at AR10 preempt is 450, so fade stays 400.
    let fade_in = 400.0_f64.min(preempt);
    let objects = map
        .hit_objects
        .iter()
        .filter(|object| {
            map_time >= object.start_time - preempt && map_time <= object.end_time + 180.0
        })
        .map(|object| {
            let age = map_time - object.start_time;
            let fade = ((age + preempt) / fade_in).clamp(0.0, 1.0) as f32;
            let after = ((map_time - object.end_time) / 220.0).clamp(0.0, 1.0) as f32;
            let alpha = fade * (1.0 - after);
            let hit_scale = if matches!(object.kind, HitObjectKind::Circle) && after > 0.0 {
                1.0 + 0.36 * after
            } else {
                1.0
            };
            let stack_offset = object.stack_offset(map.difficulty.circle_size);
            let (base_pos, slider_progress, slider_angle) = match &object.kind {
                HitObjectKind::Circle => (object.position, None, None),
                HitObjectKind::Slider(slider) => {
                    let pos = slider.position_at(object.start_time, map_time);
                    let ahead = slider.position_at(object.start_time, map_time + 8.0);
                    let behind = slider.position_at(object.start_time, map_time - 8.0);
                    let dx = ahead[0] - behind[0];
                    let dy = ahead[1] - behind[1];
                    let angle = (dx * dx + dy * dy > 1e-4).then(|| dy.atan2(dx));
                    (
                        pos,
                        Some(((map_time - object.start_time) / slider.duration).clamp(0.0, 1.0)),
                        angle,
                    )
                }
                HitObjectKind::Spinner => (object.position, None, None),
            };
            let position = [
                base_pos[0] + stack_offset[0],
                if hard_rock {
                    384.0 - (base_pos[1] + stack_offset[1])
                } else {
                    base_pos[1] + stack_offset[1]
                },
            ];
            let approach_scale =
                (age < 0.0).then(|| 1.0 + 3.0 * (-age / preempt).clamp(0.0, 1.0) as f32);
            // stable: FadeIn = 400, approach fades 0→0.9 over min(FadeIn * 2, preempt)
            let approach_fade = 800.0_f64.min(preempt);
            let approach_alpha = if age < 0.0 {
                ((age + preempt) / approach_fade).clamp(0.0, 1.0) as f32 * 0.9
            } else {
                0.0
            };
            EvaluatedObject {
                object,
                position,
                stack_offset,
                alpha,
                hit_scale,
                approach_scale,
                approach_alpha,
                slider_progress,
                slider_angle,
            }
        })
        .collect();
    // В формате .osr метки времени кадров записаны в таймлайне карты (beatmap/audio time),
    // поэтому при DT/NC/HT курсор ищется по map_time, синхронно с объектами и аудио.
    let cursor = compatible_replay.and_then(|track| track.cursor_at(map_time));
    let cursor_trail = compatible_replay
        .map(|track| track.cursor_trail_at(map_time, 30, 500.0))
        .unwrap_or_default();
    EvaluatedScene {
        time: state.time,
        map_time,
        rate,
        circle_size,
        hard_rock,
        objects,
        cursor,
        cursor_trail,
    }
}

pub fn approach_preempt(approach_rate: f32) -> f64 {
    let ar = approach_rate.clamp(0.0, 10.0);
    if ar < 5.0 {
        1200.0 + 120.0 * f64::from(5.0 - ar)
    } else {
        1200.0 - 150.0 * f64::from(ar - 5.0)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn map() -> BeatmapDocument {
        BeatmapDocument::parse(
            b"osu file format v14\n[Difficulty]\nApproachRate:5\n[HitObjects]\n256,192,1000,1,0\n",
            PathBuf::from("fixture.osu"),
        )
        .unwrap()
    }

    #[test]
    fn approach_windows_match_documented_boundaries() {
        assert_eq!(approach_preempt(0.0), 1800.0);
        assert_eq!(approach_preempt(5.0), 1200.0);
        assert_eq!(approach_preempt(10.0), 450.0);
    }

    #[test]
    fn approach_circle_fades_to_stable_opacity() {
        let map = map();
        let mut state = PlaybackState {
            mode: PreviewMode::Map,
            ..Default::default()
        };
        // AR5 preempt 1200, appear at -200. After 400 ms approach is halfway through 800 ms fade.
        state.seek(200.0, 2000.0);
        let scene = evaluate_scene(&map, None, &state);
        assert_eq!(scene.objects.len(), 1);
        assert!((scene.objects[0].approach_alpha - 0.45).abs() < 0.001);
        state.seek(700.0, 2000.0);
        let scene = evaluate_scene(&map, None, &state);
        assert!((scene.objects[0].approach_alpha - 0.9).abs() < 0.001);
    }

    #[test]
    fn hit_objects_fade_in_over_stable_400ms() {
        let map = map();
        let mut state = PlaybackState {
            mode: PreviewMode::Map,
            ..Default::default()
        };
        // AR5 preempt 1200, appear at -200. Playback starts at 0, 200 ms into the 400 ms fade.
        state.seek(0.0, 2000.0);
        let scene = evaluate_scene(&map, None, &state);
        assert_eq!(scene.objects.len(), 1);
        assert!((scene.objects[0].alpha - 0.5).abs() < 0.001);
        state.seek(200.0, 2000.0);
        let scene = evaluate_scene(&map, None, &state);
        assert!((scene.objects[0].alpha - 1.0).abs() < 0.001);
    }

    #[test]
    fn seek_is_repeatable_and_does_not_invent_score() {
        let map = map();
        let mut state = PlaybackState {
            mode: PreviewMode::Map,
            ..Default::default()
        };
        state.seek(800.0, 2000.0);
        let first = evaluate_scene(&map, None, &state);
        let second = evaluate_scene(&map, None, &state);
        assert_eq!(first.objects.len(), 1);
        assert_eq!(first.objects[0].alpha, second.objects[0].alpha);
        assert_eq!(first.objects[0].position, [256.0, 192.0]);
        assert!(first.cursor.is_none());
    }

    #[test]
    fn playback_clamps_seek_and_stops_at_duration() {
        let mut state = PlaybackState {
            mode: PreviewMode::Map,
            playing: true,
            ..Default::default()
        };
        state.seek(-50.0, 1000.0);
        assert_eq!(state.time, 0.0);
        state.advance(2000.0, 1000.0);
        assert_eq!(state.time, 1000.0);
        assert!(!state.playing);
    }

    fn replay(mods: u32, mode: u8, md5: &str) -> ReplayTrack {
        ReplayTrack {
            metadata: ReplayMetadata {
                game_mode: mode,
                beatmap_md5: md5.into(),
                mods,
                ..Default::default()
            },
            frames: vec![ReplayFrame {
                time: 0.0,
                position: [0.0, 0.0],
                keys: 1,
            }],
            rng_seed: None,
        }
    }

    #[test]
    fn mods_rate_is_applied_once_for_dt_nc_and_ht() {
        assert_eq!(replay_rate(0), 1.0);
        assert_eq!(replay_rate(MOD_DOUBLE_TIME), 1.5);
        assert_eq!(replay_rate(MOD_NIGHT_CORE), 1.5);
        assert_eq!(replay_rate(MOD_DOUBLE_TIME | MOD_NIGHT_CORE), 1.5);
        assert_eq!(replay_rate(MOD_HALF_TIME), 0.75);
        assert_eq!(replay_rate(MOD_HALF_TIME | MOD_NIGHT_CORE), 1.5);

        let map = map();
        let track = replay(MOD_DOUBLE_TIME | MOD_NIGHT_CORE, 0, &map.md5);
        let mut state = PlaybackState {
            mode: PreviewMode::Replay,
            time: 600.0,
            ..Default::default()
        };
        let scene = evaluate_scene(&map, Some(&track), &state);
        // 600 мс реального времени при DT — это 900 мс на таймлайне карты.
        assert_eq!(scene.rate, 1.5);
        assert_eq!(scene.time, 600.0);
        assert_eq!(scene.map_time, 900.0);
        let again = evaluate_scene(&map, Some(&track), &state);
        assert_eq!(scene.objects[0].alpha, again.objects[0].alpha);
        assert_eq!(scene.map_time, again.map_time);

        state.time = 2000.0;
        let scene = evaluate_scene(&map, Some(&track), &state);
        assert_eq!(scene.map_time, 3000.0);

        let slow = replay(MOD_HALF_TIME, 0, &map.md5);
        state.time = 600.0;
        let scene = evaluate_scene(&map, Some(&slow), &state);
        assert_eq!(scene.rate, 0.75);
        assert_eq!(scene.map_time, 450.0);
    }

    #[test]
    fn incompatible_replay_is_rejected_with_specific_reason() {
        let map = map();
        let wrong_map = replay(0, 0, "ffffffffffffffffffffffffffffffff");
        assert_eq!(
            replay_compatibility(&map, &wrong_map),
            ReplayCompatibility::BeatmapMismatch {
                expected: map.md5.clone(),
                actual: "ffffffffffffffffffffffffffffffff".into(),
            }
        );
        assert!(replay_compatibility(&map, &wrong_map).reason().is_some());

        let mania = replay(0, 3, &map.md5);
        assert_eq!(
            replay_compatibility(&map, &mania),
            ReplayCompatibility::UnsupportedMode(3)
        );
        assert!(
            replay_compatibility(&map, &mania)
                .reason()
                .unwrap()
                .contains("osu!mania")
        );

        let mut state = PlaybackState {
            mode: PreviewMode::Replay,
            time: 500.0,
            ..Default::default()
        };
        let scene = evaluate_scene(&map, Some(&mania), &state);
        assert!(
            scene.cursor.is_none(),
            "несовместимый реплей не даёт курсор"
        );
        assert_eq!(scene.rate, 1.0);
        state.mode = PreviewMode::Map;
        let scene = evaluate_scene(&map, Some(&replay(0, 0, &map.md5)), &state);
        assert!(
            scene.cursor.is_none(),
            "в режиме карты курсор реплея не рисуется"
        );
    }
}
