use std::{fs, io, path::Path};

use serde_json::Error as JsonError;
use thiserror::Error;

use crate::core::model::{PROJECT_FORMAT_VERSION, Project};

#[derive(Debug, Error)]
pub enum ProjectError {
    #[error("Не удалось прочитать или записать проект: {0}")]
    Io(#[from] io::Error),
    #[error("Некорректный JSON проекта: {0}")]
    Json(#[from] JsonError),
    #[error("Версия проекта {0} не поддерживается")]
    UnsupportedVersion(u32),
}

pub fn save_project(project: &Project, path: &Path) -> Result<(), ProjectError> {
    let data = serde_json::to_vec_pretty(project)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, data)?;
    Ok(())
}

pub fn load_project(path: &Path) -> Result<Project, ProjectError> {
    let data = fs::read(path)?;
    let mut project: Project = serde_json::from_slice(&data)?;
    if project.format_version != PROJECT_FORMAT_VERSION {
        return Err(ProjectError::UnsupportedVersion(project.format_version));
    }
    project.selections.retain(|element_id, source_id| {
        crate::core::registry::element_by_id(element_id).is_some()
            && project.sources.iter().any(|source| source.id == *source_id)
    });
    for source in &mut project.sources {
        if !source.root.is_dir() {
            source.warnings.push(format!(
                "Папка ресурсов недоступна: {}. Откройте исходный скин заново перед экспортом.",
                source.root.display()
            ));
        }
    }
    Ok(project)
}
