use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};

use osu_skin_builder::core::{
    ini,
    model::{Category, Project},
    registry,
};

const PREVIEW_SKIN_NAME: &str = "OSB_Preview";
static EXPORT_LOCK: Mutex<()> = Mutex::new(());

/// Экспортирует выбранные элементы текущего проекта в папку скина без упаковки в .osk,
/// чтобы `danser` мог сразу прочитать скин. Сериализован через `EXPORT_LOCK`,
/// чтобы параллельные запуски не портили общую папку `Skins/OSB_Preview`.
pub fn export_skin_to_danser(project: &Project, danser_exe: &Path) -> Result<String, String> {
    let _guard = EXPORT_LOCK
        .lock()
        .map_err(|_| "Блокировка экспорта скина для danser повреждена".to_owned())?;
    let danser_dir = danser_exe
        .parent()
        .ok_or_else(|| "Не удалось определить папку danser".to_owned())?;
    let skins_dir = danser_dir.join("Skins");
    let target_dir = skins_dir.join(PREVIEW_SKIN_NAME);
    if target_dir.exists() {
        fs::remove_dir_all(&target_dir)
            .map_err(|e| format!("Не удалось очистить папку скина danser: {e}"))?;
    }
    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("Не удалось создать папку скина danser: {e}"))?;

    for category in Category::ALL {
        for element in registry::elements_in(category) {
            let Some(source_id) = project.selections.get(element.id).copied() else {
                continue;
            };
            let Some(source) = project.source(source_id) else {
                continue;
            };
            let resolved = registry::resolve(source, element);
            for file in resolved.files {
                let src = source.file_path(file);
                let dst = target_dir.join(&file.relative_path);
                if let Some(parent) = dst.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("Ошибка создания папки {}: {e}", parent.display()))?;
                }
                fs::copy(&src, &dst).map_err(|e| {
                    format!(
                        "Не удалось скопировать {} в {}: {e}",
                        src.display(),
                        dst.display()
                    )
                })?;
            }
        }
    }

    if let Some(ini_text) = ini::build_merged_ini(project) {
        fs::write(target_dir.join("skin.ini"), ini_text)
            .map_err(|e| format!("Не удалось записать skin.ini для danser: {e}"))?;
    }

    Ok(PREVIEW_SKIN_NAME.to_owned())
}

/// Снимает точный кадр через `danser-cli -ss=...` и возвращает путь к PNG-файлу.
pub fn render_danser_screenshot(
    danser_exe: &Path,
    map_md5: Option<&str>,
    replay_path: Option<&Path>,
    time_seconds: f64,
    skin_name: &str,
) -> Result<PathBuf, String> {
    let danser_dir = danser_exe
        .parent()
        .ok_or_else(|| "Не удалось определить папку danser".to_owned())?;
    let out_name = "osb_preview_frame";
    let mut cmd = Command::new(danser_exe);
    cmd.current_dir(danser_dir)
        .arg("-noupdatecheck")
        .arg("-nodbcheck")
        .arg("-skin")
        .arg(skin_name)
        .arg("-ss")
        .arg(format!("{:.3}", time_seconds.max(0.0)))
        .arg("-out")
        .arg(out_name);

    if let Some(replay) = replay_path {
        cmd.arg("-r").arg(replay);
    } else if let Some(md5) = map_md5 {
        cmd.arg("-md5").arg(md5);
    } else {
        return Err("Сначала откройте карту (.osu/.osz) или реплей (.osr)".into());
    }

    let output = cmd
        .output()
        .map_err(|e| format!("Не удалось запустить danser-cli: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let combined = if stderr.trim().is_empty() {
            stdout.trim()
        } else {
            stderr.trim()
        };
        return Err(explain_danser_failure(&format!(
            "danser-cli завершился с ошибкой ({}): {}",
            output.status,
            combined.lines().take(6).collect::<Vec<_>>().join(" | ")
        )));
    }

    let screenshot = danser_dir
        .join("screenshots")
        .join(format!("{out_name}.png"));
    if screenshot.is_file() {
        Ok(screenshot)
    } else {
        Err(format!(
            "danser-cli отработал, но файл {} не найден",
            screenshot.display()
        ))
    }
}

/// Запускает живое окно `danser` с выбранной картой/реплеем и текущим скином.
pub fn launch_danser_live(
    danser_exe: &Path,
    map_md5: Option<&str>,
    replay_path: Option<&Path>,
    skin_name: &str,
) -> Result<(), String> {
    let danser_dir = danser_exe
        .parent()
        .ok_or_else(|| "Не удалось определить папку danser".to_owned())?;
    let exe = danser_dir.join("danser.exe");
    let target_exe = if exe.is_file() { &exe } else { danser_exe };
    let mut cmd = Command::new(target_exe);
    cmd.current_dir(danser_dir)
        .arg("-noupdatecheck")
        .arg("-nodbcheck")
        .arg("-skin")
        .arg(skin_name);
    if let Some(replay) = replay_path {
        cmd.arg("-r").arg(replay);
    } else if let Some(md5) = map_md5 {
        cmd.arg("-md5").arg(md5);
    } else {
        return Err("Сначала откройте карту (.osu/.osz) или реплей (.osr)".into());
    }
    cmd.spawn()
        .map_err(|e| format!("Не удалось запустить danser: {e}"))?;
    Ok(())
}

fn explain_danser_failure(raw: &str) -> String {
    if raw.contains("Failed to initialize OpenGL")
        || raw.contains("GL_ARB_clear_texture")
        || raw.contains("GL_ARB_direct_state_access")
    {
        format!(
            "danser не запустился: этой видеокарте не хватает OpenGL 4.3+ (GL_ARB_clear_texture, GL_ARB_direct_state_access). На Intel HD Graphics это ограничение GPU. Для сверки используйте эталонный скриншот.\n\n{raw}"
        )
    } else {
        raw.to_owned()
    }
}
