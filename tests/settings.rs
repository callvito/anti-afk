use anti_afk::{AppSettings, InputMode, load_settings, save_settings};
use std::fs;
use std::path::PathBuf;

fn test_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("{name}-{}.json", std::process::id()))
}

#[test]
fn settings_round_trip() {
    let path = test_path("settings-round-trip");
    let settings = AppSettings {
        key: "w".to_owned(),
        interval: "12,5".to_owned(),
        mode: InputMode::Background,
        hold_ms: 120,
        target_process: "FortniteClient-Win64-Shipping.exe".to_owned(),
        target_title: "Fortnite".to_owned(),
        dark_theme: Some(false),
    };

    save_settings(&path, &settings).unwrap();
    let loaded = load_settings(&path).unwrap();

    assert_eq!(loaded, settings);
    fs::remove_file(path).unwrap();
}

#[test]
fn old_settings_get_new_defaults() {
    let path = test_path("settings-old");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, r#"{"key":"w","interval":"15"}"#).unwrap();

    let loaded = load_settings(&path).unwrap();

    assert_eq!(loaded.key, "w");
    assert_eq!(loaded.interval, "15");
    assert_eq!(loaded.mode, InputMode::Active);
    assert_eq!(loaded.hold_ms, anti_afk::AppSettings::default().hold_ms);
    assert!(loaded.target_process.is_empty());
    assert!(loaded.target_title.is_empty());
    assert_eq!(loaded.dark_theme, None);
    fs::remove_file(path).unwrap();
}

#[test]
fn save_is_atomic_and_leaves_no_temp_file() {
    let path = test_path("settings-atomic");
    let settings = AppSettings::default();

    save_settings(&path, &settings).unwrap();
    save_settings(&path, &settings).unwrap();

    assert_eq!(load_settings(&path).unwrap(), settings);
    assert!(!path.with_extension("tmp").exists());
    fs::remove_file(path).unwrap();
}

#[test]
fn missing_settings_use_defaults() {
    let path = test_path("settings-missing");
    assert_eq!(load_settings(&path).unwrap(), AppSettings::default());
}

#[test]
fn legacy_alt_tab_mode_maps_to_background() {
    let path = test_path("settings-alt-tab");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, r#"{"key":"space","interval":"30","mode":"alt_tab"}"#).unwrap();

    let loaded = load_settings(&path).unwrap();

    assert_eq!(loaded.mode, InputMode::Background);
    fs::remove_file(path).unwrap();
}

#[test]
fn malformed_settings_return_error() {
    let path = test_path("settings-malformed");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "not json").unwrap();

    assert!(load_settings(&path).is_err());
    fs::remove_file(path).unwrap();
}
