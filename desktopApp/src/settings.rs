//! Preferências não secretas. Ficam ao lado do cofre, em JSON.

use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    pub download_dir: String,
    pub threads: u32,
    pub concurrency: u32,
    #[serde(default = "default_theme")]
    pub theme: String,
    /// `embedded` (libmpv), `mpv` ou `vlc` (executáveis externos).
    #[serde(default = "default_player")]
    pub player: String,
    #[serde(default)]
    pub mpv_path: String,
    #[serde(default)]
    pub vlc_path: String,
    #[serde(default)]
    pub catalog: bool,
    /// Volume do player para vídeo, em % (0-100). Padrão 70.
    #[serde(default = "default_volume")]
    pub volume_video: u32,
    /// Volume do player para áudio, em % (0-100). Independente do de vídeo.
    #[serde(default = "default_volume")]
    pub volume_audio: u32,
}

fn default_volume() -> u32 {
    70
}

fn default_theme() -> String {
    "dark".to_owned()
}

fn default_player() -> String {
    "embedded".to_owned()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            download_dir: crate::downloads_dir().display().to_string(),
            threads: 1,
            concurrency: 2,
            theme: default_theme(),
            player: default_player(),
            mpv_path: String::new(),
            vlc_path: String::new(),
            catalog: false,
            volume_video: default_volume(),
            volume_audio: default_volume(),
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
        if !matches!(self.player.as_str(), "embedded" | "mpv" | "vlc") {
            self.player = default_player();
        }
        if !matches!(self.theme.as_str(), "dark" | "light") {
            self.theme = default_theme();
        }
        self.mpv_path = self.mpv_path.trim().to_owned();
        self.vlc_path = self.vlc_path.trim().to_owned();
        self.volume_video = self.volume_video.min(100);
        self.volume_audio = self.volume_audio.min(100);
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
        let s = Settings { download_dir: "  ".into(), threads: 99, concurrency: 0, ..Settings::default() }.clamped();
        assert_eq!(s.threads, 4);
        assert_eq!(s.concurrency, 1);
        assert_eq!(s.download_dir, Settings::default().download_dir);
    }

    #[test]
    fn old_settings_get_new_defaults() {
        let s: Settings = serde_json::from_str(r#"{"download_dir":"D","threads":2,"concurrency":3}"#).unwrap();
        assert_eq!(s.theme, "dark");
        assert_eq!(s.player, "embedded");
        assert!(!s.catalog);
    }

    #[test]
    fn volume_defaults_to_70_and_clamps() {
        let s: Settings = serde_json::from_str(r#"{"download_dir":"D","threads":2,"concurrency":3}"#).unwrap();
        assert_eq!(s.volume_video, 70);
        assert_eq!(s.volume_audio, 70);
        let s = Settings { volume_video: 130, volume_audio: 0, ..Settings::default() }.clamped();
        assert_eq!(s.volume_video, 100);
        assert_eq!(s.volume_audio, 0);
    }
}
