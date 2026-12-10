//! Quick open (Ctrl+P), command palette (Ctrl+Shift+P, or ">" in quick open)
//! and go to line (Ctrl+G, or ":" in quick open), all in one floating box.

use crate::file_tree::{SKIPPED_DIRS, TEMP_SUFFIX};
use crate::icons::{self, Icon};
use crate::theme::Theme;
use eframe::egui::{
    self, Align2, Color32, Context, FontId, Id, Key, Modifiers, Rect, Stroke, TextEdit, pos2,
    text::{CCursor, CCursorRange, LayoutJob, TextFormat},
    vec2,
};
use std::path::{Path, PathBuf};
use std::time::Instant;

const WIDTH: f32 = 600.0;
const ROW_HEIGHT: f32 = 32.0;
const ROW_GAP: f32 = 2.0;
const VISIBLE_ROWS: usize = 11;
const MAX_FILES: usize = 20_000;
const MAX_RESULTS: usize = 200;

/// A command as the palette shows it.
pub struct CommandItem {
    pub name: String,
    pub keys: &'static str,
}

pub enum Choice {
    File(PathBuf),
    /// Index into the command list that was passed in.
    Command(usize),
    /// 1-based line and optional column.
    Line(usize, Option<usize>),
}

#[derive(Default)]
pub struct Palette {
    pub open: bool,
    query: String,
    selected: usize,
    /// Files of the open folder: (relative path with `/`, absolute path).
    files: Vec<(String, PathBuf)>,
    focus: bool,
    /// The selection moved with the keyboard: scroll it into view.
    scroll_to_selected: bool,
    /// When the box was opened (for its entrance animation).
    opened: Option<Instant>,
    /// Seconds for the entrance animation (0 = effects off).
    pub anim: f32,
    /// The box was just closed by a click somewhere else. The button that
    /// opens it reads this, so that clicking it again closes instead of reopening.
    pub dismissed: bool,
}

enum Row {
    File { index: usize, positions: Vec<usize> },
    Command { index: usize, positions: Vec<usize> },
    Line(usize, Option<usize>),
    Hint(&'static str),
}

impl Palette {
    /// Opens the box with `prefix` typed in (`""`, `">"` or `":"`).
    pub fn open(&mut self, root: Option<&Path>, prefix: &str) {
        self.open = true;
        self.query = prefix.to_string();
        self.selected = 0;
        self.focus = true;
        self.opened = Some(Instant::now());
        self.files = root.map(scan_files).unwrap_or_default();
    }

    pub fn close(&mut self) {
        self.open = false;
        self.files.clear();
    }

    /// Draws the box over the top of `area` (the editor island) and sizes it to fit there.
    pub fn ui(&mut self, ctx: &Context, theme: &Theme, commands: &[CommandItem], recent: &[PathBuf], area: Rect) -> Option<Choice> {
        if !self.open {
            return None;
        }
        // Navigation keys belong to the list, not the text field.
        let (up, down, enter, escape) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if escape {
            self.close();
            return None;
        }

        let rows = self.rows(commands, recent);
        if down {
            self.selected = (self.selected + 1) % rows.len().max(1);
            self.scroll_to_selected = true;
        }
        if up {
            self.selected = (self.selected + rows.len().max(1) - 1) % rows.len().max(1);
            self.scroll_to_selected = true;
        }
        self.selected = self.selected.min(rows.len().saturating_sub(1));
        let mut chosen = enter.then_some(self.selected);

        // Fits inside the editor island: never wider than WIDTH, and the list
        // shows fewer rows when the window is short.
        let area = if area.is_positive() { area } else { ctx.content_rect() };
        let width = (area.width() - 56.0).min(WIDTH).max((area.width() - 16.0).min(260.0));
        let inner_w = width - 2.0;
        let max_rows = (((area.height() - 170.0) / (ROW_HEIGHT + ROW_GAP)).floor().max(3.0) as usize).min(VISIBLE_ROWS);
        let shown_rows = rows.len().clamp(1, max_rows);

        // Drops in from slightly above while fading in.
        let t = match self.opened {
            Some(at) if self.anim > 0.0 => (at.elapsed().as_secs_f32() / self.anim).min(1.0),
            _ => 1.0,
        };
        if t < 1.0 {
            ctx.request_repaint();
        }
        let eased = 1.0 - (1.0 - t).powi(3);
        let top = pos2(area.center().x, area.top() + 26.0 - 10.0 * (1.0 - eased));
        let (mode, tag) = if self.query.starts_with('>') {
            (Icon::Command, "Commands")
        } else if self.query.starts_with(':') {
            (Icon::ChevronRight, "Line")
        } else {
            (Icon::Search, "Files")
        };
        let frame = egui::Frame::new()
            .fill(theme.panel)
            .stroke(Stroke::new(1.0, theme.border))
            .corner_radius(10)
            .inner_margin(1)
            .shadow(egui::Shadow { offset: [0, 16], blur: 44, spread: 0, color: Color32::from_black_alpha(if theme.dark { 140 } else { 45 }) });

        let body = ctx.global_style().text_styles[&egui::TextStyle::Body].size;
        let small = body * 0.86;
        let area_response = egui::Area::new(Id::unique("palette"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_TOP)
            .fixed_pos(top)
            .show(ctx, |ui| {
                ui.multiply_opacity(eased);
                frame.show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

                    // Header: what you are searching, the text field, the mode on the right.
                    let (header, _) = ui.allocate_exact_size(vec2(inner_w, 48.0), egui::Sense::hover());
                    let painter = ui.painter().clone();
                    icons::paint(&painter, icons::icon_rect(pos2(header.left() + 21.0, header.center().y), 15.0), mode, theme.accent);
                    let tag_pos = pos2(header.right() - 16.0, header.center().y);
                    let tag = crate::chrome::text(&painter, tag_pos, Align2::RIGHT_CENTER, tag, small, theme.text_dim);

                    let id = Id::unique("palette_query");
                    let edit = TextEdit::singleline(&mut self.query)
                        .id(id)
                        .hint_text("Search files,  >  for commands,  :  for a line")
                        .frame(egui::Frame::NONE)
                        .margin(vec2(0.0, 0.0))
                        .desired_width(f32::INFINITY)
                        .font(FontId::proportional(body * 1.08));
                    let text_rect = Rect::from_min_max(
                        pos2(header.left() + 40.0, header.top() + 12.0),
                        pos2(tag.left() - 12.0, header.bottom() - 12.0),
                    );
                    let response = ui.put(text_rect, edit);
                    painter.hline(header.x_range(), header.bottom(), Stroke::new(1.0, theme.border));
                    if std::mem::take(&mut self.focus) {
                        response.request_focus();
                        // Cursor after the prefix.
                        if let Some(mut state) = TextEdit::load_state(ctx, id) {
                            let end = CCursor::new(self.query.chars().count());
                            state.cursor.set_char_range(Some(CCursorRange::one(end)));
                            state.store(ctx, id);
                        }
                    }
                    if response.changed() {
                        self.selected = 0;
                    }

                    // The list.
                    ui.add_space(6.0);
                    let list_h = (ROW_HEIGHT + ROW_GAP) * shown_rows as f32 - ROW_GAP;
                    egui::ScrollArea::vertical()
                        .max_height(list_h)
                        .min_scrolled_height(list_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = ROW_GAP;
                            for (i, row) in rows.iter().enumerate() {
                                if self.row_ui(ui, row, i == self.selected, theme, commands, body) {
                                    chosen = Some(i);
                                }
                            }
                        });
                    ui.add_space(6.0);

                    // Footer: how to use it, and how many results there are.
                    let (footer, _) = ui.allocate_exact_size(vec2(inner_w, 32.0), egui::Sense::hover());
                    painter.hline(footer.x_range(), footer.top(), Stroke::new(1.0, theme.border));
                    let y = footer.center().y;
                    let mut x = footer.left() + 14.0;
                    let size = small * 0.95;
                    let dim = theme.text_dim.gamma_multiply(0.85);
                    icons::paint(&painter, icons::icon_rect(pos2(x + 5.0, y), 10.0), Icon::ArrowUp, theme.text_dim);
                    icons::paint(&painter, icons::icon_rect(pos2(x + 15.0, y), 10.0), Icon::ArrowDown, theme.text_dim);
                    x += 26.0;
                    for (k, word) in [("", "to move"), ("Enter", "to open"), ("Esc", "to close")] {
                        if !k.is_empty() {
                            x = crate::chrome::text(&painter, pos2(x, y), Align2::LEFT_CENTER, k, size, theme.text).right() + 5.0;
                        }
                        x = crate::chrome::text(&painter, pos2(x, y), Align2::LEFT_CENTER, word, size, dim).right() + 16.0;
                    }
                    let count = rows.iter().filter(|r| !matches!(r, Row::Hint(_))).count();
                    let noun = match (self.query.starts_with('>'), count) {
                        (true, 1) => "command",
                        (true, _) => "commands",
                        (false, 1) => "result",
                        (false, _) => "results",
                    };
                    let label = format!("{count} {noun}");
                    crate::chrome::text(&painter, pos2(footer.right() - 16.0, y), Align2::RIGHT_CENTER, &label, size, dim);
                });
            });

        // Clicking anywhere else closes the box.
        let clicked_outside = ctx.input(|i| {
            i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !area_response.response.rect.contains(p))
        });
        if clicked_outside {
            self.close();
            self.dismissed = true;
            return None;
        }

        let choice = chosen.and_then(|i| rows.into_iter().nth(i)).and_then(|row| match row {
            Row::File { index, .. } => self.files.get(index).map(|(_, abs)| Choice::File(abs.clone())),
            Row::Command { index, .. } => Some(Choice::Command(index)),
            Row::Line(line, col) => Some(Choice::Line(line, col)),
            Row::Hint(_) => None,
        });
        if choice.is_some() {
            self.close();
        }
        choice
    }

    fn rows(&self, commands: &[CommandItem], recent: &[PathBuf]) -> Vec<Row> {
        if let Some(rest) = self.query.strip_prefix('>') {
            let query = rest.trim();
            let mut scored: Vec<(i32, usize, Vec<usize>)> = commands
                .iter()
                .enumerate()
                .filter_map(|(i, c)| fuzzy(query, &c.name).map(|(score, pos)| (score, i, pos)))
                .collect();
            if !query.is_empty() {
                scored.sort_by_key(|(score, i, _)| (-score, *i));
            }
            if scored.is_empty() {
                return vec![Row::Hint("No matching commands")];
            }
            return scored.into_iter().map(|(_, index, positions)| Row::Command { index, positions }).collect();
        }

        if let Some(rest) = self.query.strip_prefix(':') {
            let mut parts = rest.trim().splitn(2, [':', ',']);
            let line = parts.next().and_then(|p| p.trim().parse::<usize>().ok());
            let col = parts.next().and_then(|p| p.trim().parse::<usize>().ok());
            return match line {
                Some(line) if line > 0 => vec![Row::Line(line, col)],
                _ => vec![Row::Hint("Type a line number, e.g. :42 or :42:7")],
            };
        }

        if self.files.is_empty() {
            return vec![Row::Hint("Open a folder to search its files")];
        }
        let query = self.query.trim();
        if query.is_empty() {
            // Recently used files first, then everything in folder order.
            let mut rows: Vec<Row> = recent
                .iter()
                .rev()
                .filter_map(|p| self.files.iter().position(|(_, abs)| abs == p))
                .map(|index| Row::File { index, positions: Vec::new() })
                .collect();
            let shown: Vec<usize> = rows.iter().filter_map(|r| if let Row::File { index, .. } = r { Some(*index) } else { None }).collect();
            rows.extend(
                (0..self.files.len())
                    .filter(|i| !shown.contains(i))
                    .take(MAX_RESULTS)
                    .map(|index| Row::File { index, positions: Vec::new() }),
            );
            return rows;
        }
        let mut scored: Vec<(i32, usize, Vec<usize>)> = self
            .files
            .iter()
            .enumerate()
            .filter_map(|(i, (rel, _))| fuzzy_path(query, rel).map(|(score, pos)| (score, i, pos)))
            .collect();
        scored.sort_by_key(|(score, i, _)| (-score, self.files[*i].0.len(), *i));
        scored.truncate(MAX_RESULTS);
        if scored.is_empty() {
            return vec![Row::Hint("No matching files")];
        }
        scored.into_iter().map(|(_, index, positions)| Row::File { index, positions }).collect()
    }

    /// Draws one result row. Returns true when it was clicked.
    fn row_ui(&mut self, ui: &mut egui::Ui, row: &Row, selected: bool, theme: &Theme, commands: &[CommandItem], body: f32) -> bool {
        let (full, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), egui::Sense::click());
        let rect = full.shrink2(vec2(6.0, 0.0));
        if selected && std::mem::take(&mut self.scroll_to_selected) {
            ui.scroll_to_rect(full, None);
        }
        let sel = ui.ctx().animate_bool_with_time(response.id.with("sel"), selected, 0.1);
        let hover = ui.ctx().animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.1);
        let painter = ui.painter();
        if hover > 0.0 {
            painter.rect_filled(rect, 6.0, theme.surface.gamma_multiply(0.6 * hover * (1.0 - sel)));
        }
        if sel > 0.0 {
            painter.rect_filled(rect, 6.0, theme.accent.gamma_multiply(0.13 * sel));
            let bar = Rect::from_center_size(pos2(rect.left() + 1.5, rect.center().y), vec2(3.0, 16.0 * sel));
            painter.rect_filled(bar, 1.5, theme.accent);
        }

        let font = FontId::proportional(body);
        let small = FontId::monospace(body * 0.8);
        let label = body * 0.86;
        let cy = rect.center().y;
        let column = rect.left() + 14.0;
        // Commands and lines have a category column, files a colored mark.
        let text_x = column + 58.0;
        match row {
            Row::File { index, positions } => {
                let (rel, abs) = &self.files[*index];
                icons::file_mark(painter, pos2(column + 3.0, cy), 7.0, icons::file_color(abs, theme.text_dim));
                let split = rel.rfind('/').map_or(0, |i| i + 1);
                let mut job = LayoutJob::default();
                let name_offset = rel[..split].chars().count();
                highlighted(&mut job, &rel[split..], positions, name_offset, &font, theme.text, theme.accent);
                if split > 0 {
                    job.append("   ", 0.0, TextFormat::simple(small.clone(), theme.text_dim));
                    highlighted(&mut job, &rel[..split - 1], positions, 0, &small, theme.text_dim, theme.accent);
                }
                let galley = painter.layout_job(job);
                let clip = painter.with_clip_rect(rect.shrink(2.0));
                clip.galley(pos2(column + 18.0, cy - galley.size().y / 2.0), galley, theme.text);
            }
            Row::Command { index, positions } => {
                let command = &commands[*index];
                let (category, name, offset) = match command.name.split_once(": ") {
                    Some((category, name)) => (category, name, category.chars().count() + 2),
                    None => ("Go", command.name.as_str(), 0),
                };
                // Short category names keep the column narrow.
                let category = if category == "Preferences" { "Prefs" } else { category };
                let cat_color = if selected { theme.accent } else { theme.text_dim };
                crate::chrome::text(painter, pos2(column, cy), Align2::LEFT_CENTER, category, label, cat_color);
                let mut job = LayoutJob::default();
                highlighted(&mut job, name, positions, offset, &font, theme.text, theme.accent);
                let galley = painter.layout_job(job);
                painter.galley(pos2(text_x, cy - galley.size().y / 2.0), galley, theme.text);
                if !command.keys.is_empty() {
                    let keys = split_keys(command.keys).join("+");
                    crate::chrome::text(painter, pos2(rect.right() - 12.0, cy), Align2::RIGHT_CENTER, &keys, label, theme.text_dim);
                }
            }
            Row::Line(line, col) => {
                crate::chrome::text(painter, pos2(column, cy), Align2::LEFT_CENTER, "Line", label, theme.accent);
                let text = match col {
                    Some(col) => format!("Go to line {line}, column {col}"),
                    None => format!("Go to line {line}"),
                };
                painter.text(pos2(text_x, cy), Align2::LEFT_CENTER, text, font, theme.text);
            }
            Row::Hint(text) => {
                painter.text(pos2(column, cy), Align2::LEFT_CENTER, *text, font, theme.text_dim);
            }
        }
        if response.hovered() && !matches!(row, Row::Hint(_)) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        !matches!(row, Row::Hint(_)) && response.clicked()
    }
}

/// "Ctrl+Shift+P" -> ["Ctrl", "Shift", "P"]; "Ctrl++" keeps the plus key.
fn split_keys(keys: &str) -> Vec<&str> {
    match keys.strip_suffix("++") {
        Some(head) => head.split('+').chain(std::iter::once("+")).collect(),
        None => keys.split('+').collect(),
    }
}

/// Text with the chars at `positions` (char indices, shifted by `offset`) in the accent color.
fn highlighted(
    job: &mut LayoutJob,
    text: &str,
    positions: &[usize],
    offset: usize,
    font: &FontId,
    color: Color32,
    accent: Color32,
) {
    for (i, c) in text.chars().enumerate() {
        let hit = positions.contains(&(i + offset));
        let format = TextFormat::simple(font.clone(), if hit { accent } else { color });
        let mut buf = [0u8; 4];
        job.append(c.encode_utf8(&mut buf), 0.0, format);
    }
}

/// Fuzzy match for file paths: prefers hits in the file name.
fn fuzzy_path(query: &str, path: &str) -> Option<(i32, Vec<usize>)> {
    let split_byte = path.rfind('/').map_or(0, |i| i + 1);
    let split = path[..split_byte].chars().count();
    if let Some((score, positions)) = fuzzy(query, &path[split_byte..]) {
        return Some((score + 40, positions.into_iter().map(|p| p + split).collect()));
    }
    fuzzy(query, path)
}

/// Subsequence match, case-insensitive. Returns a score and the matched char positions.
pub fn fuzzy(query: &str, candidate: &str) -> Option<(i32, Vec<usize>)> {
    let query: Vec<char> = query.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect();
    if query.is_empty() {
        return Some((0, Vec::new()));
    }
    let chars: Vec<char> = candidate.chars().collect();
    let mut positions = Vec::with_capacity(query.len());
    let mut score = 0;
    let mut qi = 0;
    for (i, &c) in chars.iter().enumerate() {
        if qi == query.len() {
            break;
        }
        if c.to_lowercase().next() == Some(query[qi]) {
            score += 1;
            if positions.last().is_some_and(|&last| last + 1 == i) {
                score += 8;
            }
            let prev = i.checked_sub(1).map(|p| chars[p]);
            let word_start = match prev {
                None => true,
                Some(p) => matches!(p, '/' | '\\' | '_' | '-' | '.' | ' ') || (p.is_lowercase() && c.is_uppercase()),
            };
            if word_start {
                score += 4;
            }
            positions.push(i);
            qi += 1;
        }
    }
    (qi == query.len()).then(|| (score - chars.len() as i32 / 8, positions))
}

/// All files below `root` (skipping build/VCS folders), sorted, as relative + absolute paths.
fn scan_files(root: &Path) -> Vec<(String, PathBuf)> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                if !SKIPPED_DIRS.contains(&name.as_str()) && !name.starts_with('.') {
                    stack.push(path);
                }
            } else if !name.ends_with(TEMP_SUFFIX) {
                let rel = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
                files.push((rel, path));
                if files.len() >= MAX_FILES {
                    return sorted(files);
                }
            }
        }
    }
    sorted(files)
}

fn sorted(mut files: Vec<(String, PathBuf)>) -> Vec<(String, PathBuf)> {
    files.sort_by_cached_key(|f| f.0.to_lowercase());
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_matching() {
        assert!(fuzzy("mnrs", "main.rs").is_some());
        assert!(fuzzy("xyz", "main.rs").is_none());
        // Word starts and runs beat scattered hits.
        let good = fuzzy("app", "src/app.rs").unwrap().0;
        let bad = fuzzy("app", "a_long_path_p.rs").unwrap().0;
        assert!(good > bad);
        // File name hits win over folder hits.
        let (name_score, positions) = fuzzy_path("main", "src/main.rs").unwrap();
        assert_eq!(positions, vec![4, 5, 6, 7]);
        assert!(name_score > fuzzy_path("main", "main/other.rs").unwrap().0);
    }
}
