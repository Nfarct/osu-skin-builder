use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Read},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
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
    /// Стабильный идентификатор записи (MD5 нормализованного пути к файлу).
    pub id: String,
    pub path: PathBuf,
    /// Отображаемое имя: пользовательское переименование или имя файла без расширения.
    pub display_name: String,
    pub beatmap_md5: String,
    pub player_name: String,
    pub game_version: u32,
    pub game_mode: u8,
    pub total_score: u32,
    pub greatest_combo: u16,
    pub mods: u32,
    pub timestamp_ticks: i64,
    /// Файл найден на диске на момент сканирования.
    pub available: bool,
    pub favorite: bool,
}

/// Сохраняемые пользовательские пометки библиотеки реплеев.
/// Не содержит самих реплеев и не трогает файлы на диске.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReplayLibraryPrefs {
    pub favorites: BTreeSet<String>,
    pub custom_names: BTreeMap<String, String>,
    /// Записи, скрытые из библиотеки («удалить из библиотеки» без удаления файла).
    pub hidden: BTreeSet<String>,
    /// Ручные привязки: id записи → сохранённый путь (если файл переехал).
    pub relocated: BTreeMap<String, String>,
}

#[derive(Debug, Default)]
pub struct ReplayLibrary {
    pub entries: Vec<ReplayLibraryEntry>,
    pub errors: Vec<String>,
    pub directory: Option<PathBuf>,
}

impl ReplayLibrary {
    /// Поиск по имени, игроку, имени файла и MD5 карты (без учёта регистра).
    pub fn search<'a>(&'a self, query: &str) -> Vec<&'a ReplayLibraryEntry> {
        let query = query.trim().to_lowercase();
        self.entries
            .iter()
            .filter(|entry| {
                query.is_empty()
                    || entry.display_name.to_lowercase().contains(&query)
                    || entry.player_name.to_lowercase().contains(&query)
                    || entry.beatmap_md5.to_lowercase().contains(&query)
                    || entry
                        .path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.to_lowercase().contains(&query))
            })
            .collect()
    }

    /// Делит записи на подходящие к текущей карте (точный MD5, osu!standard)
    /// и все остальные.
    pub fn groups_for_map<'a>(&'a self, map: &BeatmapDocument) -> ReplayGroups<'a> {
        let mut groups = ReplayGroups::default();
        for entry in &self.entries {
            if entry.game_mode == 0 && entry.beatmap_md5.eq_ignore_ascii_case(&map.md5) {
                groups.matching.push(entry);
            } else {
                groups.others.push(entry);
            }
        }
        groups
    }

    pub fn entry(&self, id: &str) -> Option<&ReplayLibraryEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    pub fn entry_mut(&mut self, id: &str) -> Option<&mut ReplayLibraryEntry> {
        self.entries.iter_mut().find(|entry| entry.id == id)
    }

    pub fn apply_prefs(&mut self, prefs: &ReplayLibraryPrefs) {
        for entry in &mut self.entries {
            if let Some(path) = prefs.relocated.get(&entry.id) {
                let relocated = PathBuf::from(path);
                if relocated.is_file() {
                    entry.path = relocated;
                    entry.available = true;
                }
            }
            entry.available = entry.path.is_file();
            entry.favorite = prefs.favorites.contains(&entry.id);
            if let Some(name) = prefs.custom_names.get(&entry.id) {
                let name = name.trim();
                if !name.is_empty() {
                    entry.display_name = name.to_owned();
                }
            }
        }
        self.entries.retain(|entry| !prefs.hidden.contains(&entry.id));
    }

    /// Записывает текущие имена/избранное/скрытые записи обратно в prefs.
    pub fn store_prefs(&self, prefs: &mut ReplayLibraryPrefs) {
        for entry in &self.entries {
            if entry.favorite {
                prefs.favorites.insert(entry.id.clone());
            } else {
                prefs.favorites.remove(&entry.id);
            }
        }
    }
}

#[derive(Debug, Default)]
pub struct ReplayGroups<'a> {
    pub matching: Vec<&'a ReplayLibraryEntry>,
    pub others: Vec<&'a ReplayLibraryEntry>,
}

pub fn replay_entry_id(path: &Path) -> String {
    let normalized = path.to_string_lossy().replace('/', "\\").to_lowercase();
    format!("{:x}", md5::compute(normalized.as_bytes()))
}

pub fn load_replay_prefs(path: &Path) -> ReplayLibraryPrefs {
    let Ok(bytes) = fs::read(path) else {
        return ReplayLibraryPrefs::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

pub fn save_replay_prefs(path: &Path, prefs: &ReplayLibraryPrefs) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(prefs)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&temporary, bytes)?;
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(())
}

impl ReplayLibraryEntry {
    pub fn load(path: &Path) -> Result<Self, ReplayError> {
        let replay = ReplayTrack::load(path)?;
        Ok(Self::from_track(path, &replay))
    }

    pub fn from_track(path: &Path, replay: &ReplayTrack) -> Self {
        let fallback_name = path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("Реплей")
            .to_owned();
        Self {
            id: replay_entry_id(path),
            path: path.to_path_buf(),
            display_name: fallback_name,
            beatmap_md5: replay.metadata.beatmap_md5.clone(),
            player_name: replay.metadata.player_name.clone(),
            game_version: replay.metadata.game_version,
            game_mode: replay.metadata.game_mode,
            total_score: replay.metadata.total_score,
            greatest_combo: replay.metadata.greatest_combo,
            mods: replay.metadata.mods,
            timestamp_ticks: replay.metadata.timestamp_ticks,
            available: path.is_file(),
            favorite: false,
        }
    }
}

pub fn scan_replay_library(directory: &Path) -> ReplayLibrary {
    let mut library = ReplayLibrary {
        directory: Some(directory.to_path_buf()),
        ..Default::default()
    };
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
    // Дубликаты путей (например, после переименования) не нужны.
    let mut seen = BTreeSet::new();
    library.entries.retain(|entry| seen.insert(entry.id.clone()));
    library
}

pub fn matching_replays<'a>(
    map: &BeatmapDocument,
    library: &'a ReplayLibrary,
) -> Vec<&'a ReplayLibraryEntry> {
    library
        .entries
        .iter()
        .filter(|entry| {
            entry.game_mode == 0 && entry.beatmap_md5.eq_ignore_ascii_case(&map.md5)
        })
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

    fn entry(path: &str, md5: &str, player: &str, mode: u8, available: bool) -> ReplayLibraryEntry {
        let path = PathBuf::from(path);
        ReplayLibraryEntry {
            id: replay_entry_id(&path),
            path,
            display_name: format!("{player} replay"),
            beatmap_md5: md5.into(),
            player_name: player.into(),
            game_version: 20261226,
            game_mode: mode,
            total_score: 0,
            greatest_combo: 0,
            mods: 0,
            timestamp_ticks: 0,
            available,
            favorite: false,
        }
    }

    #[test]
    fn replay_matching_uses_the_exact_map_md5_case_insensitively() {
        let map = BeatmapDocument::parse(
            b"osu file format v14\n[HitObjects]\n256,192,1000,1,0\n",
            PathBuf::from("fixture.osu"),
        )
        .unwrap();
        let library = ReplayLibrary {
            entries: vec![
                entry("matching.osr", &map.md5.to_uppercase(), "Matching", 0, true),
                entry(
                    "other.osr",
                    "00000000000000000000000000000000",
                    "Other",
                    0,
                    true,
                ),
                entry("mania.osr", &map.md5, "Mania", 3, true),
            ],
            errors: Vec::new(),
            directory: None,
        };
        let matches = matching_replays(&map, &library);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].player_name, "Matching");

        let groups = library.groups_for_map(&map);
        assert_eq!(groups.matching.len(), 1);
        assert_eq!(groups.others.len(), 2, "другая карта и нестандартный режим");
        assert_eq!(library.search("matching").len(), 1);
        assert_eq!(library.search("other").len(), 1);
        assert_eq!(library.search("000000").len(), 1);
        assert_eq!(library.search("").len(), 3);
    }

    #[test]
    fn prefs_persist_favorites_renames_hidden_and_relocated_entries() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("replay.osr");
        fs::write(&file, b"placeholder").unwrap();
        let mut library = ReplayLibrary {
            entries: vec![entry(
                file.to_str().unwrap(),
                "abc",
                "Player",
                0,
                true,
            )],
            errors: Vec::new(),
            directory: Some(directory.path().to_path_buf()),
        };
        let id = library.entries[0].id.clone();
        let mut prefs = ReplayLibraryPrefs::default();
        prefs.favorites.insert(id.clone());
        prefs.custom_names.insert(id.clone(), "Мой лучший ран".into());

        let prefs_path = directory.path().join("cache/replay-library.json");
        save_replay_prefs(&prefs_path, &prefs).unwrap();
        let loaded = load_replay_prefs(&prefs_path);
        assert_eq!(loaded, prefs);

        library.apply_prefs(&loaded);
        assert!(library.entries[0].favorite);
        assert_eq!(library.entries[0].display_name, "Мой лучший ран");
        assert!(library.entries[0].available);

        // Перемещённый файл подхватывается по сохранённому пути.
        let moved = directory.path().join("moved.osr");
        fs::rename(&file, &moved).unwrap();
        let mut relocated = ReplayLibraryPrefs::default();
        relocated
            .relocated
            .insert(id.clone(), moved.to_string_lossy().into_owned());
        library.apply_prefs(&relocated);
        assert_eq!(library.entries[0].path, moved);
        assert!(library.entries[0].available);

        // Скрытие убирает запись из библиотеки, не удаляя файл с диска.
        fs::remove_file(&moved).unwrap();
        fs::write(&moved, b"still here").unwrap();
        let mut hidden = ReplayLibraryPrefs::default();
        hidden.hidden.insert(id);
        library.apply_prefs(&hidden);
        assert!(library.entries.is_empty());
        assert!(moved.is_file());
    }

    #[test]
    fn missing_source_is_marked_unavailable() {
        let mut library = scan_replay_library(Path::new("Z:/definitely/not/here"));
        assert!(library.entries.is_empty());
        assert_eq!(library.errors.len(), 1);
        let entry = entry("gone.osr", "abc", "Player", 0, false);
        assert!(!entry.available);
        library.entries.push(entry);
        let mut prefs = ReplayLibraryPrefs::default();
        let id = library.entries[0].id.clone();
        prefs.custom_names.insert(id, "Переименованный".into());
        library.apply_prefs(&prefs);
        assert!(!library.entries[0].available, "файла нет — источник не найден");
        assert_eq!(library.entries[0].display_name, "Переименованный");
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
