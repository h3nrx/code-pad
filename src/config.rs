//! User settings, stored as TOML in `%APPDATA%\Code Pad\settings.toml`.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Name of the active theme (see `theme.rs`).
    pub theme: String,
    /// UI font size in points.
    pub font_size: f32,
    /// Editor font and its size (zoom with Ctrl+Plus / Ctrl+Minus / Ctrl+wheel).
    pub editor_font: String,
    pub editor_font_size: f32,
    /// Whether the file tree sidebar is open, and how wide it is.
    pub sidebar_visible: bool,
    pub sidebar_width: f32,
    /// Folder that was open when the app was last closed.
    pub last_folder: Option<PathBuf>,
    /// Recently opened folders, newest first (shown on the start screen).
    pub recent_folders: Vec<PathBuf>,
    /// Reopen the files that were open last time.
    pub restore_session: bool,
    pub effects: Effects,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
    /// Master switch for all animations.
    pub enabled: bool,
    /// Animation speed multiplier (1.0 = normal, 2.0 = twice as fast).
    pub speed: f32,
    /// The cursor and the current-line band glide to their new place.
    pub cursor_glide: bool,
    /// Keyboard jumps (Page Down, Ctrl+End, ...) scroll smoothly.
    pub smooth_scroll: bool,
    /// Freshly typed characters glow for a moment.
    pub typing_glow: bool,
    /// Small sparks fly from the cursor while typing.
    pub sparks: bool,
    /// How many sparks (0.0 - 1.0).
    pub spark_amount: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: "Dark Modern".into(),
            font_size: 14.0,
            editor_font: "JetBrains Mono".into(),
            editor_font_size: 14.0,
            sidebar_visible: true,
            sidebar_width: 250.0,
            last_folder: None,
            recent_folders: Vec::new(),
            restore_session: true,
            effects: Effects::default(),
        }
    }
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            enabled: true,
            speed: 1.0,
            cursor_glide: true,
            smooth_scroll: true,
            typing_glow: true,
            sparks: false,
            spark_amount: 0.5,
        }
    }
}

pub const MIN_FONT_SIZE: f32 = 8.0;
pub const MAX_FONT_SIZE: f32 = 32.0;

impl Config {
    pub fn settings_path() -> Option<PathBuf> {
        Self::path()
    }

    fn path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("Code Pad").join("settings.toml"))
    }

    /// Loads the settings file, falling back to defaults if it is missing or broken.
    pub fn load() -> Self {
        Self::path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match toml::to_string_pretty(self) {
            Ok(text) => {
                if let Err(err) = std::fs::write(&path, text) {
                    eprintln!("Could not save settings to {}: {err}", path.display());
                }
            }
            Err(err) => eprintln!("Could not serialize settings: {err}"),
        }
    }

    /// The editor effects that are switched on (all off without the master switch).
    pub fn effect_options(&self) -> crate::editor::effects::EffectOptions {
        let e = &self.effects;
        if !e.enabled {
            return crate::editor::effects::EffectOptions::none();
        }
        crate::editor::effects::EffectOptions {
            soft_blink: true,
            glide: e.cursor_glide,
            smooth_scroll: e.smooth_scroll,
            glow: e.typing_glow,
            sparks: if e.sparks { e.spark_amount.clamp(0.05, 1.0) } else { 0.0 },
            speed: e.speed.max(0.1),
        }
    }

    /// Duration of a standard UI animation in seconds, honoring the effect settings.
    pub fn anim_time(&self, base: f32) -> f32 {
        if self.effects.enabled {
            base / self.effects.speed.max(0.1)
        } else {
            0.0
        }
    }
}
