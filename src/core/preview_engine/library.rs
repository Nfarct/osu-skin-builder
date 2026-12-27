use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use thiserror::Error;
use zip::ZipArchive;

use super::{BeatmapDocument, BeatmapError, ReplayError, ReplayTrack};

const MAX_ARCHIVE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_ARCHIVE_FILES: usize = 20_000;

#[derive(Debug, Error)]
pub enum LibraryError {
    #[error("Ошибка файловой системы: {0}")]
    Io(#[from] io::Error),
    #[error("Поддерживаются карты .osu и наборы .osz")]
    UnsupportedBeatmap,
    #[error("В наборе не найдено файлов .osu")]
    EmptyBeatmapSet,
    #[error("Архив содержит небезопасный путь: {0}")]
    UnsafePath(String),
    #[error("Архив содержит символическую ссылку: {0}")]
    Symlink(String),
    #[error("Архив превышает ограничение размера или числа файлов")]
    ArchiveLimit,
    #[error("Повреждённый .osz: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error(transparent)]
    Beatmap(#[from] BeatmapError),
}

#[derive(Debug, Clone)]
pub struct BeatmapSetDocument {
    pub root: PathBuf,
    pub maps: Vec<BeatmapDocument>,
}

#[derive(Debug, Clone)]
pub struct ReplayLibraryEntry {
    pub path: PathBuf,
    pub beatmap_md5: String,
    pub player_name: String,
    pub game_version: u32,
    pub total_score: u32,
    pub greatest_combo: u16,
    pub mods: u32,
    pub timestamp_ticks: i64,
}

#[derive(Debug, Clone, Default)]
pub struct ReplayLibrary {
    pub entries: Vec<ReplayLibraryEntry>,
    pub errors: Vec<String>,
}

impl ReplayLibraryEntry {
    pub fn load(path: &Path) -> Result<Self, ReplayError> {
        let replay = ReplayTrack::load(path)?;
        Ok(Self::from_track(path, &replay))
    }

    pub fn from_track(path: &Path, replay: &ReplayTrack) -> Self {
        Self {
            path: path.to_path_buf(),
            beatmap_md5: replay.metadata.beatmap_md5.clone(),
            player_name: replay.metadata.player_name.clone(),
            game_version: replay.metadata.game_version,
            total_score: replay.metadata.total_score,
            greatest_combo: replay.metadata.greatest_combo,
            mods: replay.metadata.mods,
            timestamp_ticks: replay.metadata.timestamp_ticks,
        }
    }
}

pub fn scan_replay_library(directory: &Path) -> ReplayLibrary {
    let mut library = ReplayLibrary::default();
    let mut paths = Vec::new();
    if let Err(error) = collect_replays(directory, &mut paths) {
        library
            .errors
            .push(format!("{}: {error}", directory.display()));
        return library;
    }
    paths.sort();
    for path in paths {
        match ReplayLibraryEntry::load(&path) {
            Ok(entry) => library.entries.push(entry),
            Err(error) => library.errors.push(format!("{}: {error}", path.display())),
        }
    }
    library
}

pub fn matching_replays<'a>(
    map: &BeatmapDocument,
    library: &'a ReplayLibrary,
) -> Vec<&'a ReplayLibraryEntry> {
    library
        .entries
        .iter()
        .filter(|entry| entry.beatmap_md5.eq_ignore_ascii_case(&map.md5))
        .collect()
}

pub fn import_beatmap_source(
    path: &Path,
    cache_root: &Path,
) -> Result<BeatmapSetDocument, LibraryError> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "osu" => Ok(BeatmapSetDocument {
            root: path.parent().unwrap_or(path).to_path_buf(),
            maps: vec![BeatmapDocument::load(path)?],
        }),
        "osz" => {
            let root = extract_osz(path, cache_root)?;
            let mut paths = Vec::new();
            collect_osu(&root, &mut paths)?;
            paths.sort();
            if paths.is_empty() {
                return Err(LibraryError::EmptyBeatmapSet);
            }
            let maps = paths
                .iter()
                .map(|path| BeatmapDocument::load(path))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(BeatmapSetDocument { root, maps })
        }
        _ => Err(LibraryError::UnsupportedBeatmap),
    }
}

fn extract_osz(path: &Path, cache_root: &Path) -> Result<PathBuf, LibraryError> {
    let bytes = fs::read(path)?;
    if bytes.len() as u64 > MAX_ARCHIVE_BYTES {
        return Err(LibraryError::ArchiveLimit);
    }
    let digest = format!("{:x}", md5::compute(&bytes));
    let destination = cache_root.join("maps").join(digest);
    if destination.join(".complete").is_file() {
        return Ok(destination);
    }
    fs::create_dir_all(destination.parent().unwrap_or(cache_root))?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temporary = destination.with_extension(format!("tmp-{}-{nonce}", std::process::id()));
    fs::create_dir(&temporary)?;
    let result = extract_entries(&bytes, &temporary);
    if let Err(error) = result {
        let _ = fs::remove_dir_all(&temporary);
        return Err(error);
    }
    fs::write(temporary.join(".complete"), b"osu-skin-builder map cache\n")?;
    if destination.exists() {
        let _ = fs::remove_dir_all(&temporary);
        return Ok(destination);
    }
    if let Err(error) = fs::rename(&temporary, &destination) {
        let _ = fs::remove_dir_all(&temporary);
        return Err(LibraryError::Io(error));
    }
    Ok(destination)
}

fn extract_entries(bytes: &[u8], destination: &Path) -> Result<(), LibraryError> {
    let mut archive = ZipArchive::new(io::Cursor::new(bytes))?;
    if archive.len() > MAX_ARCHIVE_FILES {
        return Err(LibraryError::ArchiveLimit);
    }
    let mut total = 0_u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let raw_name = entry.name().to_owned();
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err(LibraryError::Symlink(raw_name));
        }
        let normalized = raw_name.replace('\\', "/");
        if Path::new(&normalized).components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        }) {
            return Err(LibraryError::UnsafePath(raw_name));
        }
        let relative = entry
            .enclosed_name()
            .ok_or_else(|| LibraryError::UnsafePath(raw_name.clone()))?;
        total = total.saturating_add(entry.size());
        if total > MAX_ARCHIVE_BYTES || entry.size() > MAX_FILE_BYTES {
            return Err(LibraryError::ArchiveLimit);
        }
        let output = destination.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(output)?;
            continue;
        }
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = File::create(output)?;
        let written = io::copy(&mut (&mut entry).take(MAX_FILE_BYTES + 1), &mut file)?;
        if written > MAX_FILE_BYTES {
            return Err(LibraryError::ArchiveLimit);
        }
    }
    Ok(())
}

fn collect_replays(directory: &Path, output: &mut Vec<PathBuf>) -> io::Result<()> {
    collect_by_extension(directory, "osr", output)
}

fn collect_osu(directory: &Path, output: &mut Vec<PathBuf>) -> io::Result<()> {
    collect_by_extension(directory, "osu", output)
}

fn collect_by_extension(
    directory: &Path,
    extension: &str,
    output: &mut Vec<PathBuf>,
) -> io::Result<()> {
    let mut entries = fs::read_dir(directory)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|entry| entry.path());
    for entry in entries {
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            collect_by_extension(&entry.path(), extension, output)?;
        } else if kind.is_file()
            && entry
                .path()
                .extension()
                .and_then(|value| value.to_str())
                .is_some_and(|value| value.eq_ignore_ascii_case(extension))
        {
            output.push(entry.path());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn replay_matching_uses_the_exact_map_md5_case_insensitively() {
        let map = BeatmapDocument::parse(
            b"osu file format v14\n[HitObjects]\n256,192,1000,1,0\n",
            PathBuf::from("fixture.osu"),
        )
        .unwrap();
        let library = ReplayLibrary {
            entries: vec![
                ReplayLibraryEntry {
                    path: PathBuf::from("matching.osr"),
                    beatmap_md5: map.md5.to_uppercase(),
                    player_name: "Matching".into(),
                    game_version: 20261226,
                    total_score: 0,
                    greatest_combo: 0,
                    mods: 0,
                    timestamp_ticks: 0,
                },
                ReplayLibraryEntry {
                    path: PathBuf::from("other.osr"),
                    beatmap_md5: "00000000000000000000000000000000".into(),
                    player_name: "Other".into(),
                    game_version: 20261226,
                    total_score: 0,
                    greatest_combo: 0,
                    mods: 0,
                    timestamp_ticks: 0,
                },
            ],
            errors: Vec::new(),
        };
        let matches = matching_replays(&map, &library);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].player_name, "Matching");
    }

    #[test]
    fn osz_rejects_path_traversal() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("unsafe.osz");
        let file = File::create(&path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        writer
            .start_file("../outside.osu", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"osu file format v14\n").unwrap();
        writer.finish().unwrap();
        let error = import_beatmap_source(&path, &directory.path().join("cache")).unwrap_err();
        assert!(matches!(error, LibraryError::UnsafePath(_)));
        assert!(!directory.path().join("outside.osu").exists());
    }

    #[test]
    fn valid_osz_uses_content_addressed_cache() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("map.osz");
        let file = File::create(&path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        writer
            .start_file(
                "set/difficulty.osu",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
        writer.write_all(b"osu file format v14\n[Metadata]\nTitle:Archive fixture\n[HitObjects]\n256,192,1000,1,0\n").unwrap();
        writer.finish().unwrap();
        let cache = directory.path().join("cache");
        let first = import_beatmap_source(&path, &cache).unwrap();
        let second = import_beatmap_source(&path, &cache).unwrap();
        assert_eq!(first.root, second.root);
        assert_eq!(first.maps[0].metadata.title, "Archive fixture");
        assert!(first.root.join(".complete").is_file());
    }
}
