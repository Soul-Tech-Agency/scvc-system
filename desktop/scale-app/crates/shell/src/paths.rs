use std::path::{Path, PathBuf};

pub const APP_DIR: [&str; 2] = ["SCVC", "Balanca"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub database: PathBuf,
    pub backup: PathBuf,
    pub settings: PathBuf,
    pub logs: PathBuf,
}

impl AppPaths {
    pub fn under(base: &Path) -> Self {
        let data_dir = APP_DIR
            .iter()
            .fold(base.to_path_buf(), |p, part| p.join(part));
        AppPaths {
            database: data_dir.join("balanca.db"),
            backup: data_dir.join("balanca.bak.db"),
            settings: data_dir.join("settings.json"),
            logs: data_dir.join("logs"),
            data_dir,
        }
    }

    pub fn from_env() -> Option<Self> {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map(|p| Self::under(&p))
    }
}
