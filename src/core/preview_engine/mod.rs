mod beatmap;
mod curve;
mod library;
mod replay;

pub use beatmap::{
    BeatmapDifficulty, BeatmapDocument, BeatmapError, BeatmapMetadata, HitObject, HitObjectKind,
    SliderData, TimingPoint,
};
pub use curve::{CurveKind, SliderPath};
pub use library::{
    BeatmapSetDocument, LibraryError, ReplayLibrary, ReplayLibraryEntry, import_beatmap_source,
    matching_replays, scan_replay_library,
};
pub use replay::{CursorSample, ReplayError, ReplayFrame, ReplayMetadata, ReplayTrack};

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

    pub fn advance(&mut self, elapsed_seconds: f64, duration: f64) {
        if !self.playing || !elapsed_seconds.is_finite() {
            return;
        }
        let next = self.time + elapsed_seconds.max(0.0) * self.speed.clamp(0.1, 4.0);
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
    pub alpha: f32,
    pub approach_scale: Option<f32>,
    pub slider_progress: Option<f64>,
}

#[derive(Debug)]
pub struct EvaluatedScene<'a> {
    pub time: f64,
    pub objects: Vec<EvaluatedObject<'a>>,
    pub cursor: Option<CursorSample>,
}

pub fn evaluate_scene<'a>(
    map: &'a BeatmapDocument,
    replay: Option<&ReplayTrack>,
    state: &PlaybackState,
) -> EvaluatedScene<'a> {
    if state.mode == PreviewMode::Layout {
        return EvaluatedScene {
            time: state.time,
            objects: Vec::new(),
            cursor: None,
        };
    }
    let preempt = approach_preempt(map.difficulty.approach_rate);
    let fade_in = preempt * 2.0 / 3.0;
    let objects = map
        .hit_objects
        .iter()
        .filter(|object| {
            state.time >= object.start_time - preempt && state.time <= object.end_time + 180.0
        })
        .map(|object| {
            let age = state.time - object.start_time;
            let fade = ((age + preempt) / fade_in).clamp(0.0, 1.0) as f32;
            let after = ((state.time - object.end_time) / 180.0).clamp(0.0, 1.0) as f32;
            let alpha = fade * (1.0 - after);
            let (position, slider_progress) = match &object.kind {
                HitObjectKind::Circle => (object.position, None),
                HitObjectKind::Slider(slider) => (
                    slider.position_at(object.start_time, state.time),
                    Some(((state.time - object.start_time) / slider.duration).clamp(0.0, 1.0)),
                ),
                HitObjectKind::Spinner => ([256.0, 192.0], None),
            };
            let approach_scale =
                (age < 0.0).then(|| 1.0 + 3.0 * (-age / preempt).clamp(0.0, 1.0) as f32);
            EvaluatedObject {
                object,
                position,
                alpha,
                approach_scale,
                slider_progress,
            }
        })
        .collect();
    let cursor = if state.mode == PreviewMode::Replay {
        replay
            .filter(|track| track.metadata.beatmap_md5.eq_ignore_ascii_case(&map.md5))
            .and_then(|track| track.cursor_at(state.time))
    } else {
        None
    };
    EvaluatedScene {
        time: state.time,
        objects,
        cursor,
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
}
