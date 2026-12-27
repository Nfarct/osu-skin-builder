use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use thiserror::Error;
use zip::ZipArchive;

use crate::core::{
    ini::SkinIni,
    model::{AssetKind, ImportedSkin, SkinFile},
};

const MAX_ARCHIVE_SIZE: u64 = 2 * 1024 * 1024 * 1024;
const MAX_FILE_SIZE: u64 = 256 * 1024 * 1024;
const MAX_ARCHIVE_FILES: usize = 30_000;

#[derive(Debug, Error)]
pub enum ImportError {
    #[error("Путь не существует: {0}")]
    NotFound(PathBuf),
    #[error("Поддерживаются только файлы .osk, .zip и папки")]
    UnsupportedFormat,
    #[error("Ошибка файловой системы: {0}")]
    Io(#[from] io::Error),
    #[error("Повреждённый или неподдерживаемый ZIP-архив: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("Архив содержит небезопасный путь: {0}")]
    UnsafePath(String),
    #[error("Архив содержит символическую ссылку: {0}")]
    Symlink(String),
    #[error("Архив слишком большой или содержит слишком много файлов")]
    ArchiveLimit,
    #[error("В выбранном скине не найдены текстуры, звуки или skin.ini")]
    EmptySkin,
}

pub fn import_path(path: &Path, id: u64) -> Result<ImportedSkin, ImportError> {
    if !path.exists() {
        return Err(ImportError::NotFound(path.to_path_buf()));
    }
    if path.is_dir() {
        return index_skin(path, path, id);
    }
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if extension != "osk" && extension != "zip" {
        return Err(ImportError::UnsupportedFormat);
    }

    let extraction_root = unique_extraction_directory();
    fs::create_dir_all(&extraction_root)?;
    let result = extract_archive(path, &extraction_root)
        .and_then(|()| index_skin(path, &extraction_root, id));
    if result.is_err() {
        let _ = fs::remove_dir_all(&extraction_root);
    }
    result
}

fn unique_extraction_directory() -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    std::env::temp_dir()
        .join("osu-skin-builder")
        .join(format!("{}-{nonce}", std::process::id()))
}

fn extract_archive(archive_path: &Path, destination: &Path) -> Result<(), ImportError> {
    let file = File::open(archive_path)?;
    let mut archive = ZipArchive::new(file)?;
    if archive.len() > MAX_ARCHIVE_FILES {
        return Err(ImportError::ArchiveLimit);
    }
    let mut total_size = 0_u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let raw_name = entry.name().to_owned();
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err(ImportError::Symlink(raw_name));
        }
        let safe_name = raw_name.replace('\\', "/");
        if Path::new(&safe_name).components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        }) {
            return Err(ImportError::UnsafePath(raw_name));
        }
        let Some(relative_path) = entry.enclosed_name() else {
            return Err(ImportError::UnsafePath(raw_name));
        };
        total_size = total_size.saturating_add(entry.size());
        if total_size > MAX_ARCHIVE_SIZE || entry.size() > MAX_FILE_SIZE {
            return Err(ImportError::ArchiveLimit);
        }
        if entry.is_dir() {
            fs::create_dir_all(destination.join(relative_path))?;
            continue;
        }
        let output_path = destination.join(relative_path);
        if let Some(parent) = output_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut output = File::create(output_path)?;
        let mut limited = (&mut entry).take(MAX_FILE_SIZE + 1);
        let written = io::copy(&mut limited, &mut output)?;
        if written > MAX_FILE_SIZE {
            return Err(ImportError::ArchiveLimit);
        }
    }
    Ok(())
}

fn index_skin(origin: &Path, initial_root: &Path, id: u64) -> Result<ImportedSkin, ImportError> {
    let root = find_skin_root(initial_root)?;
    let mut paths = Vec::new();
    collect_files(&root, &mut paths)?;
    paths.sort();

    let mut files = Vec::new();
    let mut warnings = Vec::new();
    for path in paths {
        let metadata = fs::metadata(&path)?;
        let relative_path = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        files.push(describe_file(&relative_path, &file_name, metadata.len()));
    }

    let ini_path = files
        .iter()
        .find(|file| file.file_name.eq_ignore_ascii_case("skin.ini"))
        .map(|file| root.join(&file.relative_path));
    let ini = match ini_path {
        Some(path) => {
            let bytes = fs::read(path)?;
            Some(SkinIni::parse(&String::from_utf8_lossy(&bytes)))
        }
        None => None,
    };
    if ini.is_none()
        && !files
            .iter()
            .any(|file| matches!(file.kind, AssetKind::Image | AssetKind::Audio))
    {
        return Err(ImportError::EmptySkin);
    }

    let fallback_name = root
        .file_name()
        .or_else(|| origin.file_stem())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| format!("Скин {id}"));
    let name = ini
        .as_ref()
        .and_then(|ini| ini.name.clone())
        .unwrap_or(fallback_name);
    let author = ini.as_ref().and_then(|ini| ini.author.clone());

    let mut seen = std::collections::BTreeMap::<String, String>::new();
    for file in &files {
        let key = file.file_name.to_lowercase();
        if let Some(previous) = seen.insert(key, file.relative_path.clone()) {
            let warning = format!(
                "Одинаковые имена в разных папках: {previous} и {}; используются оба пути только при явном совпадении",
                file.relative_path
            );
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
    }

    Ok(ImportedSkin {
        id,
        generation: id,
        name,
        author,
        origin: origin.to_path_buf(),
        root: root.to_path_buf(),
        files,
        ini,
        warnings,
    })
}

fn find_skin_root(initial_root: &Path) -> Result<PathBuf, ImportError> {
    let mut directories = vec![initial_root.to_path_buf()];
    let mut ini_directories = Vec::new();
    while let Some(directory) = directories.pop() {
        let mut entries: Vec<_> = fs::read_dir(&directory)?.collect::<Result<_, _>>()?;
        entries.sort_by_key(|entry| entry.path());
        for entry in entries {
            let file_type = entry.file_type()?;
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                directories.push(entry.path());
            } else if file_type.is_file()
                && entry
                    .file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case("skin.ini")
            {
                ini_directories.push(directory.clone());
            }
        }
    }
    ini_directories.sort_by_key(|path| path.components().count());
    if let Some(directory) = ini_directories.into_iter().next() {
        return Ok(directory);
    }

    let entries: Vec<_> = fs::read_dir(initial_root)?.collect::<Result<_, _>>()?;
    let directories: Vec<PathBuf> = entries
        .iter()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect();
    let has_files = entries
        .iter()
        .any(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()));
    if !has_files && directories.len() == 1 {
        Ok(directories[0].clone())
    } else {
        Ok(initial_root.to_path_buf())
    }
}

fn collect_files(directory: &Path, output: &mut Vec<PathBuf>) -> Result<(), ImportError> {
    let mut entries: Vec<_> = fs::read_dir(directory)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|entry| entry.path());
    for entry in entries {
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            collect_files(&entry.path(), output)?;
        } else if file_type.is_file() {
            output.push(entry.path());
        }
    }
    Ok(())
}

pub fn describe_file(relative_path: &str, file_name: &str, byte_len: u64) -> SkinFile {
    let extension = Path::new(file_name)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let kind = match extension.as_str() {
        "png" | "jpg" | "jpeg" => AssetKind::Image,
        "wav" | "ogg" | "mp3" => AssetKind::Audio,
        "ini" if file_name.eq_ignore_ascii_case("skin.ini") => AssetKind::Ini,
        _ => AssetKind::Other,
    };
    let mut stem = Path::new(file_name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_owned();
    let is_hd = stem.to_ascii_lowercase().ends_with("@2x");
    if is_hd {
        stem.truncate(stem.len() - 3);
    }

    let exact_known_name = crate::core::registry::REGISTRY
        .iter()
        .any(|element| element.match_name.eq_ignore_ascii_case(&stem));
    let mut animation_base = stem.clone();
    let mut frame_index = None;
    if !exact_known_name {
        let digit_count = stem.chars().rev().take_while(char::is_ascii_digit).count();
        if digit_count > 0 {
            let split = stem.len() - digit_count;
            let (base, digits) = stem.split_at(split);
            if let Ok(index) = digits.parse::<u32>() {
                animation_base = base
                    .strip_suffix('-')
                    .or_else(|| base.strip_suffix('_'))
                    .unwrap_or(base)
                    .to_owned();
                frame_index = Some(index);
            }
        }
    }

    SkinFile {
        relative_path: relative_path.to_owned(),
        file_name: file_name.to_owned(),
        extension,
        byte_len,
        kind,
        is_hd,
        animation_base: Some(animation_base),
        frame_index,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_hd_and_animation_case_insensitively() {
        let file = describe_file("FollowPoint-12@2x.PNG", "FollowPoint-12@2x.PNG", 42);
        assert!(file.is_hd);
        assert_eq!(file.animation_base.as_deref(), Some("FollowPoint"));
        assert_eq!(file.frame_index, Some(12));
        assert_eq!(file.kind, AssetKind::Image);
    }

    #[test]
    fn does_not_treat_static_trailing_digits_as_frames() {
        for name in ["hit300.png", "mania-key1.png", "selection-mod-key4@2x.png"] {
            let file = describe_file(name, name, 1);
            assert_eq!(file.frame_index, None, "{name}");
        }
    }

    #[test]
    fn detects_digits_without_separator() {
        let file = describe_file("sliderb7.png", "sliderb7.png", 1);
        assert_eq!(file.animation_base.as_deref(), Some("sliderb"));
        assert_eq!(file.frame_index, Some(7));
    }
}
