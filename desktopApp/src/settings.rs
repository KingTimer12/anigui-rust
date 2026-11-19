//! Preferências não secretas. Ficam ao lado do cofre, em JSON.

use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    pub download_dir: String,
    pub threads: u32,
    pub concurrency: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            download_dir: crate::downloads_dir().display().to_string(),
            threads: 1,
            concurrency: 2,
        }
    }
}

impl Settings {
    pub fn clamped(mut self) -> Self {
        self.threads = self.threads.clamp(1, 4);
        self.concurrency = self.concurrency.clamp(1, 4);
        if self.download_dir.trim().is_empty() {
            self.download_dir = Settings::default().download_dir;
        }
        self
    }
}

pub fn load() -> Settings {
    let path = file();
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
        .unwrap_or_default()
        .clamped()
}

pub fn save(settings: &Settings) -> Result<(), String> {
    let path = file();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("criar {dir:?}: {e}"))?;
    }
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("gravar preferências: {e}"))
}

fn file() -> std::path::PathBuf {
    crate::vault::data_dir().join("settings.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_limits_and_restores_default_dir() {
        let s = Settings { download_dir: "  ".into(), threads: 99, concurrency: 0 }.clamped();
        assert_eq!(s.threads, 4);
        assert_eq!(s.concurrency, 1);
        assert_eq!(s.download_dir, Settings::default().download_dir);
    }
}
