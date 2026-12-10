//! Watches the open folder so the file tree and open files stay in sync with the disk.

use crate::file_tree::{SKIPPED_DIRS, TEMP_SUFFIX};
use eframe::egui;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// How long to wait after the last change before refreshing (changes come in bursts).
pub const SETTLE_TIME: Duration = Duration::from_millis(200);

pub struct FolderWatcher {
    _watcher: RecommendedWatcher,
    changes: Receiver<Vec<PathBuf>>,
}

impl FolderWatcher {
    pub fn new(root: &Path, ctx: egui::Context) -> Option<Self> {
        let (tx, changes) = channel();
        let mut watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
            let Ok(event) = result else { return };
            if matches!(event.kind, EventKind::Access(_)) {
                return;
            }
            let paths: Vec<PathBuf> = event.paths.into_iter().filter(|p| !is_ignored(p)).collect();
            if !paths.is_empty() && tx.send(paths).is_ok() {
                ctx.request_repaint_after(SETTLE_TIME);
            }
        })
        .ok()?;
        watcher.watch(root, RecursiveMode::Recursive).ok()?;
        Some(Self { _watcher: watcher, changes })
    }

    /// All paths that changed since the last call.
    pub fn changed_paths(&self) -> Vec<PathBuf> {
        self.changes.try_iter().flatten().collect()
    }
}

/// Build output, git internals and our own temp files would only cause noise.
fn is_ignored(path: &Path) -> bool {
    path.components().any(|c| SKIPPED_DIRS.iter().any(|d| c.as_os_str() == *d))
        || path.to_string_lossy().ends_with(TEMP_SUFFIX)
}
