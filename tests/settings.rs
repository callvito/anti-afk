use anti_afk::{AppSettings, load_settings, save_settings};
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
    };

    save_settings(&path, &settings).unwrap();
    let loaded = load_settings(&path).unwrap();

    assert_eq!(loaded, settings);
    fs::remove_file(path).unwrap();
}

#[test]
fn missing_settings_use_defaults() {
    let path = test_path("settings-missing");
    assert_eq!(load_settings(&path).unwrap(), AppSettings::default());
}

#[test]
fn malformed_settings_return_error() {
    let path = test_path("settings-malformed");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "not json").unwrap();

    assert!(load_settings(&path).is_err());
    fs::remove_file(path).unwrap();
}
