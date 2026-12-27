use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Read},
    path::{Component, Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use zip::{ZipWriter, write::SimpleFileOptions};

use crate::core::{
    ini::build_merged_ini,
    model::Project,
    registry::{self, ElementKind},
};

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("Экспорт остановлен:\n{0}")]
    Validation(String),
    #[error("Ошибка файловой системы: {0}")]
    Io(#[from] io::Error),
    #[error("Не удалось создать .osk: {0}")]
    Zip(#[from] zip::result::ZipError),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExportReport {
    pub file_count: usize,
    pub warnings: Vec<String>,
    pub skipped: Vec<String>,
    pub unselected_count: usize,
}

#[derive(Debug, Default)]
pub struct ExportValidation {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub skipped: Vec<String>,
    pub unselected_count: usize,
}

pub fn validate_export(project: &Project, include_credits: bool) -> ExportValidation {
    let mut validation = ExportValidation::default();
    let mut output_names = BTreeMap::<String, String>::new();
    let mut exportable_file_count = 0_usize;

    if project.result_name.trim().is_empty() {
        validation
            .errors
            .push("Введите название готового скина.".into());
    }
    if project.sources.is_empty() {
        validation
            .errors
            .push("Добавьте хотя бы один исходный скин.".into());
    }
    if project.selections.is_empty() {
        validation
            .errors
            .push("Выберите хотя бы один элемент для экспорта.".into());
    }

    for element in registry::REGISTRY {
        let Some(source_id) = project.selections.get(element.id).copied() else {
            validation.unselected_count += 1;
            continue;
        };
        let Some(source) = project.source(source_id) else {
            validation.errors.push(format!(
                "{}: источник {} больше не существует.",
                element.label, source_id
            ));
            continue;
        };
        if !source.root.is_dir() {
            validation.errors.push(format!(
                "{}: папка источника «{}» недоступна ({}).",
                element.label,
                source.name,
                source.root.display()
            ));
            continue;
        }
        let assets = registry::resolve(source, element);
        if !assets.available {
            validation.skipped.push(format!(
                "{}: в источнике «{}» элемент отсутствует.",
                element.label, source.name
            ));
            continue;
        }
        if !assets.complete {
            validation.warnings.push(format!(
                "{}: набор в «{}» неполный; будут экспортированы только найденные файлы.",
                element.label, source.name
            ));
        }
        if matches!(
            element.kind,
            ElementKind::IniGeneral | ElementKind::IniColours | ElementKind::IniHitCircle
        ) {
            continue;
        }
        for file in assets.files {
            if !is_safe_relative_path(Path::new(&file.relative_path)) {
                validation.errors.push(format!(
                    "{}: небезопасный относительный путь {}.",
                    element.label, file.relative_path
                ));
                continue;
            }
            let absolute_path = source.file_path(file);
            if !absolute_path.is_file() {
                validation.skipped.push(format!(
                    "{}: файл отсутствует: {}.",
                    element.label, file.relative_path
                ));
                continue;
            }
            let output_name = file.file_name.clone();
            if !is_safe_file_name(Path::new(&output_name)) {
                validation.errors.push(format!(
                    "{}: некорректное имя файла для архива: {}.",
                    element.label, output_name
                ));
                continue;
            }
            let key = output_name.to_lowercase();
            if let Some(previous) = output_names.insert(key, element.label.to_owned()) {
                validation.errors.push(format!(
                    "Конфликт имён «{}»: элементы {} и {}.",
                    output_name, previous, element.label
                ));
                continue;
            }
            exportable_file_count += 1;
        }
    }

    let has_ini_selection = [
        registry::INI_GENERAL,
        registry::INI_COLOURS,
        registry::INI_HIT_CIRCLE,
    ]
    .iter()
    .any(|id| project.selections.contains_key(*id));
    if has_ini_selection && !project.selections.contains_key(registry::INI_GENERAL) {
        validation.warnings.push(
            "Основной skin.ini не выбран: будет создан минимальный файл с выбранными настройками."
                .into(),
        );
    }
    if include_credits {
        output_names.insert("credits.txt".into(), "credits.txt".into());
    }
    if exportable_file_count == 0 && build_merged_ini(project).is_none() {
        validation.errors.push(
            "Нет доступных элементов для экспорта. Проверьте источники и выбранные файлы.".into(),
        );
    }
    validation
}

pub fn export_skin(
    project: &Project,
    output_path: &Path,
    include_credits: bool,
) -> Result<ExportReport, ExportError> {
    let validation = validate_export(project, include_credits);
    if !validation.errors.is_empty() {
        return Err(ExportError::Validation(validation.errors.join("\n")));
    }
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let temporary_path = temporary_output_path(output_path);
    let result = write_archive(project, &temporary_path, include_credits);
    let mut report = match result {
        Ok(report) => report,
        Err(error) => {
            let _ = fs::remove_file(&temporary_path);
            return Err(error);
        }
    };
    report.warnings = validation.warnings;
    report.skipped = validation.skipped;
    report.unselected_count = validation.unselected_count;

    if output_path.exists() {
        fs::remove_file(output_path)?;
    }
    fs::rename(&temporary_path, output_path)?;
    Ok(report)
}

fn write_archive(
    project: &Project,
    output_path: &Path,
    include_credits: bool,
) -> Result<ExportReport, ExportError> {
    let output = File::create(output_path)?;
    let mut archive = ZipWriter::new(output);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut file_count = 0;

    for element in registry::REGISTRY {
        let Some(source_id) = project.selections.get(element.id).copied() else {
            continue;
        };
        if matches!(
            element.kind,
            ElementKind::IniGeneral | ElementKind::IniColours | ElementKind::IniHitCircle
        ) {
            continue;
        }
        let Some(source) = project.source(source_id) else {
            continue;
        };
        let assets = registry::resolve(source, element);
        for file in assets.files {
            let path = source.file_path(file);
            if !path.is_file() {
                continue;
            }
            archive.start_file(&file.file_name, options)?;
            let mut input = File::open(path)?;
            let mut buffer = [0_u8; 64 * 1024];
            loop {
                let read = input.read(&mut buffer)?;
                if read == 0 {
                    break;
                }
                std::io::Write::write_all(&mut archive, &buffer[..read])?;
            }
            file_count += 1;
        }
    }

    if let Some(ini) = build_merged_ini(project) {
        archive.start_file("skin.ini", options)?;
        std::io::Write::write_all(&mut archive, ini.as_bytes())?;
        file_count += 1;
    }
    if include_credits {
        archive.start_file("credits.txt", options)?;
        std::io::Write::write_all(&mut archive, credits(project).as_bytes())?;
        file_count += 1;
    }
    archive.finish()?;
    Ok(ExportReport {
        file_count,
        ..Default::default()
    })
}

fn temporary_output_path(output_path: &Path) -> PathBuf {
    let mut name = output_path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    output_path.with_file_name(name)
}

fn is_safe_relative_path(path: &Path) -> bool {
    !path.is_absolute()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_) | Component::CurDir))
}

fn is_safe_file_name(path: &Path) -> bool {
    let mut components = path.components();
    matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
}

fn credits(project: &Project) -> String {
    let contributing: BTreeSet<u64> = project.selections.values().copied().collect();
    let mut output = format!("{}\nСобрано в osu! Skin Builder.\n\n", project.result_name);
    for source in project
        .sources
        .iter()
        .filter(|source| contributing.contains(&source.id))
    {
        output.push_str(&source.name);
        if let Some(author) = source.author.as_deref() {
            output.push_str(" — ");
            output.push_str(author);
        }
        output.push('\n');
        output.push_str("Источник: ");
        output.push_str(&source.origin.to_string_lossy());
        output.push_str("\n\n");
    }
    output
}
