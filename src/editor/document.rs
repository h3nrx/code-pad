//! An open text file: its contents, cursor/selection, undo history and file info.
//!
//! Positions are char indices into the rope. Line endings are normalized to `\n`
//! in memory and restored on save.

use super::highlight::{self, LineHighlighter};
use crate::theme::Theme;
use ropey::{Rope, RopeSlice};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static NEXT_DOC_ID: AtomicU64 = AtomicU64::new(1);

pub const TAB_WIDTH: usize = 4;
/// Search stops after this many matches.
pub const MAX_MATCHES: usize = 10_000;
const INDENT: &str = "    ";
const UNDO_LIMIT: usize = 1000;
/// Consecutive edits of the same kind within this time are undone together.
const UNDO_GROUP_TIME: Duration = Duration::from_millis(1200);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    CrLf,
}

impl LineEnding {
    pub fn label(self) -> &'static str {
        match self {
            LineEnding::Lf => "LF",
            LineEnding::CrLf => "CRLF",
        }
    }
}

/// `anchor` stays put while `head` (the visible cursor) moves when extending.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    pub fn cursor(pos: usize) -> Self {
        Self { anchor: pos, head: pos }
    }
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
    pub fn start(&self) -> usize {
        self.anchor.min(self.head)
    }
    pub fn end(&self) -> usize {
        self.anchor.max(self.head)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EditKind {
    Insert,
    Delete,
    Other,
}

struct Snapshot {
    rope: Rope,
    selection: Selection,
    version: u64,
}

pub struct Document {
    /// Stable id for the lifetime of the tab (used for animations and focus).
    pub id: u64,
    /// When the tab was opened (drives the tab's slide-in).
    pub opened_at: Instant,
    pub rope: Rope,
    pub path: Option<PathBuf>,
    /// Name for files that were never saved, e.g. "Untitled-2".
    untitled_name: String,
    /// Hash of the text as it was last read from / written to disk,
    /// to tell our own saves apart from changes made by other programs.
    disk_hash: u64,
    pub selection: Selection,
    pub line_ending: LineEnding,
    has_bom: bool,

    /// Visual column the cursor tries to keep when moving up/down.
    preferred_col: Option<usize>,

    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
    last_edit: Option<(EditKind, Instant, usize)>,

    /// Identifies the current content; equal to `saved_version` when nothing changed.
    version: u64,
    saved_version: u64,
    next_version: u64,

    /// Cached length (in visual columns) of the longest line.
    max_line_cols: Option<usize>,

    highlight: LineHighlighter,

    // --- View state (kept here so every file remembers its own) ---
    pub scroll: eframe::egui::Vec2,
    /// Set after keyboard actions so the view scrolls the cursor into sight.
    pub scroll_to_cursor: bool,
    /// Like `scroll_to_cursor`, but a cursor outside the view ends up centered.
    pub scroll_center: bool,
    /// When the cursor last moved or text changed (keeps the cursor solid while typing).
    pub last_activity: Instant,
    /// Animation state of the view (gliding cursor, glow, sparks).
    pub fx: super::effects::Fx,
}

impl Document {
    fn from_text(text: &str, path: Option<PathBuf>) -> Self {
        let has_bom = text.starts_with('\u{feff}');
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let line_ending = if text.contains("\r\n") { LineEnding::CrLf } else { LineEnding::Lf };
        let normalized = text.replace("\r\n", "\n");
        Self {
            id: NEXT_DOC_ID.fetch_add(1, Ordering::Relaxed),
            opened_at: Instant::now(),
            rope: Rope::from_str(&normalized),
            path,
            untitled_name: "Untitled".into(),
            disk_hash: hash_text(&normalized),
            selection: Selection::default(),
            line_ending,
            has_bom,
            preferred_col: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_edit: None,
            version: 0,
            saved_version: 0,
            next_version: 1,
            max_line_cols: None,
            highlight: LineHighlighter::default(),
            scroll: eframe::egui::Vec2::ZERO,
            scroll_to_cursor: false,
            scroll_center: false,
            last_activity: Instant::now(),
            fx: super::effects::Fx::default(),
        }
    }

    /// A new, empty file that has no path yet.
    pub fn new_untitled(name: String) -> Self {
        let mut doc = Self::from_text("", None);
        doc.untitled_name = name;
        doc
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        Ok(Self::from_text(&read_text(path)?, Some(path.to_path_buf())))
    }

    /// Saves under a new path ("Save as").
    pub fn save_as(&mut self, path: PathBuf) -> Result<(), String> {
        let old = self.path.replace(path);
        self.save().inspect_err(|_| self.path = old.clone())
    }

    /// Called when the file may have changed on disk: reloads it if it has no
    /// unsaved changes, otherwise reports a conflict.
    pub fn check_disk(&mut self) -> DiskChange {
        let Some(path) = self.path.clone() else { return DiskChange::Unchanged };
        let Ok(text) = read_text(&path) else {
            return if path.exists() { DiskChange::Unchanged } else { DiskChange::Missing };
        };
        let normalized = text.strip_prefix('\u{feff}').unwrap_or(&text).replace("\r\n", "\n");
        if hash_text(&normalized) == self.disk_hash {
            return DiskChange::Unchanged; // our own save, or nothing really changed
        }
        if self.is_dirty() {
            return DiskChange::Conflict;
        }
        match self.reload_from_disk() {
            Ok(true) => DiskChange::Reloaded,
            _ => DiskChange::Unchanged,
        }
    }

    /// Reloads the file from disk. The reload can be undone.
    /// Returns false if the content on disk is the same as in the editor.
    pub fn reload_from_disk(&mut self) -> Result<bool, String> {
        let path = self.path.clone().ok_or("This file has no path yet.")?;
        let text = read_text(&path)?;
        let has_bom = text.starts_with('\u{feff}');
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let line_ending = if text.contains("\r\n") { LineEnding::CrLf } else { LineEnding::Lf };
        let normalized = text.replace("\r\n", "\n");
        self.disk_hash = hash_text(&normalized);
        if normalized == self.rope.to_string() {
            return Ok(false);
        }
        self.begin_edit(EditKind::Other);
        let len = normalized.chars().count();
        self.rope = Rope::from_str(&normalized);
        self.highlight.invalidate_from(0);
        self.selection = Selection {
            anchor: self.selection.anchor.min(len),
            head: self.selection.head.min(len),
        };
        self.has_bom = has_bom;
        self.line_ending = line_ending;
        self.end_edit(EditKind::Other);
        self.scroll_to_cursor = false;
        self.saved_version = self.version;
        Ok(true)
    }

    pub fn save(&mut self) -> Result<(), String> {
        let path = self.path.clone().ok_or("This file has no path yet.")?;
        let mut text = self.rope.to_string();
        if self.line_ending == LineEnding::CrLf {
            text = text.replace('\n', "\r\n");
        }
        if self.has_bom {
            text.insert(0, '\u{feff}');
        }
        // Write to a temp file first so a crash mid-write can't destroy the original.
        let tmp = path.with_extension(format!(
            "{}.codepad-tmp",
            path.extension().map(|e| e.to_string_lossy()).unwrap_or_default()
        ));
        std::fs::write(&tmp, text).map_err(|e| format!("Could not save: {e}"))?;
        std::fs::rename(&tmp, &path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("Could not save: {e}")
        })?;
        self.saved_version = self.version;
        self.disk_hash = hash_text(&self.rope.to_string());
        Ok(())
    }

    pub fn is_dirty(&self) -> bool {
        self.version != self.saved_version
    }

    pub fn file_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.untitled_name.clone())
    }

    /// True for a fresh untitled file nobody typed into yet.
    pub fn is_pristine_untitled(&self) -> bool {
        self.path.is_none() && self.rope.len_chars() == 0 && !self.is_dirty()
    }

    // ------------------------------------------------------------------
    // Line and column helpers
    // ------------------------------------------------------------------

    pub fn len_lines(&self) -> usize {
        self.rope.len_lines()
    }

    /// Line content without its trailing newline.
    pub fn line(&self, line: usize) -> RopeSlice<'_> {
        let slice = self.rope.line(line);
        let len = slice.len_chars();
        if len > 0 && slice.char(len - 1) == '\n' { slice.slice(..len - 1) } else { slice }
    }

    pub fn line_len(&self, line: usize) -> usize {
        self.line(line).len_chars()
    }

    /// (line, char offset within line) of a char index.
    pub fn line_and_offset(&self, pos: usize) -> (usize, usize) {
        let line = self.rope.char_to_line(pos);
        (line, pos - self.rope.line_to_char(line))
    }

    /// Visual column (tabs expanded) of a char offset within a line.
    pub fn visual_col(&self, line: usize, offset: usize) -> usize {
        visual_col(self.line(line), offset)
    }

    /// Char offset within a line closest to a visual column.
    pub fn offset_for_visual_col(&self, line: usize, col: usize) -> usize {
        let mut current = 0;
        for (i, c) in self.line(line).chars().enumerate() {
            let width = if c == '\t' { TAB_WIDTH - current % TAB_WIDTH } else { 1 };
            if col < current + width {
                // Inside a tab: snap to the nearer edge.
                return if col - current <= width / 2 { i } else { i + 1 };
            }
            current += width;
        }
        self.line_len(line)
    }

    pub fn pos_at(&self, line: usize, col: usize) -> usize {
        let line = line.min(self.len_lines().saturating_sub(1));
        self.rope.line_to_char(line) + self.offset_for_visual_col(line, col)
    }

    /// 1-based line and column of the cursor, for the status bar.
    pub fn cursor_line_col(&self) -> (usize, usize) {
        let (line, offset) = self.line_and_offset(self.selection.head);
        (line + 1, self.visual_col(line, offset) + 1)
    }

    pub fn max_line_cols(&mut self) -> usize {
        if let Some(cols) = self.max_line_cols {
            return cols;
        }
        let cols = (0..self.len_lines()).map(|l| visual_col(self.line(l), usize::MAX)).max().unwrap_or(0);
        self.max_line_cols = Some(cols);
        cols
    }

    /// Name of the language, e.g. "Rust".
    pub fn language(&self) -> &'static str {
        let first_line: String = self.rope.line(0).chars().take(200).collect();
        &highlight::syntax_for(self.path.as_deref(), &first_line).name
    }

    /// Colors lines up to `upto`; returns false if it ran out of time (call again next frame).
    pub fn update_highlight(&mut self, theme: &'static Theme, upto: usize, budget: Duration) -> bool {
        self.highlight.update(&self.rope, self.path.as_deref(), theme, upto, budget)
    }

    pub fn highlighted_line(&self, line: usize) -> Option<&[highlight::Span]> {
        self.highlight.line(line)
    }

    pub fn selected_text(&self) -> String {
        self.rope.slice(self.selection.start()..self.selection.end()).to_string()
    }

    // ------------------------------------------------------------------
    // Cursor movement
    // ------------------------------------------------------------------

    fn touch(&mut self) {
        self.last_activity = Instant::now();
        self.scroll_to_cursor = true;
    }

    /// Moves the cursor to `pos`, extending the selection when `extend` is set.
    pub fn set_cursor(&mut self, pos: usize, extend: bool) {
        let pos = pos.min(self.rope.len_chars());
        self.selection.head = pos;
        if !extend {
            self.selection.anchor = pos;
        }
        self.preferred_col = None;
        self.last_edit = None;
        self.touch();
    }

    pub fn move_left(&mut self, extend: bool, word: bool) {
        let sel = self.selection;
        let target = if !extend && !sel.is_empty() && !word {
            sel.start()
        } else if word {
            self.word_boundary_left(sel.head)
        } else {
            sel.head.saturating_sub(1)
        };
        self.set_cursor(target, extend);
    }

    pub fn move_right(&mut self, extend: bool, word: bool) {
        let sel = self.selection;
        let target = if !extend && !sel.is_empty() && !word {
            sel.end()
        } else if word {
            self.word_boundary_right(sel.head)
        } else {
            sel.head + 1
        };
        self.set_cursor(target, extend);
    }

    /// Moves the cursor `delta` lines up (negative) or down, keeping its column.
    pub fn move_vertical(&mut self, delta: isize, extend: bool) {
        let (line, offset) = self.line_and_offset(self.selection.head);
        let col = self.preferred_col.unwrap_or_else(|| self.visual_col(line, offset));
        let last = self.len_lines() as isize - 1;
        let target_line = line as isize + delta;
        let pos = if target_line < 0 {
            0
        } else if target_line > last {
            self.rope.len_chars()
        } else {
            self.pos_at(target_line as usize, col)
        };
        self.set_cursor(pos, extend);
        self.preferred_col = Some(col);
    }

    /// Home: jumps to the first non-whitespace char, or to column 0 if already there.
    pub fn move_home(&mut self, extend: bool) {
        let (line, offset) = self.line_and_offset(self.selection.head);
        let indent = self.line(line).chars().take_while(|c| *c == ' ' || *c == '\t').count();
        let target = if offset == indent { 0 } else { indent };
        self.set_cursor(self.rope.line_to_char(line) + target, extend);
    }

    pub fn move_end(&mut self, extend: bool) {
        let (line, _) = self.line_and_offset(self.selection.head);
        self.set_cursor(self.rope.line_to_char(line) + self.line_len(line), extend);
    }

    pub fn select_all(&mut self) {
        self.selection = Selection { anchor: 0, head: self.rope.len_chars() };
        self.last_activity = Instant::now();
    }

    pub fn select_word_at(&mut self, pos: usize) {
        let len = self.rope.len_chars();
        let pos = pos.min(len);
        let class_at = |i: usize| char_class(self.rope.char(i));
        // Prefer the char under the cursor, else the one before it.
        let probe = if pos < len && class_at(pos) != CharClass::Newline {
            pos
        } else if pos > 0 {
            pos - 1
        } else {
            return;
        };
        let class = class_at(probe);
        let mut start = probe;
        while start > 0 && class_at(start - 1) == class {
            start -= 1;
        }
        let mut end = probe + 1;
        while end < len && class_at(end) == class {
            end += 1;
        }
        self.selection = Selection { anchor: start, head: end };
        self.last_activity = Instant::now();
    }

    pub fn select_line_at(&mut self, pos: usize) {
        let (line, _) = self.line_and_offset(pos);
        let start = self.rope.line_to_char(line);
        let end = if line + 1 < self.len_lines() { self.rope.line_to_char(line + 1) } else { self.rope.len_chars() };
        self.selection = Selection { anchor: start, head: end };
        self.last_activity = Instant::now();
    }

    fn word_boundary_left(&self, pos: usize) -> usize {
        let mut i = pos;
        while i > 0 && char_class(self.rope.char(i - 1)) == CharClass::Space {
            i -= 1;
        }
        if i > 0 {
            let class = char_class(self.rope.char(i - 1));
            while i > 0 && char_class(self.rope.char(i - 1)) == class {
                i -= 1;
                if class == CharClass::Newline {
                    break;
                }
            }
        }
        i
    }

    fn word_boundary_right(&self, pos: usize) -> usize {
        let len = self.rope.len_chars();
        let mut i = pos;
        while i < len && char_class(self.rope.char(i)) == CharClass::Space {
            i += 1;
        }
        if i < len {
            let class = char_class(self.rope.char(i));
            while i < len && char_class(self.rope.char(i)) == class {
                i += 1;
                if class == CharClass::Newline {
                    break;
                }
            }
        }
        i
    }

    // ------------------------------------------------------------------
    // Editing
    // ------------------------------------------------------------------

    /// Records an undo snapshot unless this edit continues the previous one.
    fn begin_edit(&mut self, kind: EditKind) {
        let now = Instant::now();
        let continues = matches!(
            self.last_edit,
            Some((last_kind, time, head))
                if last_kind == kind
                    && kind != EditKind::Other
                    && now.duration_since(time) < UNDO_GROUP_TIME
                    && head == self.selection.head
        );
        if !continues {
            self.undo_stack.push(self.snapshot());
            if self.undo_stack.len() > UNDO_LIMIT {
                self.undo_stack.remove(0);
            }
        }
        self.redo_stack.clear();
    }

    fn end_edit(&mut self, kind: EditKind) {
        self.version = self.next_version;
        self.next_version += 1;
        self.max_line_cols = None;
        self.preferred_col = None;
        self.last_edit = Some((kind, Instant::now(), self.selection.head));
        self.touch();
    }

    fn snapshot(&self) -> Snapshot {
        // Cloning a rope is cheap: it shares its chunks.
        Snapshot { rope: self.rope.clone(), selection: self.selection, version: self.version }
    }

    fn restore(&mut self, snapshot: Snapshot) {
        self.rope = snapshot.rope;
        self.highlight.invalidate_from(0);
        self.selection = snapshot.selection;
        self.version = snapshot.version;
        self.max_line_cols = None;
        self.preferred_col = None;
        self.last_edit = None;
        self.touch();
    }

    pub fn undo(&mut self) {
        if let Some(snapshot) = self.undo_stack.pop() {
            let current = self.snapshot();
            self.redo_stack.push(current);
            self.restore(snapshot);
        }
    }

    pub fn redo(&mut self) {
        if let Some(snapshot) = self.redo_stack.pop() {
            let current = self.snapshot();
            self.undo_stack.push(current);
            self.restore(snapshot);
        }
    }

    // ------------------------------------------------------------------
    // Search and replace
    // ------------------------------------------------------------------

    /// Changes whenever the text changes (and comes back on undo); good as a cache key.
    pub fn text_version(&self) -> u64 {
        self.version
    }

    /// All places where `query` occurs, as char ranges, in order and not overlapping.
    pub fn find_all(&self, query: &str, case_sensitive: bool, whole_word: bool) -> Vec<(usize, usize)> {
        let fold = |c: char| if case_sensitive { c } else { c.to_lowercase().next().unwrap_or(c) };
        let needle: Vec<char> = query.chars().map(fold).collect();
        let n = needle.len();
        if n == 0 {
            return Vec::new();
        }
        let hay: Vec<char> = self.rope.chars().map(fold).collect();
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        let mut found = Vec::new();
        let mut i = 0;
        while i + n <= hay.len() && found.len() < MAX_MATCHES {
            let hit = hay[i..i + n] == needle[..]
                && (!whole_word
                    || ((i == 0 || !is_word(hay[i - 1])) && (i + n == hay.len() || !is_word(hay[i + n]))));
            if hit {
                found.push((i, i + n));
                i += n;
            } else {
                i += 1;
            }
        }
        found
    }

    /// Selects a range with the cursor at its end and scrolls it into view.
    pub fn select_range(&mut self, start: usize, end: usize) {
        let len = self.rope.len_chars();
        self.selection = Selection { anchor: start.min(len), head: end.min(len) };
        self.preferred_col = None;
        self.last_edit = None;
        self.touch();
        self.scroll_center = true;
    }

    /// Replaces the selection as its own undo step.
    pub fn replace_selection(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n");
        self.begin_edit(EditKind::Other);
        self.replace_selection_raw(&text);
        self.end_edit(EditKind::Other);
    }

    /// Replaces sorted, non-overlapping ranges with `text` in one undo step.
    pub fn replace_ranges(&mut self, ranges: &[(usize, usize)], text: &str) -> usize {
        let len = self.rope.len_chars();
        let ranges: Vec<(usize, usize)> = ranges.iter().copied().filter(|&(s, e)| s < e && e <= len).collect();
        let Some(&(first, _)) = ranges.first() else { return 0 };
        let text = text.replace("\r\n", "\n");
        self.begin_edit(EditKind::Other);
        self.highlight.invalidate_from(self.rope.char_to_line(first));
        for &(start, end) in ranges.iter().rev() {
            self.rope.remove(start..end);
            self.rope.insert(start, &text);
        }
        self.selection = Selection::cursor(first + text.chars().count());
        self.end_edit(EditKind::Other);
        ranges.len()
    }

    /// Replaces the selection with `text` and puts the cursor after it.
    fn replace_selection_raw(&mut self, text: &str) {
        let (start, end) = (self.selection.start(), self.selection.end());
        self.highlight.invalidate_from(self.rope.char_to_line(start));
        self.rope.remove(start..end);
        self.rope.insert(start, text);
        self.selection = Selection::cursor(start + text.chars().count());
    }

    /// Types or pastes text at the cursor.
    pub fn insert_text(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if text.is_empty() {
            return;
        }
        // Paste or multi-char input gets its own undo step; typing is grouped.
        let kind = if text.chars().count() == 1 && self.selection.is_empty() { EditKind::Insert } else { EditKind::Other };
        self.begin_edit(kind);
        self.replace_selection_raw(&text);
        self.end_edit(kind);
    }

    /// Enter: new line that keeps the current indentation (and opens brackets nicely).
    pub fn insert_newline(&mut self) {
        let (line, offset) = self.line_and_offset(self.selection.start());
        let indent: String = self.line(line).chars().take(offset).take_while(|c| *c == ' ' || *c == '\t').collect();

        let before = (self.selection.start() > 0).then(|| self.rope.char(self.selection.start() - 1));
        let after = (self.selection.end() < self.rope.len_chars()).then(|| self.rope.char(self.selection.end()));
        let between_brackets = matches!((before, after), (Some('{'), Some('}')) | (Some('('), Some(')')) | (Some('['), Some(']')));
        let opens_block = matches!(before, Some('{' | '(' | '[' | ':'));

        self.begin_edit(EditKind::Other);
        if between_brackets {
            // `{|}` -> `{\n    |\n}`
            let inner = format!("\n{indent}{INDENT}");
            self.replace_selection_raw(&format!("{inner}\n{indent}"));
            let cursor = self.selection.head - (indent.chars().count() + 1);
            self.selection = Selection::cursor(cursor);
        } else if opens_block && before != Some(':') {
            self.replace_selection_raw(&format!("\n{indent}{INDENT}"));
        } else {
            self.replace_selection_raw(&format!("\n{indent}"));
        }
        self.end_edit(EditKind::Other);
    }

    pub fn backspace(&mut self, word: bool) {
        if self.selection.is_empty() {
            let head = self.selection.head;
            if head == 0 {
                return;
            }
            let start = if word {
                self.word_boundary_left(head)
            } else {
                // Inside leading spaces, delete back to the previous indent stop.
                let (line, offset) = self.line_and_offset(head);
                let prefix: String = self.line(line).chars().take(offset).collect();
                if offset > 0 && prefix.chars().all(|c| c == ' ') {
                    let remove = match offset % TAB_WIDTH {
                        0 => TAB_WIDTH,
                        r => r,
                    };
                    head - remove
                } else {
                    head - 1
                }
            };
            self.selection.anchor = start;
        }
        self.delete_selection(EditKind::Delete);
    }

    pub fn delete_forward(&mut self, word: bool) {
        if self.selection.is_empty() {
            let head = self.selection.head;
            if head >= self.rope.len_chars() {
                return;
            }
            self.selection.anchor = if word { self.word_boundary_right(head) } else { head + 1 };
        }
        self.delete_selection(EditKind::Delete);
    }

    fn delete_selection(&mut self, kind: EditKind) {
        // Deleting a selection is its own undo step.
        let kind = if self.selection.end() - self.selection.start() > 1 { EditKind::Other } else { kind };
        self.begin_edit(kind);
        self.replace_selection_raw("");
        self.end_edit(kind);
    }

    pub fn cut(&mut self) -> Option<String> {
        if self.selection.is_empty() {
            // Like other editors: cut the whole line when nothing is selected.
            self.select_line_at(self.selection.head);
        }
        let text = self.selected_text();
        if text.is_empty() {
            return None;
        }
        self.delete_selection(EditKind::Other);
        Some(text)
    }

    pub fn copy(&self) -> Option<String> {
        if self.selection.is_empty() {
            let (line, _) = self.line_and_offset(self.selection.head);
            return Some(format!("{}\n", self.line(line)));
        }
        Some(self.selected_text())
    }

    /// Tab: indent selected lines, or insert spaces up to the next tab stop.
    pub fn indent(&mut self) {
        let (first, _) = self.line_and_offset(self.selection.start());
        let (last, _) = self.line_and_offset(self.selection.end());
        if first == last {
            let (line, offset) = self.line_and_offset(self.selection.start());
            let col = self.visual_col(line, offset);
            let spaces = TAB_WIDTH - col % TAB_WIDTH;
            self.begin_edit(EditKind::Other);
            self.replace_selection_raw(&" ".repeat(spaces));
            self.end_edit(EditKind::Other);
            return;
        }
        self.change_line_indent(first, last, true);
    }

    /// Shift+Tab: remove one indent level from the selected lines.
    pub fn dedent(&mut self) {
        let (first, _) = self.line_and_offset(self.selection.start());
        let (last, _) = self.line_and_offset(self.selection.end());
        self.change_line_indent(first, last, false);
    }

    fn change_line_indent(&mut self, first: usize, mut last: usize, indent: bool) {
        // A selection ending at the very start of a line doesn't include that line.
        let (_, end_offset) = self.line_and_offset(self.selection.end());
        if last > first && end_offset == 0 {
            last -= 1;
        }
        self.highlight.invalidate_from(first);
        self.begin_edit(EditKind::Other);
        let mut sel = self.selection;
        for line in first..=last {
            let line_start = self.rope.line_to_char(line);
            let shift = |p: usize, by: isize| -> usize {
                if p >= line_start { (p as isize + by).max(line_start as isize) as usize } else { p }
            };
            if indent {
                if self.line_len(line) == 0 {
                    continue;
                }
                self.rope.insert(line_start, INDENT);
                sel.anchor = shift(sel.anchor, TAB_WIDTH as isize);
                sel.head = shift(sel.head, TAB_WIDTH as isize);
            } else {
                let chars: Vec<char> = self.line(line).chars().take(TAB_WIDTH).collect();
                let remove = if chars.first() == Some(&'\t') {
                    1
                } else {
                    chars.iter().take_while(|c| **c == ' ').count()
                };
                if remove == 0 {
                    continue;
                }
                self.rope.remove(line_start..line_start + remove);
                sel.anchor = shift(sel.anchor, -(remove as isize));
                sel.head = shift(sel.head, -(remove as isize));
            }
        }
        self.selection = sel;
        self.end_edit(EditKind::Other);
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum DiskChange {
    Unchanged,
    Reloaded,
    /// Changed on disk while the editor has unsaved changes.
    Conflict,
    Missing,
}

fn hash_text(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

fn read_text(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Could not open file: {e}"))?;
    String::from_utf8(bytes).map_err(|_| "This file is not UTF-8 text (binary files can't be opened).".to_string())
}

/// Visual column of `offset` chars into `line`, with tabs expanded.
pub fn visual_col(line: RopeSlice<'_>, offset: usize) -> usize {
    let mut col = 0;
    for c in line.chars().take(offset) {
        if c == '\n' {
            break;
        }
        col += if c == '\t' { TAB_WIDTH - col % TAB_WIDTH } else { 1 };
    }
    col
}

/// The line as it is displayed: tabs expanded to spaces.
pub fn display_line(line: RopeSlice<'_>) -> String {
    let mut out = String::with_capacity(line.len_chars());
    let mut col = 0;
    for c in line.chars() {
        if c == '\t' {
            let n = TAB_WIDTH - col % TAB_WIDTH;
            out.extend(std::iter::repeat_n(' ', n));
            col += n;
        } else {
            out.push(c);
            col += 1;
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CharClass {
    Word,
    Space,
    Newline,
    Punct,
}

fn char_class(c: char) -> CharClass {
    if c == '\n' {
        CharClass::Newline
    } else if c.is_whitespace() {
        CharClass::Space
    } else if c.is_alphanumeric() || c == '_' {
        CharClass::Word
    } else {
        CharClass::Punct
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(text: &str) -> Document {
        Document::from_text(text, None)
    }

    #[test]
    fn crlf_is_normalized_and_detected() {
        let d = doc("a\r\nb\r\n");
        assert_eq!(d.rope.to_string(), "a\nb\n");
        assert_eq!(d.line_ending, LineEnding::CrLf);
    }

    #[test]
    fn typing_is_grouped_into_one_undo_step() {
        let mut d = doc("");
        for c in "hello".chars() {
            d.insert_text(&c.to_string());
        }
        assert_eq!(d.rope.to_string(), "hello");
        assert!(d.is_dirty());
        d.undo();
        assert_eq!(d.rope.to_string(), "");
        assert!(!d.is_dirty());
        d.redo();
        assert_eq!(d.rope.to_string(), "hello");
    }

    #[test]
    fn newline_keeps_indent_and_expands_braces() {
        let mut d = doc("    fn x() {}");
        d.set_cursor(12, false); // between { and }
        d.insert_newline();
        assert_eq!(d.rope.to_string(), "    fn x() {\n        \n    }");
        assert_eq!(d.cursor_line_col(), (2, 9));
    }

    #[test]
    fn backspace_removes_indent_stop() {
        let mut d = doc("        x");
        d.set_cursor(8, false);
        d.backspace(false);
        assert_eq!(d.rope.to_string(), "    x");
    }

    #[test]
    fn word_movement() {
        let mut d = doc("let foo_bar = 1;");
        d.set_cursor(0, false);
        d.move_right(false, true);
        assert_eq!(d.selection.head, 3);
        d.move_right(false, true);
        assert_eq!(d.selection.head, 11);
        d.move_left(false, true);
        assert_eq!(d.selection.head, 4);
    }

    #[test]
    fn vertical_movement_keeps_column() {
        let mut d = doc("abcdef\nab\nabcdef");
        d.set_cursor(5, false);
        d.move_vertical(1, false);
        assert_eq!(d.cursor_line_col(), (2, 3));
        d.move_vertical(1, false);
        assert_eq!(d.cursor_line_col(), (3, 6));
    }

    #[test]
    fn tabs_expand_to_visual_columns() {
        let d = doc("\tab");
        assert_eq!(d.visual_col(0, 1), 4);
        assert_eq!(d.offset_for_visual_col(0, 4), 1);
        assert_eq!(d.offset_for_visual_col(0, 1), 0);
        assert_eq!(d.offset_for_visual_col(0, 3), 1);
        assert_eq!(display_line(d.line(0)), "    ab");
    }

    #[test]
    fn indent_and_dedent_lines() {
        let mut d = doc("a\nb\n");
        d.selection = Selection { anchor: 0, head: 3 };
        d.indent();
        assert_eq!(d.rope.to_string(), "    a\n    b\n");
        d.dedent();
        assert_eq!(d.rope.to_string(), "a\nb\n");
    }

    #[test]
    fn find_and_replace() {
        let mut d = Document::from_text("Foo foo food\nfoo_bar foo", None);
        assert_eq!(d.find_all("foo", false, false).len(), 5);
        assert_eq!(d.find_all("foo", true, false).len(), 4);
        let words = d.find_all("foo", false, true);
        assert_eq!(words, vec![(0, 3), (4, 7), (21, 24)]);
        assert_eq!(d.replace_ranges(&words, "x"), 3);
        assert_eq!(d.rope.to_string(), "x x food\nfoo_bar x");
        d.undo();
        assert_eq!(d.rope.to_string(), "Foo foo food\nfoo_bar foo");
        d.select_range(4, 7);
        d.replace_selection("bar");
        assert_eq!(d.rope.to_string(), "Foo bar food\nfoo_bar foo");
        assert!(d.find_all("", false, false).is_empty());
    }

    #[test]
    fn save_as_and_reload_from_disk() {
        let dir = std::env::temp_dir().join(format!("codepad-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.txt");

        let mut d = Document::new_untitled("Untitled-1".into());
        assert!(d.is_pristine_untitled());
        d.insert_text("hello");
        d.save_as(path.clone()).unwrap();
        assert!(!d.is_dirty());
        assert_eq!(d.file_name(), "a.txt");

        // Our own save is not reported as an outside change.
        assert_eq!(d.check_disk(), DiskChange::Unchanged);
        std::fs::write(&path, "hello world").unwrap();
        assert_eq!(d.check_disk(), DiskChange::Reloaded);
        assert_eq!(d.rope.to_string(), "hello world");
        assert!(!d.is_dirty());
        d.undo();
        assert_eq!(d.rope.to_string(), "hello");
        // Now there are unsaved changes, so a new outside change is a conflict.
        std::fs::write(&path, "other").unwrap();
        assert_eq!(d.check_disk(), DiskChange::Conflict);
        assert_eq!(d.rope.to_string(), "hello");
        std::fs::remove_file(&path).unwrap();
        assert_eq!(d.check_disk(), DiskChange::Missing);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cut_without_selection_takes_line() {
        let mut d = doc("one\ntwo\n");
        d.set_cursor(5, false);
        assert_eq!(d.cut().as_deref(), Some("two\n"));
        assert_eq!(d.rope.to_string(), "one\n");
    }
}
