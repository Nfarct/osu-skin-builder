use std::{
    fs, io,
    path::{Path, PathBuf},
};

use thiserror::Error;

use super::curve::{CurveKind, SliderPath};

#[derive(Debug, Error)]
pub enum BeatmapError {
    #[error("Не удалось прочитать карту: {0}")]
    Io(#[from] io::Error),
    #[error("В файле отсутствует строка osu file format v…")]
    MissingVersion,
    #[error("Поддерживаются только карты osu!standard; режим в файле: {0}")]
    UnsupportedMode(u8),
    #[error("Ошибка в строке {line}: {message}")]
    Parse { line: usize, message: String },
}

#[derive(Debug, Clone, Default)]
pub struct BeatmapMetadata {
    pub title: String,
    pub artist: String,
    pub creator: String,
    pub difficulty_name: String,
    pub beatmap_id: Option<u64>,
    pub beatmap_set_id: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct BeatmapDifficulty {
    pub circle_size: f32,
    pub approach_rate: f32,
    pub overall_difficulty: f32,
    pub hp_drain_rate: f32,
    pub slider_multiplier: f32,
    pub slider_tick_rate: f32,
    pub stack_leniency: f32,
}

impl Default for BeatmapDifficulty {
    fn default() -> Self {
        Self {
            circle_size: 5.0,
            approach_rate: 5.0,
            overall_difficulty: 5.0,
            hp_drain_rate: 5.0,
            slider_multiplier: 1.4,
            slider_tick_rate: 1.0,
            stack_leniency: 0.7,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TimingPoint {
    pub time: f64,
    pub beat_length: f64,
    pub meter: u32,
    pub sample_set: u8,
    pub sample_index: u32,
    pub volume: u8,
    pub uninherited: bool,
    pub effects: u32,
}

#[derive(Debug, Clone)]
pub struct HitObject {
    pub id: u64,
    pub start_time: f64,
    pub end_time: f64,
    pub position: [f32; 2],
    pub stack_height: i32,
    pub combo_number: u32,
    pub combo_colour: usize,
    pub new_combo: bool,
    pub kind: HitObjectKind,
}

impl HitObject {
    /// Смещение позиции объекта при stacking (в пикселях playfield osu!standard).
    pub fn stack_offset(&self, circle_size: f32) -> [f32; 2] {
        let radius = 54.4 - 4.48 * circle_size.clamp(0.0, 10.0);
        let shift = -(self.stack_height as f32) * radius * 0.1;
        [shift, shift]
    }
}

#[derive(Debug, Clone)]
pub enum HitObjectKind {
    Circle,
    Slider(SliderData),
    Spinner,
}

#[derive(Debug, Clone)]
pub struct SliderData {
    pub path: SliderPath,
    pub slides: u16,
    pub span_duration: f64,
    pub duration: f64,
    pub beat_length: f64,
    pub slider_velocity: f32,
}

impl SliderData {
    pub fn position_at(&self, object_start: f64, time: f64) -> [f32; 2] {
        if self.span_duration <= 0.0 {
            return self.path.position_at_progress(0.0);
        }
        let span = ((time - object_start) / self.span_duration)
            .floor()
            .clamp(0.0, f64::from(self.slides - 1)) as u16;
        let mut progress = ((time - object_start) / self.span_duration)
            .clamp(0.0, self.slides as f64)
            - f64::from(span);
        if span == self.slides - 1 && time >= object_start + self.duration {
            progress = 1.0;
        }
        if span % 2 == 1 {
            progress = 1.0 - progress;
        }
        self.path.position_at_progress(progress)
    }
}

#[derive(Debug, Clone)]
pub struct BeatmapDocument {
    pub source: PathBuf,
    pub md5: String,
    pub format_version: u32,
    pub metadata: BeatmapMetadata,
    pub difficulty: BeatmapDifficulty,
    pub timing_points: Vec<TimingPoint>,
    pub hit_objects: Vec<HitObject>,
    pub combo_colours: Vec<[u8; 3]>,
    pub audio_file: Option<PathBuf>,
    pub background_file: Option<PathBuf>,
    pub warnings: Vec<String>,
}

impl BeatmapDocument {
    pub fn load(path: &Path) -> Result<Self, BeatmapError> {
        Self::parse(&fs::read(path)?, path.to_path_buf())
    }

    pub fn parse(bytes: &[u8], source: PathBuf) -> Result<Self, BeatmapError> {
        let text = String::from_utf8_lossy(bytes);
        let first = text.lines().next().map(str::trim).unwrap_or_default();
        let version = first
            .strip_prefix('\u{feff}')
            .unwrap_or(first)
            .strip_prefix("osu file format v")
            .and_then(|value| value.trim().parse::<u32>().ok())
            .ok_or(BeatmapError::MissingVersion)?;
        let mut document = Self {
            source,
            md5: format!("{:x}", md5::compute(bytes)),
            format_version: version,
            metadata: BeatmapMetadata::default(),
            difficulty: BeatmapDifficulty::default(),
            timing_points: Vec::new(),
            hit_objects: Vec::new(),
            combo_colours: Vec::new(),
            audio_file: None,
            background_file: None,
            warnings: Vec::new(),
        };
        let mut section = String::new();
        let mut raw_objects = Vec::new();
        let mut mode = 0_u8;
        let mut approach_rate = None;
        for (index, raw_line) in text.lines().enumerate() {
            let line_number = index + 1;
            let line = raw_line.trim().trim_start_matches('\u{feff}');
            if line.is_empty() || line.starts_with("//") {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].to_ascii_lowercase();
                continue;
            }
            let result = match section.as_str() {
                "general" => parse_general(line, &mut document, &mut mode),
                "metadata" => parse_metadata(line, &mut document.metadata),
                "difficulty" => {
                    parse_difficulty(line, &mut document.difficulty, &mut approach_rate)
                }
                "events" => parse_event(line, &mut document),
                "timingpoints" => match parse_timing_point(line) {
                    Ok(point) => {
                        document.timing_points.push(point);
                        Ok(())
                    }
                    Err(message) => {
                        document
                            .warnings
                            .push(format!("TimingPoints строка {line_number}: {message}"));
                        Ok(())
                    }
                },
                "colours" => parse_colour(line, &mut document),
                "hitobjects" => match parse_hit_object(line) {
                    Ok(object) => {
                        raw_objects.push(object);
                        Ok(())
                    }
                    Err(message) => {
                        document
                            .warnings
                            .push(format!("HitObjects строка {line_number}: {message}"));
                        Ok(())
                    }
                },
                _ => Ok(()),
            };
            if let Err(message) = result {
                return Err(BeatmapError::Parse {
                    line: line_number,
                    message,
                });
            }
        }
        if mode != 0 {
            return Err(BeatmapError::UnsupportedMode(mode));
        }
        document.difficulty.approach_rate =
            approach_rate.unwrap_or(document.difficulty.overall_difficulty);
        document
            .timing_points
            .sort_by(|a, b| a.time.total_cmp(&b.time));
        raw_objects.sort_by(|a, b| a.start_time.total_cmp(&b.start_time));
        let mut combo_colour = 0_usize;
        let mut combo_number = 0_u32;
        let mut seen_combo_object = false;
        for (index, mut raw) in raw_objects.into_iter().enumerate() {
            let is_spinner = matches!(raw.kind, HitObjectKind::Spinner);
            if raw.new_combo && !is_spinner {
                if seen_combo_object {
                    combo_colour += 1 + usize::from(raw.combo_skip);
                }
                combo_number = 0;
            }
            if !is_spinner {
                seen_combo_object = true;
                combo_number += 1;
            }
            let end_time = match &mut raw.kind {
                HitObjectKind::Slider(slider) => {
                    let timing = timing_at(&document.timing_points, raw.start_time);
                    slider.beat_length = timing.0;
                    slider.slider_velocity = timing.1;
                    slider.span_duration = f64::from(slider.path.pixel_length)
                        / (f64::from(document.difficulty.slider_multiplier)
                            * 100.0
                            * f64::from(timing.1))
                        * timing.0;
                    slider.duration = slider.span_duration * f64::from(slider.slides);
                    raw.start_time + slider.duration
                }
                HitObjectKind::Spinner => raw.end_time,
                HitObjectKind::Circle => raw.start_time,
            };
            document.hit_objects.push(HitObject {
                id: index as u64 + 1,
                start_time: raw.start_time,
                end_time,
                position: raw.position,
                stack_height: 0,
                combo_number,
                combo_colour,
                new_combo: raw.new_combo,
                kind: raw.kind,
            });
        }
        apply_stacking(
            &mut document.hit_objects,
            document.difficulty.approach_rate,
            document.difficulty.stack_leniency,
        );
        Ok(document)
    }

    pub fn directory(&self) -> Option<&Path> {
        self.source.parent()
    }
}

struct RawHitObject {
    start_time: f64,
    end_time: f64,
    position: [f32; 2],
    new_combo: bool,
    combo_skip: u8,
    kind: HitObjectKind,
}

fn parse_hit_object(line: &str) -> Result<RawHitObject, String> {
    let fields: Vec<_> = line.split(',').map(str::trim).collect();
    if fields.len() < 5 {
        return Err("у hit object меньше пяти обязательных полей".into());
    }
    let position = [number(fields[0])?, number(fields[1])?];
    let start_time = number(fields[2])?;
    let object_type = integer::<u16>(fields[3])?;
    let new_combo = object_type & 4 != 0;
    let combo_skip = ((object_type >> 4) & 7) as u8;
    let kind = if object_type & 2 != 0 {
        if fields.len() < 8 {
            return Err("у слайдера отсутствуют параметры кривой".into());
        }
        let mut curve = fields[5].split('|');
        let curve_kind = match curve.next().unwrap_or("L") {
            "B" => CurveKind::Bezier,
            "C" => CurveKind::CatmullRom,
            "P" => CurveKind::PerfectCircle,
            _ => CurveKind::Linear,
        };
        let mut points = vec![position];
        for point in curve {
            let (x, y) = point
                .split_once(':')
                .ok_or("некорректная контрольная точка")?;
            points.push([number(x)?, number(y)?]);
        }
        let slides = integer::<u16>(fields[6])?.max(1);
        let pixel_length = number::<f32>(fields[7])?.max(0.0);
        HitObjectKind::Slider(SliderData {
            path: SliderPath::new(curve_kind, points, pixel_length),
            slides,
            span_duration: 0.0,
            duration: 0.0,
            beat_length: 500.0,
            slider_velocity: 1.0,
        })
    } else if object_type & 8 != 0 {
        HitObjectKind::Spinner
    } else {
        HitObjectKind::Circle
    };
    let end_time = if matches!(kind, HitObjectKind::Spinner) {
        number(fields.get(5).ok_or("у спиннера нет endTime")?)?
    } else {
        start_time
    };
    Ok(RawHitObject {
        start_time,
        end_time,
        position,
        new_combo,
        combo_skip,
        kind,
    })
}

fn timing_at(points: &[TimingPoint], time: f64) -> (f64, f32) {
    let active = points.partition_point(|point| point.time <= time);
    let inherited = points[..active]
        .iter()
        .rev()
        .find(|point| !point.uninherited && point.beat_length < 0.0);
    let beat_length = points[..active]
        .iter()
        .rev()
        .find(|point| point.uninherited && point.beat_length > 0.0)
        .map_or(500.0, |point| point.beat_length);
    let velocity = inherited.map_or(1.0, |point| {
        (-100.0 / point.beat_length).clamp(0.1, 10.0) as f32
    });
    (beat_length, velocity)
}

fn parse_general(line: &str, document: &mut BeatmapDocument, mode: &mut u8) -> Result<(), String> {
    let (key, value) = property(line)?;
    match key.to_ascii_lowercase().as_str() {
        "audiofilename" => document.audio_file = Some(PathBuf::from(value)),
        "mode" => *mode = integer(value)?,
        "stackleniency" => document.difficulty.stack_leniency = number(value)?,
        _ => {}
    }
    Ok(())
}

fn parse_metadata(line: &str, metadata: &mut BeatmapMetadata) -> Result<(), String> {
    let (key, value) = property(line)?;
    match key.to_ascii_lowercase().as_str() {
        "title" | "titleunicode"
            if metadata.title.is_empty() || key.eq_ignore_ascii_case("titleunicode") =>
        {
            metadata.title = value.into()
        }
        "artist" | "artistunicode"
            if metadata.artist.is_empty() || key.eq_ignore_ascii_case("artistunicode") =>
        {
            metadata.artist = value.into()
        }
        "creator" => metadata.creator = value.into(),
        "version" => metadata.difficulty_name = value.into(),
        "beatmapid" => metadata.beatmap_id = integer(value).ok(),
        "beatmapsetid" => metadata.beatmap_set_id = integer(value).ok(),
        _ => {}
    }
    Ok(())
}

fn parse_difficulty(
    line: &str,
    difficulty: &mut BeatmapDifficulty,
    approach_rate: &mut Option<f32>,
) -> Result<(), String> {
    let (key, value) = property(line)?;
    match key.to_ascii_lowercase().as_str() {
        "hpdrainrate" => difficulty.hp_drain_rate = number(value)?,
        "circlesize" => difficulty.circle_size = number(value)?,
        "overalldifficulty" => difficulty.overall_difficulty = number(value)?,
        "approachrate" => *approach_rate = Some(number(value)?),
        "slidermultiplier" => difficulty.slider_multiplier = number(value)?,
        "slidertickrate" => difficulty.slider_tick_rate = number(value)?,
        _ => {}
    }
    Ok(())
}

fn parse_timing_point(line: &str) -> Result<TimingPoint, String> {
    let fields: Vec<_> = line.split(',').map(str::trim).collect();
    if fields.len() < 2 {
        return Err("у timing point меньше двух полей".into());
    }
    Ok(TimingPoint {
        time: number(fields[0])?,
        beat_length: number(fields[1])?,
        meter: optional(&fields, 2, 4)?,
        sample_set: optional(&fields, 3, 0)?,
        sample_index: optional(&fields, 4, 0)?,
        volume: optional(&fields, 5, 100)?,
        uninherited: optional::<u8>(&fields, 6, 1)? != 0,
        effects: optional(&fields, 7, 0)?,
    })
}

fn parse_event(line: &str, document: &mut BeatmapDocument) -> Result<(), String> {
    let fields: Vec<_> = line.split(',').map(str::trim).collect();
    if fields.len() >= 3 && (fields[0] == "0" || fields[0].eq_ignore_ascii_case("background")) {
        document.background_file = Some(PathBuf::from(fields[2].trim_matches('"')));
    }
    Ok(())
}

fn parse_colour(line: &str, document: &mut BeatmapDocument) -> Result<(), String> {
    let (key, value) = property(line)?;
    if !key.to_ascii_lowercase().starts_with("combo") {
        return Ok(());
    }
    let index = key[5..]
        .parse::<usize>()
        .map_err(|_| "некорректный Combo#")?;
    let rgb: Vec<u8> = value
        .split(',')
        .map(|part| integer(part.trim()))
        .collect::<Result<_, _>>()?;
    if rgb.len() != 3 {
        return Err("Combo colour должен содержать RGB".into());
    }
    if document.combo_colours.len() < index {
        document.combo_colours.resize(index, [255, 255, 255]);
    }
    document.combo_colours[index - 1] = [rgb[0], rgb[1], rgb[2]];
    Ok(())
}

fn property(line: &str) -> Result<(&str, &str), String> {
    line.split_once(':')
        .map(|(key, value)| (key.trim(), value.trim()))
        .ok_or_else(|| "ожидалась пара key:value".into())
}

fn optional<T: std::str::FromStr>(fields: &[&str], index: usize, fallback: T) -> Result<T, String> {
    fields
        .get(index)
        .filter(|value| !value.is_empty())
        .map_or(Ok(fallback), |value| integer(value))
}

fn number<T: std::str::FromStr>(value: &str) -> Result<T, String> {
    value
        .parse()
        .map_err(|_| format!("некорректное число «{value}»"))
}

fn integer<T: std::str::FromStr>(value: &str) -> Result<T, String> {
    number(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: &str = "osu file format v14\n\n[General]\nAudioFilename: song.mp3\nMode: 0\n[Metadata]\nTitle:Parser fixture\nArtist:Core test\nCreator:OSB\nVersion:Unit\n[Difficulty]\nCircleSize:4\nOverallDifficulty:8\nApproachRate:9\nSliderMultiplier:1.4\nSliderTickRate:1\n[TimingPoints]\n0,500,4,1,0,80,1,0\n1000,-50,4,1,0,80,0,0\n[Colours]\nCombo1 : 255,0,128\nCombo2 : 0,128,255\n[HitObjects]\n64,64,1000,5,0\n100,100,2000,6,0,L|200:100,2,100\n256,192,3000,12,0,4000\n";

    #[test]
    fn parses_normalized_objects_timing_and_combo_numbers() {
        let map = BeatmapDocument::parse(MAP.as_bytes(), PathBuf::from("fixture.osu")).unwrap();
        assert_eq!(map.hit_objects.len(), 3);
        assert_eq!(map.difficulty.approach_rate, 9.0);
        assert_eq!(map.hit_objects[0].combo_number, 1);
        assert_eq!(map.hit_objects[1].combo_colour, 1);
        let HitObjectKind::Slider(slider) = &map.hit_objects[1].kind else {
            panic!("slider")
        };
        assert!((slider.slider_velocity - 2.0).abs() < 0.001);
        assert!((slider.span_duration - 178.57143).abs() < 0.01);
        assert_eq!(map.hit_objects[2].end_time, 4000.0);
    }

    #[test]
    fn slider_ball_reverses_on_each_repeat() {
        let map = BeatmapDocument::parse(MAP.as_bytes(), PathBuf::from("fixture.osu")).unwrap();
        let HitObjectKind::Slider(slider) = &map.hit_objects[1].kind else {
            panic!("slider")
        };
        assert_eq!(slider.position_at(2000.0, 2000.0), [100.0, 100.0]);
        assert_eq!(
            slider.position_at(2000.0, 2000.0 + slider.duration),
            [100.0, 100.0]
        );
        let middle = slider.position_at(2000.0, 2000.0 + slider.span_duration * 1.5);
        assert!((middle[0] - 150.0).abs() < 0.01);
    }

    #[test]
    fn md5_is_for_the_exact_osu_bytes() {
        let map = BeatmapDocument::parse(MAP.as_bytes(), PathBuf::from("fixture.osu")).unwrap();
        assert_eq!(map.md5, format!("{:x}", md5::compute(MAP.as_bytes())));
    }

    #[test]
    fn invalid_hit_object_or_timing_point_records_warning_without_failing() {
        let broken = format!("{MAP}bad_object_line\n");
        let map = BeatmapDocument::parse(broken.as_bytes(), PathBuf::from("broken.osu")).unwrap();
        assert_eq!(map.hit_objects.len(), 3);
        assert_eq!(map.warnings.len(), 1);
    }

    #[test]
    fn stacking_offsets_close_overlapping_circles() {
        let stacked = "osu file format v14\n[General]\nMode: 0\nStackLeniency: 0.7\n[Difficulty]\nCircleSize: 4\nApproachRate: 9\n[HitObjects]\n256,192,1000,1,0\n256,192,1150,1,0\n";
        let map = BeatmapDocument::parse(stacked.as_bytes(), PathBuf::from("stack.osu")).unwrap();
        assert_eq!(map.hit_objects[0].stack_height, 1);
        assert_eq!(map.hit_objects[1].stack_height, 0);
        let offset = map.hit_objects[0].stack_offset(4.0);
        assert!(offset[0] < 0.0 && offset[1] < 0.0);
    }
}

fn apply_stacking(objects: &mut [HitObject], approach_rate: f32, stack_leniency: f32) {
    const STACK_DISTANCE_SQ: f32 = 3.0 * 3.0;
    let preempt = super::approach_preempt(approach_rate);
    let threshold = preempt * f64::from(stack_leniency.clamp(0.0, 1.0));
    if objects.len() < 2 || threshold <= 0.0 {
        return;
    }
    for i in (1..objects.len()).rev() {
        if objects[i].stack_height != 0 || matches!(objects[i].kind, HitObjectKind::Spinner) {
            continue;
        }
        let mut n = i;
        for j in (0..i).rev() {
            if matches!(objects[j].kind, HitObjectKind::Spinner) {
                continue;
            }
            if objects[n].start_time - objects[j].end_time > threshold {
                break;
            }
            let pos_n = objects[n].position;
            let pos_j = objects[j].position;
            let dx = pos_n[0] - pos_j[0];
            let dy = pos_n[1] - pos_j[1];
            if dx * dx + dy * dy < STACK_DISTANCE_SQ {
                objects[j].stack_height = objects[n].stack_height + 1;
                n = j;
            }
        }
    }
}
