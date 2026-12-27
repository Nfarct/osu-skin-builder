use std::{
    fs,
    io::{self, BufReader, Cursor, Read, Write},
    path::Path,
};

use thiserror::Error;

const MAX_STRING_BYTES: usize = 1024 * 1024;
const MAX_REPLAY_BYTES: usize = 512 * 1024 * 1024;
const MAX_DECOMPRESSED_BYTES: usize = 128 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum ReplayError {
    #[error("Не удалось прочитать реплей: {0}")]
    Io(#[from] io::Error),
    #[error("Неожиданный конец .osr")]
    UnexpectedEof,
    #[error("Некорректные данные .osr: {0}")]
    Invalid(String),
    #[error("Не удалось распаковать LZMA-данные реплея: {0}")]
    Lzma(String),
    #[error("Реплей превышает ограничение размера")]
    SizeLimit,
}

#[derive(Debug, Clone, Default)]
pub struct ReplayMetadata {
    pub game_mode: u8,
    pub game_version: u32,
    pub beatmap_md5: String,
    pub player_name: String,
    pub replay_md5: String,
    pub count_300: u16,
    pub count_100: u16,
    pub count_50: u16,
    pub count_geki: u16,
    pub count_katu: u16,
    pub count_miss: u16,
    pub total_score: u32,
    pub greatest_combo: u16,
    pub full_combo: bool,
    pub mods: u32,
    pub life_bar_graph: String,
    pub timestamp_ticks: i64,
    pub online_score_id: i64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReplayFrame {
    pub time: f64,
    pub position: [f32; 2],
    pub keys: u32,
}

#[derive(Debug, Clone)]
pub struct ReplayTrack {
    pub metadata: ReplayMetadata,
    pub frames: Vec<ReplayFrame>,
    pub rng_seed: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CursorSample {
    pub time: f64,
    pub position: [f32; 2],
    pub keys: u32,
}

impl ReplayTrack {
    pub fn load(path: &Path) -> Result<Self, ReplayError> {
        let file = fs::File::open(path)?;
        if file.metadata()?.len() > MAX_REPLAY_BYTES as u64 {
            return Err(ReplayError::SizeLimit);
        }
        Self::parse(BufReader::new(file))
    }

    pub fn parse(reader: impl Read) -> Result<Self, ReplayError> {
        let mut reader = BinaryReader::new(reader);
        let mut metadata = ReplayMetadata {
            game_mode: reader.byte()?,
            game_version: reader.u32()?,
            beatmap_md5: reader.string()?,
            player_name: reader.string()?,
            replay_md5: reader.string()?,
            count_300: reader.u16()?,
            count_100: reader.u16()?,
            count_50: reader.u16()?,
            count_geki: reader.u16()?,
            count_katu: reader.u16()?,
            count_miss: reader.u16()?,
            total_score: reader.u32()?,
            greatest_combo: reader.u16()?,
            full_combo: reader.byte()? != 0,
            mods: reader.u32()?,
            life_bar_graph: reader.string()?,
            timestamp_ticks: reader.i64()?,
            ..Default::default()
        };
        let compressed_length = reader.i32()?;
        if compressed_length < 0 || compressed_length as usize > MAX_REPLAY_BYTES {
            return Err(ReplayError::SizeLimit);
        }
        let compressed = reader.bytes(compressed_length as usize)?;
        let mut output = LimitedWriter::new(Vec::new(), MAX_DECOMPRESSED_BYTES);
        lzma_rs::lzma_decompress(&mut Cursor::new(compressed), &mut output)
            .map_err(|error| ReplayError::Lzma(error.to_string()))?;
        metadata.online_score_id = reader.i64().unwrap_or(0);
        let (frames, rng_seed) = parse_frames(&output.into_inner())?;
        Ok(Self {
            metadata,
            frames,
            rng_seed,
        })
    }

    pub fn duration(&self) -> f64 {
        self.frames.last().map_or(0.0, |frame| frame.time).max(0.0)
    }

    pub fn cursor_at(&self, time: f64) -> Option<CursorSample> {
        let first = self.frames.first()?;
        if time <= first.time {
            return Some(sample(first));
        }
        let last = self.frames.last()?;
        if time >= last.time {
            return Some(sample(last));
        }
        let next = self.frames.partition_point(|frame| frame.time <= time);
        let a = self.frames[next - 1];
        let b = self.frames[next];
        let amount = ((time - a.time) / (b.time - a.time)).clamp(0.0, 1.0) as f32;
        Some(CursorSample {
            time,
            position: [
                a.position[0] + (b.position[0] - a.position[0]) * amount,
                a.position[1] + (b.position[1] - a.position[1]) * amount,
            ],
            keys: if amount < 1.0 { a.keys } else { b.keys },
        })
    }

    pub fn cursor_trail_at(
        &self,
        time: f64,
        count: usize,
        window_ms: f64,
    ) -> Vec<CursorSample> {
        if count == 0 || window_ms <= 0.0 || self.frames.is_empty() {
            return Vec::new();
        }
        (1..=count)
            .filter_map(|step| {
                let sample_time = time - (step as f64 / count as f64) * window_ms;
                (sample_time >= 0.0)
                    .then(|| self.cursor_at(sample_time))
                    .flatten()
            })
            .collect()
    }
}

fn sample(frame: &ReplayFrame) -> CursorSample {
    CursorSample {
        time: frame.time,
        position: frame.position,
        keys: frame.keys,
    }
}

fn parse_frames(bytes: &[u8]) -> Result<(Vec<ReplayFrame>, Option<i32>), ReplayError> {
    let text =
        std::str::from_utf8(bytes).map_err(|error| ReplayError::Invalid(error.to_string()))?;
    let mut frames = Vec::new();
    let mut time = 0_i64;
    let mut rng_seed = None;
    for line in text
        .split(',')
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        let fields: Vec<_> = line.split('|').collect();
        if fields.len() != 4 {
            return Err(ReplayError::Invalid(format!("некорректный кадр «{line}»")));
        }
        let delta = fields[0]
            .parse::<i64>()
            .map_err(|_| ReplayError::Invalid("некорректный delta time".into()))?;
        if delta == -12345 {
            rng_seed = Some(
                fields[3]
                    .parse::<i32>()
                    .map_err(|_| ReplayError::Invalid("некорректный RNG seed".into()))?,
            );
            continue;
        }
        time = time
            .checked_add(delta)
            .ok_or_else(|| ReplayError::Invalid("переполнение времени реплея".into()))?;
        let position = [
            fields[1]
                .parse::<f32>()
                .map_err(|_| ReplayError::Invalid("некорректная X-координата".into()))?,
            fields[2]
                .parse::<f32>()
                .map_err(|_| ReplayError::Invalid("некорректная Y-координата".into()))?,
        ];
        if !position.iter().all(|value| value.is_finite()) {
            return Err(ReplayError::Invalid("нечисловая координата курсора".into()));
        }
        let keys = fields[3]
            .parse::<u32>()
            .map_err(|_| ReplayError::Invalid("некорректные клавиши".into()))?;
        frames.push(ReplayFrame {
            time: time as f64,
            position,
            keys,
        });
    }
    Ok((frames, rng_seed))
}

struct BinaryReader<R> {
    inner: R,
}

impl<R: Read> BinaryReader<R> {
    fn new(inner: R) -> Self {
        Self { inner }
    }

    fn bytes(&mut self, length: usize) -> Result<Vec<u8>, ReplayError> {
        let mut bytes = vec![0; length];
        self.inner.read_exact(&mut bytes).map_err(|error| {
            if error.kind() == io::ErrorKind::UnexpectedEof {
                ReplayError::UnexpectedEof
            } else {
                ReplayError::Io(error)
            }
        })?;
        Ok(bytes)
    }

    fn byte(&mut self) -> Result<u8, ReplayError> {
        Ok(self.bytes(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, ReplayError> {
        Ok(u16::from_le_bytes(self.bytes(2)?.try_into().unwrap()))
    }

    fn u32(&mut self) -> Result<u32, ReplayError> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }

    fn i32(&mut self) -> Result<i32, ReplayError> {
        Ok(i32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }

    fn i64(&mut self) -> Result<i64, ReplayError> {
        Ok(i64::from_le_bytes(self.bytes(8)?.try_into().unwrap()))
    }

    fn string(&mut self) -> Result<String, ReplayError> {
        match self.byte()? {
            0 => Ok(String::new()),
            0x0b => {
                let length = self.uleb128()?;
                if length > MAX_STRING_BYTES {
                    return Err(ReplayError::SizeLimit);
                }
                String::from_utf8(self.bytes(length)?)
                    .map_err(|error| ReplayError::Invalid(error.to_string()))
            }
            marker => Err(ReplayError::Invalid(format!(
                "неизвестный маркер строки {marker:#x}"
            ))),
        }
    }

    fn uleb128(&mut self) -> Result<usize, ReplayError> {
        let mut result = 0_usize;
        for shift in (0..=63).step_by(7) {
            let byte = self.byte()?;
            result |= usize::from(byte & 0x7f)
                .checked_shl(shift)
                .ok_or_else(|| ReplayError::Invalid("переполнение ULEB128".into()))?;
            if byte & 0x80 == 0 {
                return Ok(result);
            }
        }
        Err(ReplayError::Invalid("слишком длинный ULEB128".into()))
    }
}

struct LimitedWriter {
    inner: Vec<u8>,
    limit: usize,
}

impl LimitedWriter {
    fn new(inner: Vec<u8>, limit: usize) -> Self {
        Self { inner, limit }
    }

    fn into_inner(self) -> Vec<u8> {
        self.inner
    }
}

impl Write for LimitedWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        if self.inner.len().saturating_add(buffer.len()) > self.limit {
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                "превышен лимит распакованного реплея",
            ));
        }
        self.inner.extend_from_slice(buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_string(output: &mut Vec<u8>, value: &str) {
        output.push(0x0b);
        let mut length = value.len();
        loop {
            let mut byte = (length & 0x7f) as u8;
            length >>= 7;
            if length != 0 {
                byte |= 0x80;
            }
            output.push(byte);
            if length == 0 {
                break;
            }
        }
        output.extend_from_slice(value.as_bytes());
    }

    fn fixture() -> Vec<u8> {
        let mut compressed = Vec::new();
        lzma_rs::lzma_compress(
            &mut Cursor::new(b"0|0|0|0,100|100|50|5,200|200|100|0,-12345|0|0|42,"),
            &mut compressed,
        )
        .unwrap();
        let mut output = vec![0];
        output.extend_from_slice(&20261226_u32.to_le_bytes());
        push_string(&mut output, "0123456789abcdef0123456789abcdef");
        push_string(&mut output, "Fixture player");
        push_string(&mut output, "replay-hash");
        for value in [10_u16, 2, 1, 0, 0, 0] {
            output.extend_from_slice(&value.to_le_bytes());
        }
        output.extend_from_slice(&12345_u32.to_le_bytes());
        output.extend_from_slice(&20_u16.to_le_bytes());
        output.push(1);
        output.extend_from_slice(&64_u32.to_le_bytes());
        push_string(&mut output, "");
        output.extend_from_slice(&0_i64.to_le_bytes());
        output.extend_from_slice(&(compressed.len() as i32).to_le_bytes());
        output.extend_from_slice(&compressed);
        output.extend_from_slice(&99_i64.to_le_bytes());
        output
    }

    #[test]
    fn parses_metadata_lzma_frames_and_seed() {
        let replay = ReplayTrack::parse(Cursor::new(fixture())).unwrap();
        assert_eq!(replay.metadata.player_name, "Fixture player");
        assert_eq!(replay.metadata.online_score_id, 99);
        assert_eq!(replay.frames.len(), 3);
        assert_eq!(replay.rng_seed, Some(42));
        assert_eq!(replay.frames[2].time, 300.0);
    }

    #[test]
    fn seek_interpolates_cursor_and_is_deterministic() {
        let replay = ReplayTrack::parse(Cursor::new(fixture())).unwrap();
        let first = replay.cursor_at(150.0).unwrap();
        let second = replay.cursor_at(150.0).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.position, [125.0, 62.5]);
        assert_eq!(first.keys, 5);
        assert_eq!(replay.cursor_at(-100.0).unwrap().position, [0.0, 0.0]);
        assert_eq!(replay.cursor_at(900.0).unwrap().position, [200.0, 100.0]);
    }
}
