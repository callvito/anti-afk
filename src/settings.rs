use serde::{Deserialize, Serialize};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    pub key: String,
    pub interval: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            key: "space".to_owned(),
            interval: "30".to_owned(),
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
    fs::write(path, json)
        .map_err(|error| format!("Не удалось сохранить настройки {}: {error}", path.display()))
}
