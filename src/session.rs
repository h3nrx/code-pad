//! Remembers the open files (with cursor and scroll position) between runs,
//! stored in `%APPDATA%\Code Pad\session.toml`.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub files: Vec<SessionFile>,
    /// Index into `files` of the tab that was in front.
    pub active: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionFile {
    pub path: PathBuf,
    /// Cursor as a char index.
    pub cursor: usize,
    pub scroll_y: f32,
}

fn path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("Code Pad").join("session.toml"))
}

impl Session {
    pub fn load() -> Self {
        path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = toml::to_string_pretty(self) {
            let _ = std::fs::write(path, text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let session = Session {
            files: vec![SessionFile { path: PathBuf::from(r"C:\a\b.rs"), cursor: 12, scroll_y: 40.5 }],
            active: Some(0),
        };
        let text = toml::to_string_pretty(&session).unwrap();
        assert_eq!(toml::from_str::<Session>(&text).unwrap(), session);
    }
}
