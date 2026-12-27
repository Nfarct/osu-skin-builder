use std::{collections::BTreeMap, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::ini::SkinIni;

pub const PROJECT_FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Category {
    Gameplay,
    Spinner,
    Cursor,
    Hitsounds,
    Menu,
    SongSelect,
    Results,
    PauseFail,
    Mods,
    Numbers,
    Taiko,
    Catch,
    Mania,
    SkinIni,
}

impl Category {
    pub const ALL: [Category; 14] = [
        Self::Gameplay,
        Self::Spinner,
        Self::Cursor,
        Self::Hitsounds,
        Self::Menu,
        Self::SongSelect,
        Self::Results,
        Self::PauseFail,
        Self::Mods,
        Self::Numbers,
        Self::Taiko,
        Self::Catch,
        Self::Mania,
        Self::SkinIni,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Gameplay => "Gameplay",
            Self::Spinner => "Spinner",
            Self::Cursor => "Курсор",
            Self::Hitsounds => "Хитсаунды",
            Self::Menu => "Меню",
            Self::SongSelect => "Выбор песни",
            Self::Results => "Результаты",
            Self::PauseFail => "Пауза и провал",
            Self::Mods => "Моды",
            Self::Numbers => "Цифры и шрифты",
            Self::Taiko => "Taiko",
            Self::Catch => "Catch",
            Self::Mania => "Mania",
            Self::SkinIni => "skin.ini",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PreviewTab {
    Gameplay,
    Spinner,
    SongSelect,
    Results,
    PauseFail,
    Mods,
}

impl PreviewTab {
    pub const ALL: [PreviewTab; 6] = [
        Self::Gameplay,
        Self::Spinner,
        Self::SongSelect,
        Self::Results,
        Self::PauseFail,
        Self::Mods,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Gameplay => "Gameplay",
            Self::Spinner => "Spinner",
            Self::SongSelect => "Выбор песни",
            Self::Results => "Результаты",
            Self::PauseFail => "Пауза и провал",
            Self::Mods => "Моды",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackgroundMode {
    Dark,
    Medium,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PreviewSettings {
    pub background: BackgroundMode,
    pub custom_background: Option<PathBuf>,
    pub circle_size: f32,
    pub background_dim: f32,
    pub show_approach: bool,
    pub show_slider: bool,
    pub show_hud: bool,
    pub playback_speed: f32,
}

impl Default for PreviewSettings {
    fn default() -> Self {
        Self {
            background: BackgroundMode::Dark,
            custom_background: None,
            circle_size: 4.0,
            background_dim: 0.65,
            show_approach: true,
            show_slider: true,
            show_hud: true,
            playback_speed: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssetKind {
    Image,
    Audio,
    Ini,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkinFile {
    pub relative_path: String,
    pub file_name: String,
    pub extension: String,
    pub byte_len: u64,
    pub kind: AssetKind,
    pub is_hd: bool,
    pub animation_base: Option<String>,
    pub frame_index: Option<u32>,
}

impl SkinFile {
    pub fn is_image(&self) -> bool {
        self.kind == AssetKind::Image
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedSkin {
    pub id: u64,
    #[serde(default)]
    pub generation: u64,
    pub name: String,
    pub author: Option<String>,
    pub origin: PathBuf,
    pub root: PathBuf,
    pub files: Vec<SkinFile>,
    pub ini: Option<SkinIni>,
    pub warnings: Vec<String>,
}

impl ImportedSkin {
    pub fn file_path(&self, file: &SkinFile) -> PathBuf {
        self.root.join(&file.relative_path)
    }

    pub fn display_author(&self) -> &str {
        self.author.as_deref().unwrap_or("Автор не указан")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub format_version: u32,
    pub result_name: String,
    pub sources: Vec<ImportedSkin>,
    pub selections: BTreeMap<String, u64>,
    pub preview: PreviewSettings,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            format_version: PROJECT_FORMAT_VERSION,
            result_name: "My mixed skin".to_owned(),
            sources: Vec::new(),
            selections: BTreeMap::new(),
            preview: PreviewSettings::default(),
        }
    }
}

impl Project {
    pub fn next_source_id(&self) -> u64 {
        self.sources
            .iter()
            .map(|source| source.id)
            .max()
            .unwrap_or(0)
            + 1
    }

    pub fn source(&self, id: u64) -> Option<&ImportedSkin> {
        self.sources.iter().find(|source| source.id == id)
    }

    pub fn selected_source(&self, element_id: &str) -> Option<&ImportedSkin> {
        self.selections
            .get(element_id)
            .and_then(|id| self.source(*id))
    }

    pub fn select(&mut self, element_id: impl Into<String>, source_id: Option<u64>) {
        let element_id = element_id.into();
        match source_id {
            Some(source_id) => {
                self.selections.insert(element_id, source_id);
            }
            None => {
                self.selections.remove(&element_id);
            }
        }
    }

    pub fn selected_count(&self) -> usize {
        self.selections.len()
    }
}
