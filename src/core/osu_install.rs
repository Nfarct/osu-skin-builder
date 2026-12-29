//! Разрешение путей установки osu!stable (Songs, Replays, Skins) для preview и эталонов.

use std::{
    fs,
    path::{Path, PathBuf},
};

/// Кандидаты корня игры: явный путь из настроек, `E:\osu!`, `%LOCALAPPDATA%\osu!`.
pub fn candidate_roots(user_override: Option<&Path>) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(path) = user_override.filter(|p| p.is_dir()) {
        roots.push(path.to_path_buf());
    }
    let portable = PathBuf::from(r"E:\osu!");
    if portable.is_dir() && !roots.iter().any(|r| r == &portable) {
        roots.push(portable);
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        let installed = local.join("osu!");
        if installed.is_dir() && !roots.iter().any(|r| r == &installed) {
            roots.push(installed);
        }
    }
    roots
}

pub fn resolve_root(user_override: Option<&Path>) -> Option<PathBuf> {
    candidate_roots(user_override).into_iter().next()
}

/// Имя папки карт из `osu!.cfg` / пользовательского cfg (`BeatmapDirectory`, по умолчанию `Songs`).
pub fn beatmap_folder_name(install_root: &Path) -> String {
    read_cfg_value(install_root, "BeatmapDirectory").unwrap_or_else(|| "Songs".into())
}

pub fn songs_dir(install_root: &Path) -> PathBuf {
    install_root.join(beatmap_folder_name(install_root))
}

pub fn replays_dir(install_root: &Path) -> PathBuf {
    install_root.join("Replays")
}

pub fn skins_dir(install_root: &Path) -> PathBuf {
    install_root.join("Skins")
}

pub fn screenshots_dir(install_root: &Path) -> PathBuf {
    install_root.join("Screenshots")
}

pub fn skin_folder_name(install_root: &Path) -> Option<String> {
    read_cfg_value(install_root, "Skin")
}

pub fn dim_level(install_root: &Path) -> Option<f32> {
    read_cfg_value(install_root, "DimLevel")?
        .parse::<f32>()
        .ok()
        .map(|value| value.clamp(0.0, 100.0))
}

pub fn high_resolution(install_root: &Path) -> Option<bool> {
    parse_cfg_flag(&read_cfg_value(install_root, "HighResolution")?)
}

pub fn snaking_sliders(install_root: &Path) -> Option<bool> {
    parse_cfg_flag(&read_cfg_value(install_root, "SnakingSliders")?)
}

fn parse_cfg_flag(value: &str) -> Option<bool> {
    match value.trim() {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

/// Относительный путь из reference_cases (`Songs\...`) раскрывается от корня osu!.
pub fn resolve_under_install(install_root: &Path, raw: &Path) -> PathBuf {
    if raw.is_absolute() {
        return raw.to_path_buf();
    }
    let text = raw.to_string_lossy();
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("songs\\") || lower.starts_with("songs/") {
        return install_root.join(raw);
    }
    if lower.starts_with("replays\\") || lower.starts_with("replays/") {
        return install_root.join(raw);
    }
    songs_dir(install_root).join(raw)
}

fn read_cfg_value(install_root: &Path, key: &str) -> Option<String> {
    for name in cfg_file_names(install_root) {
        let path = install_root.join(&name);
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        if let Some(value) = parse_cfg_key(&text, key) {
            return Some(value);
        }
    }
    None
}

fn cfg_file_names(install_root: &Path) -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(entries) = fs::read_dir(install_root) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("osu!.") && name.ends_with(".cfg") && name != "osu!.cfg" {
                names.push(name);
            }
        }
    }
    names.sort();
    names.push("osu!.cfg".to_owned());
    names
}

fn parse_cfg_key(text: &str, key: &str) -> Option<String> {
    let prefix = format!("{key} =");
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        if line.len() <= prefix.len() {
            continue;
        }
        if line[..prefix.len()].eq_ignore_ascii_case(&prefix) {
            return Some(line[prefix.len()..].trim().to_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_beatmap_directory_from_cfg() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("osu!.cfg"), "BeatmapDirectory = MySongs\n").unwrap();
        assert_eq!(beatmap_folder_name(dir.path()), "MySongs");
        assert_eq!(songs_dir(dir.path()), dir.path().join("MySongs"));
    }

    #[test]
    fn resolves_relative_songs_path() {
        let root = PathBuf::from(r"E:\osu!");
        let resolved = resolve_under_install(&root, Path::new(r"Songs\1 test\test.osu"));
        assert_eq!(resolved, root.join(r"Songs\1 test\test.osu"));
    }

    #[test]
    fn player_cfg_overrides_shared_cfg_for_preview_keys() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("osu!.cfg"),
            "BeatmapDirectory = SharedSongs\nDimLevel = 10\nHighResolution = 1\n",
        )
        .unwrap();
        fs::write(
            dir.path().join("osu!.Player.cfg"),
            "BeatmapDirectory = Songs\nSkin = ExampleSkin\nDimLevel = 100\nHighResolution = 0\nSnakingSliders = 0\n",
        )
        .unwrap();
        assert_eq!(beatmap_folder_name(dir.path()), "Songs");
        assert_eq!(skin_folder_name(dir.path()).as_deref(), Some("ExampleSkin"));
        assert_eq!(dim_level(dir.path()), Some(100.0));
        assert_eq!(high_resolution(dir.path()), Some(false));
        assert_eq!(snaking_sliders(dir.path()), Some(false));
    }
}
