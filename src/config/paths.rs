use std::{fs, path::PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub config_file: PathBuf,
    pub database_file: PathBuf,
    pub secrets_file: PathBuf,
    pub control_endpoint_file: PathBuf,
}

impl AppPaths {
    #[cfg(feature = "desktop-client")]
    pub fn discover() -> Result<Self> {
        let dirs = directories::ProjectDirs::from("dev", "vessel", "vessel")
            .context("Не удалось определить каталог данных пользователя")?;
        Ok(Self::from_roots(
            dirs.config_dir().to_path_buf(),
            dirs.data_dir().to_path_buf(),
            dirs.cache_dir().to_path_buf(),
        ))
    }

    pub fn from_roots(config_dir: PathBuf, data_dir: PathBuf, cache_dir: PathBuf) -> Self {
        Self {
            config_file: config_dir.join("config.toml"),
            database_file: data_dir.join("library.sqlite3"),
            secrets_file: data_dir.join("secrets.json"),
            control_endpoint_file: data_dir.join("control.json"),
            config_dir,
            data_dir,
            cache_dir,
        }
    }

    pub fn ensure(&self) -> Result<()> {
        for path in [&self.config_dir, &self.data_dir, &self.cache_dir] {
            fs::create_dir_all(path)
                .with_context(|| format!("Не удалось создать {}", path.display()))?;
        }
        Ok(())
    }

    /// Корень каталогов пользователей. Лежит отдельно от кода и cache,
    /// чтобы всю папку Users можно было скопировать на другой компьютер.
    pub fn users_dir(&self) -> PathBuf {
        self.data_dir.join("Users")
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct HotkeyBindings {
    pub play_pause: String,
    pub next: String,
    pub previous: String,
    pub volume_up: String,
    pub volume_down: String,
}

impl Default for HotkeyBindings {
    fn default() -> Self {
        Self {
            play_pause: "Ctrl+Alt+Space".to_string(),
            next: "Ctrl+Alt+Right".to_string(),
            previous: "Ctrl+Alt+Left".to_string(),
            volume_up: "Ctrl+Alt+Up".to_string(),
            volume_down: "Ctrl+Alt+Down".to_string(),
        }
    }
}
