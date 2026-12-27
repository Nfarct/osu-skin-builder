use std::path::{Path, PathBuf};

use eframe::egui;
use osu_skin_builder::core::preview_engine::{
    BeatmapDocument, BeatmapSetDocument, PlaybackState, PreviewMode, ReplayLibrary, ReplayTrack,
    evaluate_scene,
};

pub struct PreviewSession {
    pub state: PlaybackState,
    pub map_set: Option<BeatmapSetDocument>,
    pub map_index: usize,
    pub replay: Option<ReplayTrack>,
    pub replay_library: ReplayLibrary,
    pub cache_root: PathBuf,
    pub map_generation: u64,
    pub replay_generation: u64,
    pub map_request: u64,
    pub replay_request: u64,
    last_frame: Option<f64>,
}

impl PreviewSession {
    pub fn new(cache_root: PathBuf) -> Self {
        Self {
            state: PlaybackState::default(),
            map_set: None,
            map_index: 0,
            replay: None,
            replay_library: ReplayLibrary::default(),
            cache_root,
            map_generation: 0,
            replay_generation: 0,
            map_request: 0,
            replay_request: 0,
            last_frame: None,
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
        self.replay_generation = self.replay_generation.wrapping_add(1);
        self.state.mode = PreviewMode::Map;
        self.state.time = 0.0;
        self.state.playing = false;
        self.last_frame = None;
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
        self.replay_generation = self.replay_generation.wrapping_add(1);
        self.state.time = 0.0;
        self.state.playing = false;
        self.last_frame = None;
    }

    pub fn set_replay(&mut self, replay: ReplayTrack) -> bool {
        if self
            .current_map()
            .is_none_or(|map| !map.md5.eq_ignore_ascii_case(&replay.metadata.beatmap_md5))
        {
            return false;
        }
        self.replay_generation = self.replay_generation.wrapping_add(1);
        self.replay = Some(replay);
        self.state.mode = PreviewMode::Replay;
        self.state.time = 0.0;
        self.state.playing = false;
        self.last_frame = None;
        true
    }

    pub fn set_mode(&mut self, mode: PreviewMode) {
        if mode == PreviewMode::Map && self.current_map().is_none()
            || mode == PreviewMode::Replay && self.replay.is_none()
        {
            return;
        }
        self.state.mode = mode;
        self.state.time = 0.0;
        self.last_frame = None;
    }

    pub fn duration(&self) -> f64 {
        let map_end = self
            .current_map()
            .and_then(|map| map.hit_objects.last())
            .map_or(0.0, |object| object.end_time + 1000.0);
        match self.state.mode {
            PreviewMode::Layout => 6000.0,
            PreviewMode::Map => map_end,
            PreviewMode::Replay => {
                map_end.max(self.replay.as_ref().map_or(0.0, ReplayTrack::duration))
            }
        }
    }

    pub fn toggle_playing(&mut self) {
        if self.duration() > 0.0 && self.state.time >= self.duration() {
            self.state.time = 0.0;
        }
        self.state.playing = !self.state.playing;
        self.last_frame = None;
    }

    pub fn replay_from_start(&mut self) {
        self.state.time = 0.0;
        self.state.playing = true;
        self.last_frame = None;
    }

    pub fn seek(&mut self, time: f64) {
        self.state.seek(time, self.duration());
        self.last_frame = None;
    }

    pub fn advance(&mut self, context: &egui::Context) {
        if self.state.mode == PreviewMode::Layout {
            self.last_frame = None;
            return;
        }
        let now = context.input(|input| input.time);
        let elapsed = self
            .last_frame
            .map_or(0.0, |last| (now - last).clamp(0.0, 0.1));
        self.last_frame = Some(now);
        let duration = self.duration();
        self.state.advance(elapsed * 1000.0, duration);
        if self.state.playing {
            context.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }

    pub fn evaluated_scene(
        &self,
    ) -> Option<osu_skin_builder::core::preview_engine::EvaluatedScene<'_>> {
        let map = self.current_map()?;
        (self.state.mode != PreviewMode::Layout)
            .then(|| evaluate_scene(map, self.replay.as_ref(), &self.state))
    }

    pub fn background_path(&self) -> Option<PathBuf> {
        let map = self.current_map()?;
        let relative = map.background_file.as_ref()?;
        Some(map.directory().unwrap_or(Path::new("")).join(relative))
    }
}
