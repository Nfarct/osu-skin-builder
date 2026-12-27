use std::{fs, io::Write, path::Path};

use osu_skin_builder::core::{
    exporter::export_skin,
    importer::{ImportError, import_path},
    project::{load_project, save_project},
    registry,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn builds_mixed_skin_and_imports_it_back() {
    let first = import_path(&fixture("skin_a"), 1).expect("import first fixture");
    let second = import_path(&fixture("skin_b"), 2).expect("import second fixture");
    assert_eq!(first.name, "Fixture A");
    assert_eq!(
        second.ini.as_ref().unwrap().hit_circle_prefix.as_deref(),
        Some("score")
    );

    let mut project = osu_skin_builder::core::model::Project {
        result_name: "Fixture mix".into(),
        sources: vec![first, second],
        ..Default::default()
    };
    project.select("hitcircle", Some(1));
    project.select("hitcircleoverlay", Some(1));
    project.select("default", Some(1));
    project.select("score", Some(2));
    project.select("menu-back", Some(2));
    project.select(registry::INI_GENERAL, Some(1));
    project.select(registry::INI_COLOURS, Some(2));
    project.select(registry::INI_HIT_CIRCLE, Some(2));

    let directory = tempfile::tempdir().unwrap();
    let project_path = directory.path().join("mix.osb.json");
    save_project(&project, &project_path).unwrap();
    let loaded = load_project(&project_path).unwrap();
    assert_eq!(loaded.selections, project.selections);

    let output = directory.path().join("mix.osk");
    let report = export_skin(&loaded, &output, true).expect("export mixed skin");
    assert!(report.file_count >= 35);

    let mut archive = ZipArchive::new(fs::File::open(&output).unwrap()).unwrap();
    let names: Vec<String> = (0..archive.len())
        .map(|index| archive.by_index(index).unwrap().name().to_owned())
        .collect();
    for expected in [
        "hitcircle.png",
        "hitcircleoverlay@2x.png",
        "default-0.png",
        "default-9.png",
        "score-0@2x.png",
        "menu-back-0.png",
        "menu-back-1.png",
        "skin.ini",
        "credits.txt",
    ] {
        assert!(
            names.iter().any(|name| name == expected),
            "missing {expected}"
        );
    }
    assert!(!names.iter().any(|name| name.contains("pause-retry")));
    assert!(!names.iter().any(|name| name.ends_with(".tmp")));

    drop(archive);
    let imported = import_path(&output, 3).expect("re-import generated osk");
    assert_eq!(imported.name, "Fixture mix");
    assert_eq!(imported.author.as_deref(), Some("OSB Test"));
    assert_eq!(
        imported.ini.unwrap().hit_circle_prefix.as_deref(),
        Some("score")
    );
}

#[test]
fn refuses_export_when_every_selected_element_is_missing() {
    let source = import_path(&fixture("skin_b"), 1).unwrap();
    let mut project = osu_skin_builder::core::model::Project {
        sources: vec![source],
        ..Default::default()
    };
    project.select("default", Some(1));
    let validation = osu_skin_builder::core::exporter::validate_export(&project, false);
    assert!(
        validation
            .errors
            .iter()
            .any(|error| error.contains("Нет доступных элементов"))
    );
}

#[test]
fn rejects_archive_path_traversal() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("unsafe.osk");
    let file = fs::File::create(&path).unwrap();
    let mut archive = ZipWriter::new(file);
    archive
        .start_file("../outside.png", SimpleFileOptions::default())
        .unwrap();
    archive.write_all(b"not a texture").unwrap();
    archive.finish().unwrap();

    let error = import_path(&path, 1).expect_err("unsafe archive must fail");
    assert!(matches!(error, ImportError::UnsafePath(_)));
    assert!(!directory.path().join("outside.png").exists());
}
