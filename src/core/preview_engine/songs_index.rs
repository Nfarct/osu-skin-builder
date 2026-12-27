//! Фоновый индекс карт в папке `osu! Songs` по точному MD5 `.osu`.
//!
//! Индекс нужен, чтобы для записи библиотеки реплеев найти карту, даже если
//! она ещё не открыта в предпросмотре. Индексация выполняется в отдельном
//! потоке, результат можно сохранить в JSON-кэш и переиспользовать.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

const MAX_INDEXED_FILES: usize = 100_000;
const MAX_MAP_BYTES: u64 = 8 * 1024 * 1024;
const MAX_DEPTH: usize = 8;
const MAX_REPORTED_ERRORS: usize = 50;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SongsIndex {
    pub root: PathBuf,
    /// MD5 `.osu` в нижнем регистре → путь к файлу карты.
    pub by_md5: BTreeMap<String, PathBuf>,
    /// Сколько файлов `.osu` обнаружено при обходе.
    pub scanned: usize,
    pub errors: Vec<String>,
}

impl SongsIndex {
    /// Точный поиск карты по MD5 (регистр букв не важен).
    pub fn find(&self, md5: &str) -> Option<&Path> {
        self.by_md5
            .get(&md5.to_ascii_lowercase())
            .map(PathBuf::as_path)
    }

    pub fn len(&self) -> usize {
        self.by_md5.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_md5.is_empty()
    }
}

pub fn build_songs_index(root: &Path) -> SongsIndex {
    let mut index = SongsIndex {
        root: root.to_path_buf(),
        ..Default::default()
    };
    if !root.is_dir() {
        index
            .errors
            .push(format!("Папка osu! Songs не найдена: {}", root.display()));
        return index;
    }
    let mut paths = Vec::new();
    collect_osu_files(root, 0, &mut paths, &mut index.errors);
    if paths.len() >= MAX_INDEXED_FILES {
        index.errors.push(format!(
            "Достигнут лимит индексации: {MAX_INDEXED_FILES} файлов .osu"
        ));
    }
    paths.sort();
    index.scanned = paths.len();
    for path in paths {
        match fs::metadata(&path) {
            Ok(meta) if meta.len() > MAX_MAP_BYTES => {
                record_error(
                    &mut index.errors,
                    format!(
                        "{}: файл больше {} МБ, пропущен",
                        path.display(),
                        MAX_MAP_BYTES / (1024 * 1024)
                    ),
                );
                continue;
            }
            Err(error) => {
                record_error(&mut index.errors, format!("{}: {error}", path.display()));
                continue;
            }
            Ok(_) => {}
        }
        match fs::read(&path) {
            Ok(bytes) => {
                let digest = format!("{:x}", md5::compute(&bytes));
                index.by_md5.entry(digest).or_insert(path);
            }
            Err(error) => record_error(&mut index.errors, format!("{}: {error}", path.display())),
        }
    }
    index
}

fn collect_osu_files(
    directory: &Path,
    depth: usize,
    output: &mut Vec<PathBuf>,
    errors: &mut Vec<String>,
) {
    if output.len() >= MAX_INDEXED_FILES {
        return;
    }
    if depth > MAX_DEPTH {
        record_error(
            errors,
            format!(
                "{}: превышена глубина вложенности папок",
                directory.display()
            ),
        );
        return;
    }
    let mut entries = match fs::read_dir(directory) {
        Ok(entries) => match entries.collect::<Result<Vec<_>, _>>() {
            Ok(entries) => entries,
            Err(error) => {
                record_error(errors, format!("{}: {error}", directory.display()));
                return;
            }
        },
        Err(error) => {
            record_error(errors, format!("{}: {error}", directory.display()));
            return;
        }
    };
    entries.sort_by_key(|entry| entry.path());
    for entry in entries {
        if output.len() >= MAX_INDEXED_FILES {
            return;
        }
        let kind = match entry.file_type() {
            Ok(kind) => kind,
            Err(error) => {
                record_error(errors, format!("{}: {error}", entry.path().display()));
                continue;
            }
        };
        if kind.is_symlink() {
            continue;
        }
        let path = entry.path();
        if kind.is_dir() {
            collect_osu_files(&path, depth + 1, output, errors);
        } else if kind.is_file()
            && path
                .extension()
                .and_then(|value| value.to_str())
                .is_some_and(|value| value.eq_ignore_ascii_case("osu"))
        {
            output.push(path);
        }
    }
}

fn record_error(errors: &mut Vec<String>, message: String) {
    if errors.len() < MAX_REPORTED_ERRORS {
        errors.push(message);
    }
}

pub fn load_songs_index(path: &Path) -> Option<SongsIndex> {
    let bytes = fs::read(path).ok()?;
    let index: SongsIndex = serde_json::from_slice(&bytes).ok()?;
    // Устаревший индекс от удалённой/перенесённой папки не используем.
    index.root.is_dir().then_some(index)
}

pub fn save_songs_index(path: &Path, index: &SongsIndex) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec(index)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&temporary, bytes)?;
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_finds_exact_md5_in_nested_song_folders() {
        let dir = tempfile::tempdir().unwrap();
        let songs = dir.path().join("Songs");
        let package = songs.join("12345 artist - title");
        fs::create_dir_all(&package).unwrap();
        let first = b"osu file format v14\n[Metadata]\nTitle: First\n";
        let second = b"osu file format v14\n[Metadata]\nTitle: Second\n";
        let first_path = package.join("Artist - First (Mapper) [Easy].osu");
        let second_path = songs.join("Artist - Second (Mapper) [Hard].osu");
        fs::write(&first_path, first).unwrap();
        fs::write(&second_path, second).unwrap();
        fs::write(package.join("audio.mp3"), b"not a map").unwrap();

        let index = build_songs_index(&songs);
        assert!(index.errors.is_empty(), "{:?}", index.errors);
        assert_eq!(index.scanned, 2);
        assert_eq!(index.len(), 2);
        let first_md5 = format!("{:x}", md5::compute(first));
        assert_eq!(index.find(&first_md5), Some(first_path.as_path()));
        assert_eq!(
            index.find(&first_md5.to_uppercase()),
            Some(first_path.as_path())
        );
        let second_md5 = format!("{:x}", md5::compute(second));
        assert_eq!(index.find(&second_md5), Some(second_path.as_path()));
        assert_eq!(index.find("00000000000000000000000000000000"), None);
    }

    #[test]
    fn missing_songs_folder_is_reported_without_panic() {
        let dir = tempfile::tempdir().unwrap();
        let index = build_songs_index(&dir.path().join("missing"));
        assert!(index.is_empty());
        assert_eq!(index.scanned, 0);
        assert!(index.errors[0].contains("не найдена"), "{:?}", index.errors);
    }

    #[test]
    fn index_roundtrips_through_json_cache() {
        let dir = tempfile::tempdir().unwrap();
        let songs = dir.path().join("Songs");
        fs::create_dir_all(&songs).unwrap();
        let map = songs.join("test.osu");
        let bytes = b"osu file format v14\n[Metadata]\nTitle: Cache\n";
        fs::write(&map, bytes).unwrap();
        let index = build_songs_index(&songs);
        let cache = dir.path().join("cache").join("songs-index.json");
        save_songs_index(&cache, &index).unwrap();
        let loaded = load_songs_index(&cache).expect("индекс из кэша");
        assert_eq!(loaded, index);
        assert_eq!(
            loaded.find(&format!("{:x}", md5::compute(bytes))),
            Some(map.as_path())
        );

        // Если корневая папка исчезла, кэш не считается актуальным.
        fs::remove_dir_all(&songs).unwrap();
        assert!(load_songs_index(&cache).is_none());
    }
}
