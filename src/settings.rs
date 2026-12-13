use serde::{Deserialize, Serialize};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub const DEFAULT_HOLD_MS: u32 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum InputMode {
    #[default]
    Active,
    #[serde(alias = "alt_tab")]
    Background,
}

impl InputMode {
    pub const ALL: [Self; 2] = [Self::Active, Self::Background];
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    pub key: String,
    pub interval: String,
    #[serde(default)]
    pub mode: InputMode,
    #[serde(default = "default_hold_ms")]
    pub hold_ms: u32,
    #[serde(default)]
    pub target_process: String,
    #[serde(default)]
    pub target_title: String,
    /// Explicit theme choice; `None` keeps the dark default.
    #[serde(default)]
    pub dark_theme: Option<bool>,
}

fn default_hold_ms() -> u32 {
    DEFAULT_HOLD_MS
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            key: "space".to_owned(),
            interval: "30".to_owned(),
            mode: InputMode::Active,
            hold_ms: DEFAULT_HOLD_MS,
            target_process: String::new(),
            target_title: String::new(),
            dark_theme: None,
        }
    }
}

pub fn default_settings_path() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("AntiAFK")
        .join("settings.json")
}

pub fn load_settings(path: &Path) -> Result<AppSettings, String> {
    let json = match fs::read_to_string(path) {
        Ok(json) => json,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(AppSettings::default()),
        Err(error) => {
            return Err(format!(
                "Не удалось прочитать настройки {}: {error}",
                path.display()
            ));
        }
    };

    serde_json::from_str(&json)
        .map_err(|error| format!("Повреждены настройки {}: {error}", path.display()))
}

pub fn save_settings(path: &Path, settings: &AppSettings) -> Result<(), String> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "Не удалось создать папку настроек {}: {error}",
                parent.display()
            )
        })?;
    }

    let json = serde_json::to_string_pretty(settings)
        .map_err(|error| format!("Не удалось сериализовать настройки: {error}"))?;
    let temp = path.with_extension("tmp");
    fs::write(&temp, json)
        .map_err(|error| format!("Не удалось записать настройки {}: {error}", temp.display()))?;
    fs::rename(&temp, path).map_err(|error| {
        let _ = fs::remove_file(&temp);
        format!("Не удалось сохранить настройки {}: {error}", path.display())
    })
}
