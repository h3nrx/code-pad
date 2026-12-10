//! Main window: layout, shortcuts and app state.

use crate::config::{Config, MAX_FONT_SIZE, MIN_FONT_SIZE};
use crate::editor::{self, Document, document::DiskChange};
use crate::file_tree::{Node, TreeStyle};
use crate::find::{FindAction, FindBar};
use crate::fonts;
use crate::palette::{Choice, CommandItem, Palette};
use crate::session::{Session, SessionFile};
use crate::settings::SettingsWindow;
use crate::tabs::{self, TabAction};
use crate::theme::{self, Theme};
use crate::watcher::{self, FolderWatcher};
use crate::chrome::{self, RailItem};
use crate::icons::{self, Icon};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{self, Align2, Color32, Event, FontId, Id, InputState, Key, Rect, RichText, Sense, Stroke, pos2, vec2};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MESSAGE_TIME: Duration = Duration::from_secs(4);
/// How often the open files are written to the session file (when they changed).
const SESSION_SAVE_INTERVAL: Duration = Duration::from_secs(3);

pub struct CodePad {
    config: Config,
    /// Last saved state of `config`, to detect changes.
    saved_config: Config,
    tree: Option<Node>,
    watcher: Option<FolderWatcher>,
    /// Paths reported by the watcher, handled once things settle down.
    changed_paths: HashSet<PathBuf>,
    refresh_at: Option<Instant>,
    /// Open files, one per tab.
    docs: Vec<Document>,
    active: Option<usize>,
    /// Doc ids, most recently used last (decides which tab to show after closing one).
    recent: Vec<u64>,
    untitled_count: usize,
    tab_scroll: f32,
    focus_editor: bool,
    /// Doc shown last frame and when it appeared (for the tab switch fade).
    shown_doc: Option<(u64, Instant)>,
    /// Tab (doc id) waiting for "save changes?" before it closes.
    closing_tab: Option<u64>,
    /// Short notice in the status bar (errors, "Saved").
    message: Option<(String, Instant)>,
    /// The "unsaved changes" dialog is open.
    confirm_close: bool,
    /// Set once the user agreed to close, so the next close request goes through.
    allow_close: bool,
    window_title: String,
    settings: SettingsWindow,
    /// Fonts the user can choose from (looked up once at startup).
    fonts: Vec<&'static str>,
    /// What is currently applied to egui, to notice config changes.
    applied: Applied,
    find: FindBar,
    palette: Palette,
    /// Last session written to disk, and when it was last checked.
    saved_session: Session,
    session_checked: Instant,
    /// The editor sheet, and the tabs growing out of the two sheets.
    editor_rect: Rect,
    editor_hump: Option<chrome::Hump>,
    sidebar_hump: Option<chrome::Hump>,
    /// The folder menu: when it opened and the tab it hangs from.
    folder_menu: Option<(Instant, Rect)>,
    /// Since when the start page is showing (it types itself in).
    welcome_since: Option<Instant>,
}

#[derive(PartialEq)]
struct Applied {
    theme: usize,
    font_size: f32,
    editor_font: String,
}

impl CodePad {
    pub fn new(cc: &eframe::CreationContext<'_>, config: Config) -> Self {
        crate::altgr::install(cc);
        crate::window_frame::style(cc);
        editor::highlight::preload();
        // Ctrl+Plus/Minus zoom the editor font instead of the whole UI.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);

        let mut app = Self {
            saved_config: config.clone(),
            config,
            tree: None,
            watcher: None,
            changed_paths: HashSet::new(),
            refresh_at: None,
            docs: Vec::new(),
            active: None,
            recent: Vec::new(),
            untitled_count: 0,
            tab_scroll: 0.0,
            focus_editor: false,
            shown_doc: None,
            closing_tab: None,
            message: None,
            confirm_close: false,
            allow_close: false,
            window_title: String::new(),
            settings: SettingsWindow::default(),
            fonts: fonts::available(),
            applied: Applied { theme: 0, font_size: 0.0, editor_font: String::new() },
            find: FindBar::default(),
            palette: Palette::default(),
            saved_session: Session::default(),
            session_checked: Instant::now(),
            editor_rect: Rect::NOTHING,
            editor_hump: None,
            sidebar_hump: None,
            folder_menu: None,
            welcome_since: None,
        };
        app.apply_appearance(&cc.egui_ctx);
        if let Some(folder) = app.config.last_folder.clone().filter(|p| p.is_dir()) {
            app.set_folder(&cc.egui_ctx, &folder);
        }
        if app.config.restore_session {
            app.restore_session(Session::load());
        }
        app
    }

    // ------------------------------------------------------------------
    // Session
    // ------------------------------------------------------------------

    fn restore_session(&mut self, session: Session) {
        let mut active = None;
        for (i, file) in session.files.iter().enumerate() {
            let Ok(mut doc) = Document::open(&file.path) else { continue };
            doc.set_cursor(file.cursor, false);
            doc.scroll.y = file.scroll_y.max(0.0);
            doc.scroll_to_cursor = false;
            if session.active == Some(i) {
                active = Some(self.docs.len());
            }
            self.docs.push(doc);
        }
        if let Some(index) = active.or((!self.docs.is_empty()).then_some(0)) {
            self.activate(index);
        }
        self.saved_session = self.current_session();
    }

    fn current_session(&self) -> Session {
        let mut files = Vec::new();
        let mut active = None;
        for (i, doc) in self.docs.iter().enumerate() {
            let Some(path) = &doc.path else { continue };
            if self.active == Some(i) {
                active = Some(files.len());
            }
            files.push(SessionFile { path: path.clone(), cursor: doc.selection.head, scroll_y: doc.scroll.y.round() });
        }
        Session { files, active }
    }

    /// Writes the session file if the open files (or their positions) changed.
    fn save_session(&mut self, force: bool) {
        if !force && self.session_checked.elapsed() < SESSION_SAVE_INTERVAL {
            return;
        }
        self.session_checked = Instant::now();
        let session = if self.config.restore_session { self.current_session() } else { Session::default() };
        if session != self.saved_session {
            session.save();
            self.saved_session = session;
        }
    }

    fn theme(&self) -> &'static Theme {
        theme::by_name(&self.config.theme)
    }

    /// Re-applies theme, sizes and fonts when the settings changed.
    fn apply_appearance(&mut self, ctx: &egui::Context) {
        let theme = self.theme();
        let wanted = Applied {
            theme: theme as *const Theme as usize,
            font_size: self.config.font_size,
            editor_font: self.config.editor_font.clone(),
        };
        if wanted == self.applied {
            return;
        }
        if wanted.theme != self.applied.theme || wanted.font_size != self.applied.font_size {
            theme.apply(ctx, self.config.font_size);
        }
        if wanted.editor_font != self.applied.editor_font {
            fonts::apply(ctx, &self.config.editor_font);
        }
        self.applied = wanted;
    }

    fn zoom(&mut self, factor: f32) {
        let size = (self.config.editor_font_size * factor).round().clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        self.config.editor_font_size = size;
    }

    fn active_doc(&self) -> Option<&Document> {
        self.active.and_then(|i| self.docs.get(i))
    }

    fn show_message(&mut self, text: impl Into<String>) {
        self.message = Some((text.into(), Instant::now()));
    }

    fn open_folder_dialog(&mut self, ctx: &egui::Context) {
        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
            self.set_folder(ctx, &folder);
        }
    }

    fn set_folder(&mut self, ctx: &egui::Context, folder: &Path) {
        self.tree = Some(Node::new(folder));
        self.watcher = FolderWatcher::new(folder, ctx.clone());
        self.changed_paths.clear();
        self.config.last_folder = Some(folder.to_path_buf());
        self.config.recent_folders.retain(|f| f != folder);
        self.config.recent_folders.insert(0, folder.to_path_buf());
        self.config.recent_folders.truncate(6);
    }

    // ------------------------------------------------------------------
    // Tabs
    // ------------------------------------------------------------------

    fn activate(&mut self, index: usize) {
        let Some(doc) = self.docs.get(index) else { return };
        let id = doc.id;
        self.active = Some(index);
        self.recent.retain(|&r| r != id);
        self.recent.push(id);
        self.focus_editor = true;
    }

    fn open_file(&mut self, path: &Path) {
        if let Some(index) = self.docs.iter().position(|d| d.path.as_deref() == Some(path)) {
            self.activate(index);
            return;
        }
        match Document::open(path) {
            Ok(doc) => {
                // An empty, untouched "Untitled" tab gets replaced instead of piling up.
                match self.active.filter(|&i| self.docs[i].is_pristine_untitled()) {
                    Some(index) => {
                        let old_id = self.docs[index].id;
                        self.recent.retain(|&r| r != old_id);
                        self.docs[index] = doc;
                        self.activate(index);
                    }
                    None => {
                        // New tabs open right next to the current one.
                        let index = self.active.map_or(self.docs.len(), |i| i + 1);
                        self.docs.insert(index, doc);
                        self.activate(index);
                    }
                }
            }
            Err(err) => self.show_message(err),
        }
    }

    fn new_file(&mut self) {
        self.untitled_count += 1;
        let doc = Document::new_untitled(format!("Untitled-{}", self.untitled_count));
        let index = self.active.map_or(self.docs.len(), |i| i + 1);
        self.docs.insert(index, doc);
        self.activate(index);
    }

    /// Closes a tab, asking first if it has unsaved changes (unless `force`).
    fn close_tab(&mut self, index: usize, force: bool) {
        let Some(doc) = self.docs.get(index) else { return };
        if doc.is_dirty() && !force {
            self.closing_tab = Some(doc.id);
            return;
        }
        let id = doc.id;
        let active_id = self.active.map(|i| self.docs[i].id);
        self.docs.remove(index);
        self.recent.retain(|&r| r != id);

        self.active = if active_id == Some(id) {
            // Show the most recently used tab that is still open, or else the
            // neighbour (tabs restored from the last session have no history yet).
            self.recent
                .last()
                .and_then(|r| self.docs.iter().position(|d| d.id == *r))
                .or_else(|| (!self.docs.is_empty()).then(|| index.min(self.docs.len() - 1)))
        } else {
            active_id.and_then(|a| self.docs.iter().position(|d| d.id == a))
        };
        if let Some(index) = self.active {
            self.activate(index);
        }
    }

    /// Drag and drop in the tab bar.
    fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.docs.len() || to >= self.docs.len() || from == to {
            return;
        }
        let active_id = self.active.map(|i| self.docs[i].id);
        let doc = self.docs.remove(from);
        self.docs.insert(to, doc);
        self.active = active_id.and_then(|id| self.docs.iter().position(|d| d.id == id));
    }

    fn cycle_tab(&mut self, step: isize) {
        let (Some(active), len) = (self.active, self.docs.len() as isize) else { return };
        if len > 1 {
            self.activate((active as isize + step).rem_euclid(len) as usize);
        }
    }

    // ------------------------------------------------------------------
    // Saving
    // ------------------------------------------------------------------

    /// Saves a tab; files without a path ask for one. Returns false if not saved.
    fn save_doc(&mut self, index: usize, ask_path: bool) -> bool {
        let Some(doc) = self.docs.get_mut(index) else { return false };
        let result = if doc.path.is_none() || ask_path {
            let mut dialog = rfd::FileDialog::new().set_file_name(doc.file_name());
            let dir = doc.path.as_ref().and_then(|p| p.parent().map(Path::to_path_buf));
            if let Some(dir) = dir.or_else(|| self.config.last_folder.clone()) {
                dialog = dialog.set_directory(dir);
            }
            match dialog.save_file() {
                Some(path) => doc.save_as(path),
                None => return false,
            }
        } else {
            doc.save()
        };
        let name = doc.file_name();
        match result {
            Ok(()) => {
                self.show_message(format!("Saved {name}"));
                true
            }
            Err(err) => {
                self.show_message(format!("{name}: {err}"));
                false
            }
        }
    }

    /// Saves every changed file. Returns false if any of them was not saved.
    fn save_all(&mut self) -> bool {
        let dirty: Vec<usize> = (0..self.docs.len()).filter(|&i| self.docs[i].is_dirty()).collect();
        dirty.into_iter().fold(true, |ok, i| self.save_doc(i, false) && ok)
    }

    // ------------------------------------------------------------------
    // Files changed outside of Code Pad
    // ------------------------------------------------------------------

    fn handle_disk_changes(&mut self, ctx: &egui::Context) {
        if let Some(watcher) = &self.watcher {
            let paths = watcher.changed_paths();
            if !paths.is_empty() {
                self.changed_paths.extend(paths);
                self.refresh_at = Some(Instant::now() + watcher::SETTLE_TIME);
            }
        }
        let Some(at) = self.refresh_at else { return };
        let now = Instant::now();
        if now < at {
            ctx.request_repaint_after(at - now);
            return;
        }
        self.refresh_at = None;
        let changed = std::mem::take(&mut self.changed_paths);

        // Rebuild the tree; folders stay expanded because egui remembers that by path.
        if let Some(tree) = &self.tree {
            self.tree = Some(Node::new(&tree.path.clone()));
        }

        let mut notices = Vec::new();
        for doc in self.docs.iter_mut().filter(|d| d.path.as_ref().is_some_and(|p| changed.contains(p))) {
            match doc.check_disk() {
                DiskChange::Reloaded => notices.push(format!("Reloaded {} (changed on disk)", doc.file_name())),
                DiskChange::Conflict => {
                    notices.push(format!("{} changed on disk — your unsaved version is kept", doc.file_name()))
                }
                DiskChange::Missing => notices.push(format!("{} was deleted on disk", doc.file_name())),
                DiskChange::Unchanged => {}
            }
        }
        if let Some(last) = notices.pop() {
            self.show_message(last);
        }
    }

    fn cycle_theme(&mut self) {
        self.config.theme = theme::next(&self.config.theme).name.clone();
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        // Dialogs open: leave the keys to them.
        if self.confirm_close || self.closing_tab.is_some() {
            return;
        }
        // Ctrl + mouse wheel zooms the editor font.
        let zoom = ctx.input(|i| i.zoom_delta());
        if zoom != 1.0 && !self.settings.open {
            self.config.editor_font_size =
                (self.config.editor_font_size * zoom).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        }
        let mut pressed = Vec::new();
        ctx.input_mut(|i| {
            for shortcut in SHORTCUTS {
                if take_shortcut(i, shortcut) {
                    pressed.push(shortcut.action);
                }
            }
        });
        // F3 / Shift+F3: next / previous search match.
        let (f3, shift_f3) = ctx.input_mut(|i| {
            (i.consume_key(egui::Modifiers::NONE, Key::F3), i.consume_key(egui::Modifiers::SHIFT, Key::F3))
        });
        if f3 || shift_f3 {
            pressed.push(if shift_f3 { Action::FindPrev } else { Action::FindNext });
        }
        // Esc closes the find bar (the settings window and palette handle Esc themselves).
        if self.find.open
            && !self.settings.open
            && !self.palette.open
            && ctx.input(|i| i.key_pressed(Key::Escape))
        {
            self.find.close();
            self.focus_editor = true;
        }
        for action in pressed {
            self.run(ctx, action);
        }
    }

    fn run(&mut self, ctx: &egui::Context, action: Action) {
        {
            match action {
                Action::ToggleSidebar => self.config.sidebar_visible = !self.config.sidebar_visible,
                Action::OpenFolder => self.open_folder_dialog(ctx),
                Action::NewFile => self.new_file(),
                Action::Save => {
                    if let Some(i) = self.active {
                        self.save_doc(i, false);
                    }
                }
                Action::SaveAs => {
                    if let Some(i) = self.active {
                        self.save_doc(i, true);
                    }
                }
                Action::CloseTab => {
                    if let Some(i) = self.active {
                        self.close_tab(i, false);
                    }
                }
                Action::NextTab => self.cycle_tab(1),
                Action::PrevTab => self.cycle_tab(-1),
                Action::ZoomIn => self.zoom(1.1),
                Action::ZoomOut => self.zoom(1.0 / 1.1),
                Action::ZoomReset => self.config.editor_font_size = Config::default().editor_font_size,
                Action::Settings => self.settings.toggle(),
                Action::SaveAll => {
                    self.save_all();
                }
                Action::Find | Action::Replace => match self.active.and_then(|i| self.docs.get(i)) {
                    Some(doc) => self.find.open(Some(doc), matches!(action, Action::Replace)),
                    None => self.show_message("Open a file to search in it"),
                },
                Action::FindNext | Action::FindPrev => {
                    if let Some(doc) = self.active.and_then(|i| self.docs.get_mut(i)) {
                        if self.find.query.is_empty() {
                            self.find.open(Some(doc), false);
                        } else {
                            self.find.go(doc, matches!(action, Action::FindNext));
                        }
                    }
                }
                Action::QuickOpen => self.palette.open(self.tree.as_ref().map(|t| t.path.as_path()), ""),
                Action::CommandPalette => self.palette.open(None, ">"),
                Action::GoToLine => self.palette.open(None, ":"),
                Action::GoToTab(i) => {
                    if i < self.docs.len() {
                        self.activate(i);
                    }
                }
                Action::NextTheme => self.cycle_theme(),
                Action::SetTheme(i) => {
                    if let Some(t) = theme::all().get(i) {
                        self.config.theme = t.name.clone();
                    }
                }
                Action::ToggleAnimations => {
                    self.config.effects.enabled = !self.config.effects.enabled;
                    let state = if self.config.effects.enabled { "on" } else { "off" };
                    self.show_message(format!("Animations {state}"));
                }
                Action::ToggleSession => {
                    self.config.restore_session = !self.config.restore_session;
                    let state = if self.config.restore_session { "on" } else { "off" };
                    self.show_message(format!("Reopen files on start {state}"));
                }
            }
        }
    }

    /// Everything the command palette offers, in display order.
    fn commands() -> Vec<(Action, CommandItem)> {
        let item = |action, name: &str, keys| (action, CommandItem { name: name.to_string(), keys });
        let mut list = vec![
            item(Action::QuickOpen, "Go to File…", "Ctrl+P"),
            item(Action::GoToLine, "Go to Line…", "Ctrl+G"),
            item(Action::NewFile, "File: New File", "Ctrl+N"),
            item(Action::OpenFolder, "File: Open Folder…", "Ctrl+O"),
            item(Action::Save, "File: Save", "Ctrl+S"),
            item(Action::SaveAs, "File: Save As…", "Ctrl+Shift+S"),
            item(Action::SaveAll, "File: Save All", ""),
            item(Action::CloseTab, "File: Close Tab", "Ctrl+W"),
            item(Action::Find, "Edit: Find", "Ctrl+F"),
            item(Action::Replace, "Edit: Replace", "Ctrl+H"),
            item(Action::FindNext, "Edit: Find Next", "F3"),
            item(Action::FindPrev, "Edit: Find Previous", "Shift+F3"),
            item(Action::ToggleSidebar, "View: Toggle Sidebar", "Ctrl+B"),
            item(Action::NextTab, "View: Next Tab", "Ctrl+Tab"),
            item(Action::PrevTab, "View: Previous Tab", "Ctrl+Shift+Tab"),
            item(Action::ZoomIn, "View: Zoom In", "Ctrl++"),
            item(Action::ZoomOut, "View: Zoom Out", "Ctrl+-"),
            item(Action::ZoomReset, "View: Reset Zoom", "Ctrl+0"),
            item(Action::NextTheme, "Theme: Next Theme", ""),
        ];
        for (i, t) in theme::all().iter().enumerate() {
            list.push(item(Action::SetTheme(i), &format!("Theme: {}", t.name), ""));
        }
        list.extend([
            item(Action::ToggleAnimations, "Preferences: Toggle Animations", ""),
            item(Action::ToggleSession, "Preferences: Toggle Reopen Files on Start", ""),
            item(Action::Settings, "Preferences: Open Settings", "Ctrl+,"),
        ]);
        list
    }

    /// Runs what was picked in the palette.
    fn palette_ui(&mut self, ctx: &egui::Context) {
        if !self.palette.open {
            return;
        }
        let commands = Self::commands();
        let items: Vec<CommandItem> =
            commands.iter().map(|(_, c)| CommandItem { name: c.name.clone(), keys: c.keys }).collect();
        let recent: Vec<PathBuf> = self
            .recent
            .iter()
            .filter_map(|id| self.docs.iter().find(|d| d.id == *id).and_then(|d| d.path.clone()))
            .collect();
        self.palette.anim = self.config.anim_time(0.18);
        let choice = self.palette.ui(ctx, self.theme(), &items, &recent, self.editor_rect);
        if !self.palette.open {
            self.focus_editor = true;
        }
        match choice {
            Some(Choice::File(path)) => self.open_file(&path),
            Some(Choice::Command(i)) => {
                if let Some((action, _)) = commands.get(i) {
                    self.run(ctx, *action);
                }
            }
            Some(Choice::Line(line, col)) => {
                if let Some(doc) = self.active.and_then(|i| self.docs.get_mut(i)) {
                    let line = (line - 1).min(doc.len_lines() - 1);
                    let pos = doc.pos_at(line, col.unwrap_or(1).saturating_sub(1));
                    doc.select_range(pos, pos);
                } else {
                    self.show_message("Open a file first");
                }
            }
            None => {}
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let mut parts = Vec::new();
        if let Some(doc) = self.active_doc() {
            let dirty = if doc.is_dirty() { "● " } else { "" };
            parts.push(format!("{dirty}{}", doc.file_name()));
        }
        if let Some(tree) = &self.tree {
            parts.push(tree.name.clone());
        }
        parts.push("Code Pad".into());
        let title = parts.join(" — ");
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }

    /// Stops the window from closing while files have unsaved changes.
    fn handle_close_request(&mut self, ctx: &egui::Context) {
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if close_requested && !self.allow_close && self.docs.iter().any(Document::is_dirty) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_close = true;
        } else if close_requested {
            self.save_session(true);
        }
    }

    fn close_dialog(&mut self, ctx: &egui::Context) {
        if !self.confirm_close {
            return;
        }
        let theme = self.theme();
        let dirty: Vec<String> = self.docs.iter().filter(|d| d.is_dirty()).map(Document::file_name).collect();
        if dirty.is_empty() {
            // Everything got saved in the meantime (e.g. with Ctrl+S).
            self.confirm_close = false;
            return;
        }
        let modal = egui::Modal::new(egui::Id::unique("confirm_close")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(RichText::new("Unsaved changes").size(self.config.font_size * 1.3).strong());
            ui.add_space(6.0);
            ui.label(RichText::new(dirty.join(", ")).color(theme.text_dim));
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let save = egui::Button::new(RichText::new("Save all").color(theme.bg).strong()).fill(theme.accent);
                if ui.add(save).clicked() && self.save_all() {
                    self.allow_close = true;
                }
                if ui.add(egui::Button::new("Don't save").fill(theme.surface)).clicked() {
                    self.allow_close = true;
                }
                if ui.add(egui::Button::new("Cancel").fill(theme.surface)).clicked() {
                    self.confirm_close = false;
                }
            });
        });
        if modal.should_close() {
            self.confirm_close = false;
        }
        if self.allow_close {
            self.confirm_close = false;
            self.save_session(true);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// "Save changes?" before closing a single tab.
    fn close_tab_dialog(&mut self, ctx: &egui::Context) {
        let Some(id) = self.closing_tab else { return };
        let Some(index) = self.docs.iter().position(|d| d.id == id) else {
            self.closing_tab = None;
            return;
        };
        let theme = self.theme();
        let name = self.docs[index].file_name();
        let mut choice = None;
        let modal = egui::Modal::new(egui::Id::unique("confirm_close_tab")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(RichText::new(format!("Save changes to {name}?")).size(self.config.font_size * 1.3).strong());
            ui.add_space(6.0);
            ui.label(RichText::new("Your changes will be lost if you don't save them.").color(theme.text_dim));
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let save = egui::Button::new(RichText::new("Save").color(theme.bg).strong()).fill(theme.accent);
                if ui.add(save).clicked() {
                    choice = Some(true);
                }
                if ui.add(egui::Button::new("Don't save").fill(theme.surface)).clicked() {
                    choice = Some(false);
                }
                if ui.add(egui::Button::new("Cancel").fill(theme.surface)).clicked() {
                    self.closing_tab = None;
                }
            });
        });
        if modal.should_close() {
            self.closing_tab = None;
        }
        match choice {
            Some(true) => {
                self.closing_tab = None;
                if self.save_doc(index, false) {
                    self.close_tab(index, true);
                }
            }
            Some(false) => {
                self.closing_tab = None;
                self.close_tab(index, true);
            }
            None => {}
        }
    }

    // ------------------------------------------------------------------
    // Window chrome
    // ------------------------------------------------------------------

    /// Where everything goes this frame. `open` is how far the sidebar is out (0 – 1).
    fn layout(&self, ctx: &egui::Context, open: f32) -> Layout {
        let c = ctx.content_rect();
        let top = c.top() + chrome::TITLE_H;
        let bottom = c.bottom() - chrome::STATUS_H;
        let left = c.left() + chrome::RAIL_W;
        let width = self.sidebar_width(ctx) * open;
        Layout {
            title: Rect::from_min_max(c.min, pos2(c.right(), top)),
            // The rail starts up in the title bar: its first icon sits level with the tabs.
            rail: Rect::from_min_max(pos2(c.left(), c.top() + chrome::TAB_TOP + 1.0), pos2(left, bottom)),
            status: Rect::from_min_max(pos2(c.left(), bottom), c.max),
            sidebar: (width > 2.0).then(|| Rect::from_min_max(pos2(left, top), pos2(left + width, bottom))),
            editor: Rect::from_min_max(pos2(left + width + chrome::GAP * open, top), pos2(c.right() - chrome::GAP, bottom)),
        }
    }

    /// The sidebar's width, kept within what the window allows.
    fn sidebar_width(&self, ctx: &egui::Context) -> f32 {
        let max = (ctx.content_rect().width() * 0.5).clamp(SIDEBAR_MIN, SIDEBAR_MAX);
        self.config.sidebar_width.clamp(SIDEBAR_MIN, max)
    }

    /// Dragging the gap between sidebar and editor sets the width in the same
    /// frame (no lag behind the mouse) and never snaps the sidebar shut.
    /// Double-click puts it back to the normal width.
    /// Returns how strongly to show the line in the gap (0 = not at all).
    fn sidebar_resize(&mut self, ui: &egui::Ui, layout: &Layout) -> f32 {
        let Some(sheet) = layout.sidebar.filter(|_| self.config.sidebar_visible) else { return 0.0 };
        let ctx = ui.ctx().clone();
        let handle = Rect::from_min_max(pos2(sheet.right(), sheet.top()), pos2(layout.editor.left(), sheet.bottom()));
        let id = Id::unique("sidebar_resize");
        let response = ui.interact(handle, id, Sense::click_and_drag());
        // Where on the gap the mouse went down (a drag is only noticed after
        // the mouse moved a little, so take the press point, not the current one).
        if response.drag_started()
            && let Some(p) = ctx.input(|i| i.pointer.press_origin())
        {
            ctx.data_mut(|d| d.insert_temp(id.with("grab"), p.x - sheet.right()));
        }
        if response.dragged()
            && let Some(p) = ctx.pointer_interact_pos()
        {
            let grab = ctx.data(|d| d.get_temp::<f32>(id.with("grab"))).unwrap_or(0.0);
            let max = (ctx.content_rect().width() * 0.5).clamp(SIDEBAR_MIN, SIDEBAR_MAX);
            self.config.sidebar_width = (p.x - grab - sheet.left()).clamp(SIDEBAR_MIN, max);
        }
        if response.double_clicked() {
            self.config.sidebar_width = SIDEBAR_DEFAULT;
        }
        let hot = response.hovered() || response.dragged();
        if hot {
            ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        ctx.animate_bool_with_time(id.with("hot"), hot, 0.12)
    }

    /// The accent line in the gap while it's hovered or dragged. Painted after
    /// the sheets, at the gap's new place, so a fast drag can't hide it.
    fn sidebar_resize_line(&self, ui: &egui::Ui, layout: &Layout, k: f32) {
        let Some(sheet) = layout.sidebar.filter(|_| k > 0.0) else { return };
        let gap = Rect::from_min_max(pos2(sheet.right(), sheet.top()), pos2(layout.editor.left(), sheet.bottom()));
        let line = Rect::from_center_size(gap.center(), vec2(2.0, (gap.height() - 24.0).max(0.0) * (0.8 + 0.2 * k)));
        ui.painter().rect_filled(line, 1.0, self.theme().accent.gamma_multiply(0.75 * k));
    }

    /// The folder tab over the sidebar, the file tabs over the editor and the
    /// window buttons.
    fn title_bar(&mut self, ui: &mut egui::Ui, layout: &Layout) {
        let ctx = ui.ctx().clone();
        let theme = self.theme();
        let anim = self.config.anim_time(0.18);
        let bar = layout.title;
        chrome::title_drag_area(ui, bar);

        self.sidebar_hump = layout.sidebar.and_then(|sheet| self.folder_tab(ui, bar, sheet));

        let right = (bar.right() - chrome::window_buttons_width() - 10.0).max(layout.editor.left() + 80.0);
        let area = Rect::from_min_max(pos2(layout.editor.left(), bar.top()), pos2(right, bar.bottom()));
        let options = tabs::TabBarOptions { font_size: self.config.font_size, anim_time: anim };
        let (action, hump) = tabs::show(ui, area, layout.editor, &self.docs, self.active, theme, &options, &mut self.tab_scroll);
        self.editor_hump = hump;
        match action {
            Some(TabAction::Activate(i)) => self.activate(i),
            Some(TabAction::Close(i)) => self.close_tab(i, false),
            Some(TabAction::New) => self.new_file(),
            Some(TabAction::Move(from, to)) => self.move_tab(from, to),
            None => {}
        }

        match chrome::window_buttons(ui, bar, theme, anim * 0.6) {
            Some(chrome::WindowAction::Minimize) => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
            Some(chrome::WindowAction::ToggleMaximize) => chrome::toggle_maximize(&ctx),
            Some(chrome::WindowAction::Close) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            None => {}
        }
    }

    /// The tab on top of the sidebar: the open folder. Click it to switch folders.
    fn folder_tab(&mut self, ui: &mut egui::Ui, bar: Rect, sheet: Rect) -> Option<chrome::Hump> {
        let ctx = ui.ctx().clone();
        let theme = self.theme();
        let painter = ui.painter().with_clip_rect(ctx.content_rect());
        let font = FontId::proportional(self.config.font_size * 0.93);
        let top = bar.top() + chrome::TAB_TOP;
        let cy = (top + sheet.top()) / 2.0;
        let has_folder = self.tree.is_some();
        let name = self.tree.as_ref().map_or_else(|| "No folder".to_string(), |t| t.name.clone());

        // Icon, name and a small arrow; the name is cut when the sidebar is narrow.
        let chrome_w = 14.0 + 16.0 + 9.0 + 12.0 + 10.0 + 14.0;
        let full_w = self.sidebar_width(&ctx);
        let name = chrome::fit_end(&painter, &name, &font, full_w - chrome_w - 8.0);
        let name_w = painter.layout_no_wrap(name.clone(), font.clone(), theme.text).size().x;
        let target = sheet.left() + chrome_w + name_w;
        let (x0, x1) = chrome::spring_edges(&ctx, Id::unique("folder_hump"), sheet.left(), { use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher}; BuildHasherDefault::<DefaultHasher>::default().hash_one(&name) }, sheet.left(), target, self.config.anim_time(0.18));
        let hump = chrome::Hump { x0, x1: x1.min(sheet.right()), top };
        chrome::paint_hump(&painter, sheet, &hump, theme.panel, theme.canvas);

        let tab = Rect::from_min_max(pos2(hump.x0, top), pos2(hump.x1, sheet.top()));
        let response = ui.interact(tab, Id::unique("folder_tab"), Sense::click());
        let menu_open = self.folder_menu.is_some();
        let hover = ctx.animate_bool_with_time(response.id, response.hovered() || menu_open, 0.12);
        let clip = painter.with_clip_rect(tab);
        if hover > 0.0 {
            let bg = Rect::from_min_max(pos2(tab.left() + 5.0, tab.top() + 4.0), pos2(tab.right() - 5.0, tab.bottom() - 5.0));
            clip.rect_filled(bg, 7.0, theme.surface.gamma_multiply(0.7 * hover));
        }
        let x = tab.left() + 14.0;
        let icon_color = if has_folder { theme.accent } else { theme.text_dim };
        icons::paint(&clip, icons::icon_rect(pos2(x + 8.0, cy), 16.0), Icon::Folder, icon_color);
        let text_color = if has_folder { theme.text } else { theme.text_dim };
        clip.text(pos2(x + 25.0, cy), Align2::LEFT_CENTER, &name, font, text_color);
        let arrow = chrome::lerp(theme.text_dim, theme.text, hover);
        icons::chevron(&clip, pos2(tab.right() - 19.0, cy + 1.0), 8.0, 1.0, arrow);
        if response.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let response = if menu_open {
            response
        } else {
            let tip = match &self.tree {
                Some(tree) => format!("{}\nClick to open another folder", tree.path.display()),
                None => "Open a folder".to_string(),
            };
            response.on_hover_text(tip)
        };
        if response.clicked() {
            self.folder_menu = if menu_open { None } else { Some((Instant::now(), tab)) };
        }
        Some(hump)
    }

    /// The little menu under the folder tab: open a folder, recent folders, close.
    fn folder_menu_ui(&mut self, ctx: &egui::Context) {
        let Some((opened, anchor)) = self.folder_menu else { return };
        let theme = self.theme();
        let t = chrome::ease_in(opened.elapsed().as_secs_f32(), self.config.anim_time(0.16));
        if t < 1.0 {
            ctx.request_repaint();
        }
        let current = self.tree.as_ref().map(|tree| tree.path.clone());
        let recent: Vec<PathBuf> = self
            .config
            .recent_folders
            .iter()
            .filter(|p| p.is_dir() && Some(*p) != current.as_ref())
            .take(6)
            .cloned()
            .collect();
        let size = self.config.font_size;
        let mut pick = None;
        let frame = egui::Frame::new()
            .fill(theme.panel)
            .stroke(Stroke::new(1.0, theme.border))
            .corner_radius(10)
            .inner_margin(6)
            .shadow(egui::Shadow { offset: [0, 12], blur: 32, spread: 0, color: Color32::from_black_alpha(if theme.dark { 120 } else { 40 }) });
        let area = egui::Area::new(Id::unique("folder_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(anchor.left(), anchor.bottom() + 6.0 - 6.0 * (1.0 - t)))
            .show(ctx, |ui| {
                ui.multiply_opacity(t);
                frame.show(ui, |ui| {
                    ui.set_width(300.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    if menu_row(ui, Icon::Folder, "Open folder…", None, Some("Ctrl+O"), theme, size).clicked() {
                        pick = Some(FolderPick::Open);
                    }
                    if !recent.is_empty() {
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.add_space(10.0);
                            ui.label(RichText::new("Recent").size(size * 0.82).color(theme.text_dim));
                        });
                        for folder in &recent {
                            let name = folder.file_name().map_or_else(|| folder.display().to_string(), |n| n.to_string_lossy().into_owned());
                            let parent = folder.parent().map(|p| p.display().to_string());
                            if menu_row(ui, Icon::Folder, &name, parent.as_deref(), None, theme, size).clicked() {
                                pick = Some(FolderPick::Recent(folder.clone()));
                            }
                        }
                    }
                    if current.is_some() {
                        ui.add_space(4.0);
                        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                        ui.painter().hline(line.x_range(), line.center().y, Stroke::new(1.0, theme.border));
                        ui.add_space(4.0);
                        if menu_row(ui, Icon::Close, "Close folder", None, None, theme, size).clicked() {
                            pick = Some(FolderPick::Close);
                        }
                    }
                });
            });

        let rect = area.response.rect;
        let outside = ctx.input(|i| {
            i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p) && !anchor.contains(p))
        });
        if outside || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.folder_menu = None;
        }
        if let Some(pick) = pick {
            self.folder_menu = None;
            match pick {
                FolderPick::Open => self.open_folder_dialog(ctx),
                FolderPick::Recent(folder) => {
                    self.set_folder(ctx, &folder);
                    self.config.sidebar_visible = true;
                }
                FolderPick::Close => {
                    self.tree = None;
                    self.watcher = None;
                    self.config.last_folder = None;
                }
            }
        }
    }

    fn rail(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let theme = self.theme();
        let mut active = Vec::new();
        if self.config.sidebar_visible {
            active.push(RailItem::Files);
        }
        if self.find.open && self.active_doc().is_some() {
            active.push(RailItem::Search);
        }
        if self.palette.open {
            active.push(RailItem::Commands);
        }
        if self.settings.open {
            active.push(RailItem::Settings);
        }
        // Find works inside a file, so it rests until one is open.
        let disabled: &[RailItem] = if self.active_doc().is_none() { &[RailItem::Search] } else { &[] };
        let ctx = ui.ctx().clone();
        match chrome::rail(ui, rect, theme, &active, disabled, self.config.anim_time(0.2)) {
            Some(RailItem::Files) => self.run(&ctx, Action::ToggleSidebar),
            Some(RailItem::Search) if self.find.open => {
                self.find.close();
                self.focus_editor = true;
            }
            Some(RailItem::Search) => self.run(&ctx, Action::Find),
            // A second click closes the palette again (the press that started
            // this click may already have closed it).
            Some(RailItem::Commands) if self.palette.open || self.palette.dismissed => {
                self.palette.close();
                self.focus_editor = true;
            }
            Some(RailItem::Commands) => self.run(&ctx, Action::CommandPalette),
            Some(RailItem::Settings) => self.settings.toggle(),
            None => {}
        }
    }

    /// The line at the bottom: where the open file lives (or a notice) on the
    /// left, cursor and file facts and the theme on the right.
    fn status_line(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let theme = self.theme();
        let y = rect.center().y - 1.0;
        let size = self.config.font_size * 0.86;
        let painter = ui.painter().clone();
        let (dim, text) = (theme.text_dim, theme.text);

        // Right side, placed from right to left.
        let mut right = rect.right() - chrome::GAP - 2.0;
        let name = theme.name.clone();
        let theme_click = status_item(ui, &mut right, y, &[(&name, dim)], size, Some(theme.accent), "theme", true, theme);
        if theme_click.on_hover_text("Switch theme").clicked() {
            self.cycle_theme();
        }
        if let Some(doc) = self.active.and_then(|i| self.docs.get(i)) {
            let (line, col) = doc.cursor_line_col();
            let selected = doc.selection.end() - doc.selection.start();
            let mark = doc.path.as_deref().map(|p| icons::file_color(p, dim));
            status_item(ui, &mut right, y, &[("UTF-8", dim)], size, None, "encoding", false, theme);
            status_item(ui, &mut right, y, &[(doc.line_ending.label(), dim)], size, None, "eol", false, theme);
            status_item(ui, &mut right, y, &[(doc.language(), dim)], size, mark, "language", false, theme);
            let position = format!("Ln {line}, Col {col}");
            let selection = format!("  ({selected} selected)");
            let mut parts = vec![(position.as_str(), dim)];
            if selected > 0 {
                parts.push((selection.as_str(), theme.accent));
            }
            status_item(ui, &mut right, y, &parts, size, None, "position", false, theme);
        }

        // Left side: a notice for a few seconds, otherwise the file's path.
        let left = rect.left() + chrome::RAIL_W + 8.0;
        let room = right - left - 16.0;
        let font = FontId::proportional(size);
        if let Some((message, since)) = &self.message
            && since.elapsed() < MESSAGE_TIME
        {
            let age = since.elapsed();
            // Slides in, then fades out over the last second.
            let fade = (MESSAGE_TIME - age).as_secs_f32().min(1.0);
            let slide = (age.as_secs_f32() / 0.25).min(1.0);
            let dx = 8.0 * (1.0 - slide).powi(3);
            painter.circle_filled(pos2(left + 3.0 + dx, y), 3.0, theme.accent.gamma_multiply(fade));
            let message = chrome::fit_end(&painter, message, &font, room - 14.0);
            painter.text(pos2(left + 13.0 + dx, y), Align2::LEFT_CENTER, message, font, text.gamma_multiply(fade * slide));
            ui.ctx().request_repaint();
        } else if let Some(doc) = self.active_doc() {
            let parts = self.path_parts(doc);
            let build = |parts: &[String], cut: bool| {
                let mut job = LayoutJob::default();
                let fmt = |color: Color32| TextFormat { font_id: font.clone(), color, ..Default::default() };
                if cut {
                    job.append("…  /  ", 0.0, fmt(dim.gamma_multiply(0.6)));
                }
                for (i, part) in parts.iter().enumerate() {
                    let last = i + 1 == parts.len();
                    job.append(part, 0.0, fmt(if last { text.gamma_multiply(0.85) } else { dim }));
                    if !last {
                        job.append("  /  ", 0.0, fmt(dim.gamma_multiply(0.5)));
                    }
                }
                painter.layout_job(job)
            };
            // Leading folders go first when the path is too long.
            let mut start = 0;
            let mut galley = build(&parts, false);
            while galley.size().x > room && start + 1 < parts.len() {
                start += 1;
                galley = build(&parts[start..], true);
            }
            let clip = painter.with_clip_rect(Rect::from_min_max(pos2(left, rect.top()), pos2(left + room.max(0.0), rect.bottom())));
            clip.galley(pos2(left, y - galley.size().y / 2.0), galley, text);
        }
    }

    /// The open file's path for the status line: from the open folder down,
    /// or the last few parts when it lives somewhere else.
    fn path_parts(&self, doc: &Document) -> Vec<String> {
        let Some(path) = &doc.path else { return vec![doc.file_name()] };
        let root = self.tree.as_ref().map(|t| t.path.as_path());
        match root.and_then(|r| path.strip_prefix(r).ok().map(|rel| (r, rel))) {
            Some((root, rel)) => {
                let mut parts = vec![root.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())];
                parts.extend(rel.iter().map(|p| p.to_string_lossy().into_owned()));
                parts
            }
            None => {
                let all: Vec<String> = path.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                let skip = all.len().saturating_sub(3);
                all.into_iter().skip(skip).collect()
            }
        }
    }

    /// The sidebar sheet with the file tree. While it opens or closes, the
    /// content keeps its width and slides instead of getting squeezed.
    fn sidebar_sheet(&mut self, ui: &mut egui::Ui, sheet: Rect) {
        let theme = self.theme();
        let painter = ui.painter().clone();
        chrome::paint_sheet(&painter, sheet, self.sidebar_hump.as_ref(), theme.panel);
        let full_w = self.sidebar_width(ui.ctx());
        let inner = Rect::from_min_size(sheet.min + vec2(6.0, 8.0), vec2(full_w - 12.0, sheet.height() - 14.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.set_clip_rect(sheet.shrink(1.0));
            self.sidebar(ui);
        });
        chrome::sheet_outline(&painter, sheet, self.sidebar_hump.as_ref(), theme.border);
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let theme = self.theme();
        let font_size = self.config.font_size;
        // The tree highlights the active file and reports clicks through `selected`.
        let active_path = self.active_doc().and_then(|d| d.path.clone());
        let mut selected: Option<PathBuf> = active_path.clone();
        let dirty: HashSet<PathBuf> = self.docs.iter().filter(|d| d.is_dirty()).filter_map(|d| d.path.clone()).collect();
        let style = TreeStyle { theme, font_size, anim: self.config.anim_time(0.18), dirty: &dirty };
        let mut open_folder = false;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match &mut self.tree {
            Some(tree) => {
                tree.ui_root(ui, &mut selected, &style);
                ui.add_space(8.0);
            }
            None => {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No folder open").color(theme.text));
                    ui.add_space(2.0);
                    ui.label(RichText::new("Open one to see its files here.").size(font_size * 0.86).color(theme.text_dim));
                    ui.add_space(16.0);
                    let button = egui::Button::new(RichText::new("Open folder").color(theme.bg))
                        .fill(theme.accent)
                        .corner_radius(7)
                        .min_size(vec2(130.0, 30.0));
                    open_folder = ui.add(button).clicked();
                });
            }
        });
        if open_folder {
            self.open_folder_dialog(ui.ctx());
        }
        if selected != active_path
            && let Some(path) = selected
        {
            self.open_file(&path);
        }
    }

    /// The editor sheet: the start page or the open file.
    fn editor_sheet(&mut self, ui: &mut egui::Ui, sheet: Rect) {
        let theme = self.theme();
        let painter = ui.painter().clone();
        chrome::paint_sheet(&painter, sheet, self.editor_hump.as_ref(), theme.bg);
        self.editor_rect = sheet;
        let inner = sheet.shrink(1.0);
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.set_clip_rect(inner);
            self.editor_area(ui);
        });
        chrome::sheet_outline(&painter, sheet, self.editor_hump.as_ref(), theme.border);
    }

    /// Everything inside the editor sheet.
    fn editor_area(&mut self, ui: &mut egui::Ui) {
        let theme = self.theme();
        if self.active_doc().is_none() {
            self.welcome(ui);
            return;
        }
        self.welcome_since = None;
        ui.add_space(6.0);
        let Some(doc) = self.active.and_then(|i| self.docs.get_mut(i)) else { return };
        // Fade the text in when switching tabs.
        let since = match self.shown_doc {
            Some((id, at)) if id == doc.id => at,
            _ => {
                let now = Instant::now();
                self.shown_doc = Some((doc.id, now));
                now
            }
        };
        let fade = self.config.anim_time(0.16);
        if fade > 0.0 {
            let t = (since.elapsed().as_secs_f32() / fade).min(1.0);
            if t < 1.0 {
                ui.multiply_opacity(0.35 + 0.65 * (1.0 - (1.0 - t).powi(3)));
                ui.ctx().request_repaint();
            }
        }
        if self.find.open {
            self.find.update(doc);
        }
        let current_match = if self.find.open { self.find.current(doc) } else { None };
        let options = editor::view::EditorOptions {
            font_size: self.config.editor_font_size,
            effects: self.config.effect_options(),
            request_focus: std::mem::take(&mut self.focus_editor),
            // Typing goes to dialogs while they are open.
            keyboard: !self.settings.open && !self.palette.open && !self.confirm_close && self.closing_tab.is_none(),
            matches: if self.find.open { self.find.matches() } else { &[] },
            current_match,
        };
        let response = editor::view::show(ui, doc, theme, &options);
        if let Some(action) = self.find.ui(ui.ctx(), response.rect, doc, theme) {
            if let Some(notice) = self.find.apply(action, doc) {
                self.message = Some((notice, Instant::now()));
            }
            if action == FindAction::Close {
                self.focus_editor = true;
            }
        }
    }

    /// The start page, written as a small piece of code in the editor's own
    /// look: hover a line and the line band and cursor jump there, click it
    /// and it runs. It types itself in when it appears.
    fn welcome(&mut self, ui: &mut egui::Ui) {
        let theme = self.theme();
        let ctx = ui.ctx().clone();
        let rect = ui.max_rect();
        let painter = ui.painter_at(rect);
        let s = &theme.syntax;
        let since = *self.welcome_since.get_or_insert_with(Instant::now);
        let anim = self.config.anim_time(1.0);

        let version = env!("CARGO_PKG_VERSION");
        let short = version.rsplit_once('.').map_or(version, |(major_minor, _)| major_minor);
        let call = |name: &str| vec![(name.to_string(), s.function), ("();".to_string(), s.operator)];
        let mut lines = vec![
            WelcomeLine::text(format!("// Code Pad {short}"), s.comment),
            WelcomeLine::text(String::new(), s.comment),
            WelcomeLine::run(call("new_file"), "Ctrl+N", WelcomeRun::Action(Action::NewFile)),
            WelcomeLine::run(call("open_folder"), "Ctrl+O", WelcomeRun::Action(Action::OpenFolder)),
            WelcomeLine::run(call("go_to_file"), "Ctrl+P", WelcomeRun::Action(Action::QuickOpen)),
            WelcomeLine::run(call("all_commands"), "Ctrl+Shift+P", WelcomeRun::Action(Action::CommandPalette)),
            WelcomeLine::run(call("settings"), "Ctrl+,", WelcomeRun::Action(Action::Settings)),
        ];
        // Recent folders (not the one that is open already).
        let current = self.tree.as_ref().map(|t| t.path.clone());
        let recent: Vec<PathBuf> =
            self.config.recent_folders.iter().filter(|p| p.is_dir() && Some(*p) != current.as_ref()).take(4).cloned().collect();
        if !recent.is_empty() {
            lines.push(WelcomeLine::text(String::new(), s.comment));
            lines.push(WelcomeLine::text("// Recent folders".into(), s.comment));
            for folder in recent {
                let name = folder.file_name().map_or_else(|| folder.display().to_string(), |n| n.to_string_lossy().into_owned());
                let parent = folder.parent().map(|p| p.display().to_string()).unwrap_or_default();
                let code = vec![
                    ("open".to_string(), s.function),
                    ("(".to_string(), s.operator),
                    (format!("\"{name}\""), s.string),
                    (");".to_string(), s.operator),
                ];
                lines.push(WelcomeLine { code, note: Some(parent), run: Some(WelcomeRun::Folder(folder)) });
            }
        }

        // Geometry: a block of code centered in the sheet, with a gutter.
        let size = (self.config.editor_font_size * 1.15).clamp(14.0, 21.0);
        let font = FontId::monospace(size);
        let char_w = painter.layout_no_wrap("0000000000".into(), font.clone(), theme.text).size().x / 10.0;
        let line_h = (size * 1.8).round();
        let code_len = |l: &WelcomeLine| l.code.iter().map(|(t, _)| t.chars().count()).sum::<usize>();
        let note_col = lines.iter().filter(|l| l.note.is_some()).map(code_len).max().unwrap_or(0) + 3;
        let widest = lines
            .iter()
            .map(|l| if let Some(n) = &l.note { note_col + 3 + n.chars().count().min(36) } else { code_len(l) })
            .max()
            .unwrap_or(0);
        let gutter = char_w * 5.0;
        let block_w = gutter + widest as f32 * char_w;
        let left = (rect.center().x - block_w / 2.0).max(rect.left() + 12.0).round();
        let top = (rect.center().y - lines.len() as f32 * line_h / 2.0 - line_h * 0.5).max(rect.top() + 20.0).round();
        let code_x = left + gutter;
        let note_x = code_x + note_col as f32 * char_w;
        let band_right = (left + block_w + char_w * 2.0).min(rect.right() - 10.0);

        // Comments after the runnable lines: their shortcut or the folder's place.
        let notes: Vec<Option<String>> = lines
            .iter()
            .map(|l| {
                let note = l.note.as_ref()?;
                let room = rect.right() - 16.0 - note_x - 3.0 * char_w;
                chrome::fit_middle(&painter, note, &font, room).map(|n| format!("// {n}"))
            })
            .collect();

        // Typing in: lines start one after another, a few characters a frame.
        let elapsed = since.elapsed().as_secs_f32();
        let typed = |i: usize, len: usize| -> usize {
            if anim <= 0.0 {
                return len;
            }
            let t = elapsed - i as f32 * 0.05 * anim;
            ((t / (0.011 * anim)).max(0.0) as usize).min(len)
        };
        let total = |i: usize| code_len(&lines[i]) + notes[i].as_ref().map_or(0, |n| n.chars().count());
        let typing = (0..lines.len()).any(|i| typed(i, total(i)) < total(i));
        if typing {
            ctx.request_repaint();
        }

        // Which line is under the mouse.
        let mut hovered = None;
        let mut clicked = None;
        for (i, line) in lines.iter().enumerate() {
            if line.run.is_none() {
                continue;
            }
            let y = top + i as f32 * line_h;
            let row = Rect::from_min_max(pos2(left, y), pos2(band_right, y + line_h));
            let response = ui.interact(row, Id::unique(("welcome_line", i)), Sense::click());
            if response.hovered() {
                hovered = Some(i);
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if response.clicked() {
                clicked = Some(i);
            }
        }

        // The line band glides to the hovered line, like the editor's.
        let band_id = Id::unique("welcome_band");
        if let Some(i) = hovered {
            ctx.data_mut(|d| d.insert_temp(band_id, i));
        }
        let band_on = ctx.animate_bool_with_time(band_id.with("on"), hovered.is_some(), self.config.anim_time(0.14));
        if let Some(i) = hovered.or_else(|| ctx.data(|d| d.get_temp::<usize>(band_id))) {
            let y = chrome::animate(&ctx, band_id.with("y"), top + i as f32 * line_h, self.config.anim_time(0.12));
            if band_on > 0.0 {
                let band = Rect::from_min_max(pos2(left + 2.0, y + 1.0), pos2(band_right, y + line_h - 1.0));
                painter.rect_filled(band, 6.0, theme.accent.gamma_multiply(0.09 * band_on));
            }
        }

        let mut caret = None;
        for (i, line) in lines.iter().enumerate() {
            let y = top + i as f32 * line_h;
            let cy = y + line_h / 2.0;
            let number = (i + 1).to_string();
            if hovered == Some(i) {
                let block = Rect::from_min_max(pos2(left + 2.0, y + 4.0), pos2(left + gutter - char_w * 1.4, y + line_h - 4.0));
                painter.rect_filled(block, 4.0, theme.accent);
                painter.text(pos2(block.right() - char_w * 0.5, cy), Align2::RIGHT_CENTER, &number, font.clone(), theme.bg);
            } else {
                let x = left + gutter - char_w * 1.9;
                painter.text(pos2(x, cy), Align2::RIGHT_CENTER, &number, font.clone(), theme.text_dim.gamma_multiply(0.5));
            }

            let shown = typed(i, total(i));
            let mut budget = shown;
            let mut job = LayoutJob::default();
            for (text, color) in &line.code {
                let part: String = text.chars().take(budget).collect();
                budget -= part.chars().count();
                job.append(&part, 0.0, TextFormat::simple(font.clone(), *color));
            }
            let galley = painter.layout_job(job);
            let code_end = code_x + galley.size().x;
            painter.galley(pos2(code_x, cy - galley.size().y / 2.0), galley, theme.text);
            let mut end = code_end;
            if let Some(note) = &notes[i]
                && budget > 0
            {
                let part: String = note.chars().take(budget).collect();
                end = painter.text(pos2(note_x, cy), Align2::LEFT_CENTER, part, font.clone(), s.comment).right();
            }
            if typing && shown > 0 && shown < total(i) {
                caret = Some(pos2(end + 1.0, cy));
            } else if !typing && hovered == Some(i) {
                caret = Some(pos2(code_end + 1.0, cy));
            }
        }
        if let Some(at) = caret {
            // A plain on/off blink, like a real cursor.
            let now = ctx.input(|i| i.time);
            let on = typing || (now / 0.53) as i64 % 2 == 0;
            if on {
                painter.rect_filled(Rect::from_center_size(at + vec2(1.0, 0.0), vec2(2.0, size * 1.25)), 1.0, theme.accent);
            }
            if !typing {
                let next = 0.53 - (now % 0.53);
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(next));
            }
        }

        if let Some(run) = clicked.and_then(|i| lines[i].run.clone()) {
            match run {
                WelcomeRun::Action(action) => self.run(&ctx, action),
                WelcomeRun::Folder(folder) => {
                    self.set_folder(&ctx, &folder);
                    self.config.sidebar_visible = true;
                }
            }
        }
    }
}

/// Where everything goes this frame.
struct Layout {
    title: Rect,
    rail: Rect,
    status: Rect,
    /// The sidebar sheet (None while it is hidden).
    sidebar: Option<Rect>,
    editor: Rect,
}

const SIDEBAR_MIN: f32 = 180.0;
const SIDEBAR_MAX: f32 = 560.0;
const SIDEBAR_DEFAULT: f32 = 250.0;

/// What was picked in the folder menu.
enum FolderPick {
    Open,
    Recent(PathBuf),
    Close,
}

/// A line of the start page: code parts with their colors, an optional
/// comment after it, and what clicking it does.
struct WelcomeLine {
    code: Vec<(String, Color32)>,
    note: Option<String>,
    run: Option<WelcomeRun>,
}

impl WelcomeLine {
    fn text(text: String, color: Color32) -> Self {
        Self { code: vec![(text, color)], note: None, run: None }
    }

    fn run(code: Vec<(String, Color32)>, keys: &str, run: WelcomeRun) -> Self {
        Self { code, note: Some(keys.to_string()), run: Some(run) }
    }
}

#[derive(Clone)]
enum WelcomeRun {
    Action(Action),
    Folder(PathBuf),
}

/// A row in a small menu: icon, text, an optional dim detail and keys. Returns the click.
#[allow(clippy::too_many_arguments)]
fn menu_row(
    ui: &mut egui::Ui,
    icon: Icon,
    text: &str,
    detail: Option<&str>,
    keys: Option<&str>,
    theme: &Theme,
    size: f32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.1);
    let painter = ui.painter().with_clip_rect(rect);
    if hover > 0.0 {
        painter.rect_filled(rect, 6.0, theme.surface.gamma_multiply(hover));
    }
    let cy = rect.center().y;
    let icon_color = chrome::lerp(theme.text_dim, theme.accent, hover);
    icons::paint(&painter, icons::icon_rect(pos2(rect.left() + 18.0, cy), 15.0), icon, icon_color);
    let font = FontId::proportional(size * 0.95);
    let name = painter.text(pos2(rect.left() + 36.0, cy), Align2::LEFT_CENTER, text, font, theme.text);
    let mut right = rect.right() - 10.0;
    if let Some(keys) = keys {
        right = chrome::text(&painter, pos2(right, cy), Align2::RIGHT_CENTER, keys, size * 0.82, theme.text_dim).left() - 10.0;
    }
    if let Some(detail) = detail {
        let font = FontId::proportional(size * 0.8);
        if let Some(detail) = chrome::fit_middle(&painter, detail, &font, right - name.right() - 12.0) {
            painter.text(pos2(name.right() + 10.0, cy), Align2::LEFT_CENTER, detail, font, theme.text_dim.gamma_multiply(0.8));
        }
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// One item of the status line, placed left of `right`.
#[allow(clippy::too_many_arguments)]
fn status_item(
    ui: &egui::Ui,
    right: &mut f32,
    y: f32,
    parts: &[(&str, Color32)],
    size: f32,
    dot: Option<Color32>,
    id: &str,
    clickable: bool,
    theme: &Theme,
) -> egui::Response {
    let mut job = LayoutJob::default();
    for (text, color) in parts {
        job.append(text, 0.0, TextFormat { font_id: FontId::proportional(size), color: *color, ..Default::default() });
    }
    let galley = ui.painter().layout_job(job);
    let dot_w = if dot.is_some() { 12.0 } else { 0.0 };
    let w = galley.size().x + dot_w + 18.0;
    let rect = Rect::from_min_max(pos2(*right - w, y - 11.0), pos2(*right, y + 11.0));
    let sense = if clickable { Sense::click() } else { Sense::hover() };
    let response = ui.interact(rect, Id::unique(("status", id)), sense);
    let hover = if clickable { ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.12) } else { 0.0 };
    if hover > 0.0 {
        ui.painter().rect_filled(rect, 6.0, theme.surface.gamma_multiply(hover));
    }
    if clickable && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if let Some(color) = dot {
        ui.painter().circle_filled(pos2(rect.left() + 12.0, y), 3.5, color);
    }
    let pos = pos2(rect.left() + 9.0 + dot_w, y - galley.size().y / 2.0);
    if hover > 0.0 {
        ui.painter().galley_with_override_text_color(pos, galley, chrome::lerp(theme.text_dim, theme.text, hover));
    } else {
        ui.painter().galley(pos, galley, theme.text);
    }
    *right = rect.left();
    response
}

#[derive(Clone, Copy)]
enum Action {
    SaveAll,
    Find,
    Replace,
    FindNext,
    FindPrev,
    QuickOpen,
    CommandPalette,
    GoToLine,
    GoToTab(usize),
    NextTheme,
    SetTheme(usize),
    ToggleAnimations,
    ToggleSession,
    ToggleSidebar,
    OpenFolder,
    NewFile,
    Save,
    SaveAs,
    CloseTab,
    NextTab,
    PrevTab,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Settings,
}

struct Shortcut {
    shift: bool,
    key: Key,
    action: Action,
}

/// App-wide shortcuts, all with Ctrl.
const SHORTCUTS: &[Shortcut] = &[
    Shortcut { shift: false, key: Key::B, action: Action::ToggleSidebar },
    Shortcut { shift: false, key: Key::O, action: Action::OpenFolder },
    Shortcut { shift: false, key: Key::N, action: Action::NewFile },
    Shortcut { shift: false, key: Key::S, action: Action::Save },
    Shortcut { shift: true, key: Key::S, action: Action::SaveAs },
    Shortcut { shift: false, key: Key::W, action: Action::CloseTab },
    Shortcut { shift: false, key: Key::Tab, action: Action::NextTab },
    Shortcut { shift: true, key: Key::Tab, action: Action::PrevTab },
    Shortcut { shift: false, key: Key::PageDown, action: Action::NextTab },
    Shortcut { shift: false, key: Key::PageUp, action: Action::PrevTab },
    Shortcut { shift: false, key: Key::Plus, action: Action::ZoomIn },
    Shortcut { shift: false, key: Key::Equals, action: Action::ZoomIn },
    Shortcut { shift: true, key: Key::Equals, action: Action::ZoomIn },
    Shortcut { shift: false, key: Key::Minus, action: Action::ZoomOut },
    Shortcut { shift: false, key: Key::Num0, action: Action::ZoomReset },
    Shortcut { shift: false, key: Key::Comma, action: Action::Settings },
    Shortcut { shift: false, key: Key::F, action: Action::Find },
    Shortcut { shift: false, key: Key::H, action: Action::Replace },
    Shortcut { shift: false, key: Key::P, action: Action::QuickOpen },
    Shortcut { shift: true, key: Key::P, action: Action::CommandPalette },
    Shortcut { shift: false, key: Key::G, action: Action::GoToLine },
    Shortcut { shift: false, key: Key::Num1, action: Action::GoToTab(0) },
    Shortcut { shift: false, key: Key::Num2, action: Action::GoToTab(1) },
    Shortcut { shift: false, key: Key::Num3, action: Action::GoToTab(2) },
    Shortcut { shift: false, key: Key::Num4, action: Action::GoToTab(3) },
    Shortcut { shift: false, key: Key::Num5, action: Action::GoToTab(4) },
    Shortcut { shift: false, key: Key::Num6, action: Action::GoToTab(5) },
    Shortcut { shift: false, key: Key::Num7, action: Action::GoToTab(6) },
    Shortcut { shift: false, key: Key::Num8, action: Action::GoToTab(7) },
    Shortcut { shift: false, key: Key::Num9, action: Action::GoToTab(8) },
];

/// Removes a matching key press from the input. Unlike egui's `consume_key`, the
/// modifiers must match exactly, so Ctrl+Shift+S is not also Ctrl+S, and AltGr
/// (which Windows reports as Ctrl+Alt) never triggers a shortcut.
fn take_shortcut(input: &mut InputState, shortcut: &Shortcut) -> bool {
    let position = input.events.iter().position(|event| {
        matches!(event, Event::Key { key, pressed: true, modifiers, .. }
            if *key == shortcut.key && modifiers.command && modifiers.shift == shortcut.shift && !modifiers.alt)
    });
    position.map(|p| input.events.remove(p)).is_some()
}

impl eframe::App for CodePad {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        let text = crate::altgr::take_text();
        if !text.is_empty() {
            raw_input.events.push(egui::Event::Text(text));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_close_request(&ctx);
        self.handle_shortcuts(&ctx);
        self.handle_disk_changes(&ctx);
        self.apply_appearance(&ctx);
        let theme = self.theme();
        chrome::paint_canvas(&ctx, theme);
        chrome::resize_edges(&ctx);
        if ctx.input(|i| i.pointer.any_pressed()) {
            // A new click: forget that an earlier one closed the palette.
            self.palette.dismissed = false;
        }

        let open = self.config.anim_time(0.22);
        let open = chrome::smooth(ctx.animate_bool_with_time(Id::unique("sidebar_open"), self.config.sidebar_visible, open));
        let layout = self.layout(&ctx, open);
        let resize_line = self.sidebar_resize(ui, &layout);
        let layout = self.layout(&ctx, open);

        self.title_bar(ui, &layout);
        self.rail(ui, layout.rail);
        if let Some(sheet) = layout.sidebar {
            self.sidebar_sheet(ui, sheet);
        }
        self.editor_sheet(ui, layout.editor);
        self.sidebar_resize_line(ui, &layout, resize_line);
        self.status_line(ui, layout.status);

        self.folder_menu_ui(&ctx);
        self.palette_ui(&ctx);
        self.settings.show(&ctx, &mut self.config, &self.fonts);
        self.close_tab_dialog(&ctx);
        self.close_dialog(&ctx);
        self.update_title(&ctx);

        self.save_session(false);
        // Settings are written when they changed, but not in the middle of a drag.
        if self.config != self.saved_config && !ctx.input(|i| i.pointer.any_down()) {
            self.config.save();
            self.saved_config = self.config.clone();
        }
    }
}
