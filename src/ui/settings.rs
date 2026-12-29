use std::{
    fs, io,
    path::{Path, PathBuf},
};

use osu_skin_builder::core::{model::PreviewSettings, osu_install};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    pub interface_scale: f32,
    pub reduced_motion: bool,
    pub show_intro: bool,
    pub decorative_effects: bool,
    pub preview_volume: f32,
    pub osu_install_path: Option<PathBuf>,
    pub preview: PreviewSettings,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            interface_scale: 1.0,
            reduced_motion: false,
            show_intro: true,
            decorative_effects: true,
            preview_volume: 0.35,
            osu_install_path: osu_install::resolve_root(None),
            preview: PreviewSettings::default(),
        }
    }
}

#[derive(Debug, Error)]
pub enum SettingsError {
    #[error("Не удалось прочитать или записать настройки: {0}")]
    Io(#[from] io::Error),
    #[error("Некорректный JSON настроек: {0}")]
    Json(#[from] serde_json::Error),
}

impl UiSettings {
    pub fn path() -> PathBuf {
        #[cfg(debug_assertions)]
        if let Some(path) = std::env::var_os("OSB_SETTINGS_PATH") {
            return PathBuf::from(path);
        }
        let root = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
            .unwrap_or_else(std::env::temp_dir);
        root.join("osu-skin-builder").join("settings.json")
    }

    pub fn load(path: &Path) -> Result<Self, SettingsError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let data = fs::read(path)?;
        let mut settings: Self = serde_json::from_slice(&data)?;
        settings.interface_scale = settings.interface_scale.clamp(0.80, 1.50);
        settings.preview_volume = if settings.preview_volume.is_finite() {
            settings.preview_volume.clamp(0.0, 1.0)
        } else {
            0.35
        };
        settings.preview.background_dim = settings.preview.background_dim.clamp(0.0, 1.0);
        settings.preview.circle_size = settings.preview.circle_size.clamp(0.0, 10.0);
        settings.preview.playback_speed = if settings.preview.playback_speed < 0.75 {
            0.5
        } else {
            1.0
        };
        settings.osu_install_path = settings.resolved_osu_install_path();
        Ok(settings)
    }

    pub fn resolved_osu_install_path(&self) -> Option<PathBuf> {
        if let Some(path) = self.osu_install_path.as_ref().filter(|path| path.is_dir()) {
            return Some(path.clone());
        }
        osu_install::resolve_root(None)
    }

    pub fn save(&self, path: &Path) -> Result<(), SettingsError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_without_project_data() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        let settings = UiSettings {
            interface_scale: 1.15,
            reduced_motion: true,
            show_intro: false,
            decorative_effects: false,
            preview_volume: 0.45,
            osu_install_path: None,
            preview: PreviewSettings {
                background_dim: 0.4,
                circle_size: 6.0,
                show_approach: false,
                ..Default::default()
            },
        };
        settings.save(&path).unwrap();
        let loaded = UiSettings::load(&path).unwrap();
        assert_eq!(loaded.interface_scale, 1.15);
        assert!(loaded.reduced_motion);
        assert!(!loaded.show_intro);
        assert!(!loaded.decorative_effects);
        assert_eq!(loaded.preview.background_dim, 0.4);
        assert_eq!(loaded.preview.circle_size, 6.0);
        assert!(!loaded.preview.show_approach);
        assert!(
            !serde_json::to_string(&loaded)
                .unwrap()
                .contains("selections")
        );
    }
}
