//! The find / replace bar that floats over the top right of the editor.

use crate::chrome::icon_button;
use crate::editor::Document;
use crate::icons::Icon;
use crate::theme::Theme;
use eframe::egui::{
    self, Align2, Color32, Context, Id, Key, Rect, RichText, Stroke, TextEdit, text::CCursorRange, vec2,
};

/// Widest the bar gets; it shrinks with narrow editors.
const WIDTH: f32 = 470.0;

#[derive(Default)]
pub struct FindBar {
    pub open: bool,
    pub query: String,
    pub replacement: String,
    pub show_replace: bool,
    pub case_sensitive: bool,
    pub whole_word: bool,
    /// Focus (and select all in) the query field next frame.
    focus_query: bool,
    focus_replacement: bool,
    matches: Vec<(usize, usize)>,
    /// What `matches` was computed for: doc id, text version, query and flags.
    key: Option<(u64, u64, String, bool, bool)>,
    /// Cursor position when the search started; typing searches onwards from here.
    origin: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub enum FindAction {
    Next,
    Prev,
    Replace,
    ReplaceAll,
    Close,
    /// The query or a flag changed: jump to the first match from the start point.
    Changed,
}

impl FindBar {
    /// Opens the bar (Ctrl+F / Ctrl+H), taking a one-line selection as the query.
    pub fn open(&mut self, doc: Option<&Document>, replace: bool) {
        self.open = true;
        self.show_replace = replace;
        self.focus_query = true;
        if let Some(doc) = doc {
            let selected = doc.selected_text();
            if !selected.is_empty() && !selected.contains('\n') {
                self.query = selected;
            }
            self.origin = doc.selection.start();
        }
        self.key = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.matches.clear();
        self.key = None;
    }

    /// Recomputes the matches when the text or the query changed.
    pub fn update(&mut self, doc: &Document) {
        let key = (doc.id, doc.text_version(), self.query.clone(), self.case_sensitive, self.whole_word);
        if self.key.as_ref() != Some(&key) {
            self.matches = doc.find_all(&self.query, self.case_sensitive, self.whole_word);
            self.key = Some(key);
        }
    }

    pub fn matches(&self) -> &[(usize, usize)] {
        &self.matches
    }

    /// Index of the match that is selected right now.
    pub fn current(&self, doc: &Document) -> Option<usize> {
        let sel = (doc.selection.start(), doc.selection.end());
        self.matches.binary_search(&sel).ok()
    }

    /// Selects the next (or previous) match after the cursor, wrapping around.
    pub fn go(&mut self, doc: &mut Document, forward: bool) {
        self.update(doc);
        if self.matches.is_empty() {
            return;
        }
        let index = if forward {
            let end = doc.selection.end();
            self.matches.iter().position(|&(s, _)| s >= end).unwrap_or(0)
        } else {
            let start = doc.selection.start();
            self.matches.iter().rposition(|&(_, e)| e <= start).unwrap_or(self.matches.len() - 1)
        };
        let (start, end) = self.matches[index];
        doc.select_range(start, end);
        self.origin = start;
    }

    /// After typing in the query: select the first match from where the search started.
    fn jump_from_origin(&mut self, doc: &mut Document) {
        self.update(doc);
        let index = self.matches.iter().position(|&(s, _)| s >= self.origin).unwrap_or(0);
        if let Some(&(start, end)) = self.matches.get(index) {
            doc.select_range(start, end);
        }
    }

    pub fn apply(&mut self, action: FindAction, doc: &mut Document) -> Option<String> {
        match action {
            FindAction::Next => self.go(doc, true),
            FindAction::Prev => self.go(doc, false),
            FindAction::Changed => self.jump_from_origin(doc),
            FindAction::Replace => {
                self.update(doc);
                if self.current(doc).is_some() {
                    doc.replace_selection(&self.replacement);
                    self.update(doc);
                }
                self.go(doc, true);
            }
            FindAction::ReplaceAll => {
                self.update(doc);
                let count = doc.replace_ranges(&self.matches.clone(), &self.replacement);
                self.update(doc);
                let s = if count == 1 { "" } else { "s" };
                return Some(format!("Replaced {count} occurrence{s}"));
            }
            FindAction::Close => self.close(),
        }
        None
    }

    /// Draws the bar over the top right corner of `area`.
    pub fn ui(&mut self, ctx: &Context, area: Rect, doc: &Document, theme: &Theme) -> Option<FindAction> {
        if !self.open {
            return None;
        }
        let mut action = None;
        let current = self.current(doc);
        // Tab switches between the two fields instead of leaving the bar.
        let tab = ctx.input(|i| i.key_pressed(Key::Tab));
        let frame = egui::Frame::new()
            .fill(theme.panel)
            .stroke(Stroke::new(1.0, theme.border))
            .corner_radius(10)
            .inner_margin(7)
            .shadow(egui::Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(if theme.dark { 110 } else { 40 }) });

        egui::Area::new(Id::unique("find_bar"))
            .order(egui::Order::Foreground)
            .pivot(Align2::RIGHT_TOP)
            .fixed_pos(area.right_top() + vec2(-88.0, 10.0))
            .show(ctx, |ui| {
                frame.show(ui, |ui| {
                    let width = (area.width() - 120.0).clamp(300.0, WIDTH);
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let field_w = (width - 236.0).max(70.0);

                    ui.horizontal(|ui| {
                        if chevron(ui, self.show_replace, theme).on_hover_text("Toggle replace (Ctrl+H)").clicked() {
                            self.show_replace = !self.show_replace;
                        }

                        let query_id = Id::unique("find_query");
                        let edit = TextEdit::singleline(&mut self.query)
                            .id(query_id)
                            .hint_text("Find")
                            .lock_focus(true)
                            .desired_width(field_w);
                        let response = ui.add(edit);
                        if std::mem::take(&mut self.focus_query) {
                            response.request_focus();
                            select_all(ctx, query_id, &self.query);
                        }
                        if response.changed() {
                            action = Some(FindAction::Changed);
                        }
                        if response.has_focus() && tab {
                            self.show_replace = true;
                            self.focus_replacement = true;
                        }
                        if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            let back = ui.input(|i| i.modifiers.shift);
                            action = Some(if back { FindAction::Prev } else { FindAction::Next });
                            response.request_focus();
                        }

                        if flag(ui, &mut self.case_sensitive, "Aa", "Match case", theme) {
                            action = Some(FindAction::Changed);
                        }
                        if flag(ui, &mut self.whole_word, "W", "Whole word", theme) {
                            action = Some(FindAction::Changed);
                        }

                        let count = match (self.matches.len(), current) {
                            (_, _) if self.query.is_empty() => String::new(),
                            (0, _) => "No results".into(),
                            (n, Some(i)) => format!("{} / {n}", i + 1),
                            (n, None) => format!("{n} found"),
                        };
                        let color = if !self.query.is_empty() && self.matches.is_empty() {
                            theme.syntax.macro_
                        } else {
                            theme.text_dim
                        };
                        let size = ui.style().text_styles[&egui::TextStyle::Body].size * 0.86;
                        ui.add_sized(vec2(78.0, 22.0), egui::Label::new(RichText::new(count).size(size).color(color)));

                        if icon_button(ui, Icon::ArrowUp, 24.0, theme, "Previous (Shift+Enter)").clicked() {
                            action = Some(FindAction::Prev);
                        }
                        if icon_button(ui, Icon::ArrowDown, 24.0, theme, "Next (Enter)").clicked() {
                            action = Some(FindAction::Next);
                        }
                        if icon_button(ui, Icon::Close, 24.0, theme, "Close (Esc)").clicked() {
                            action = Some(FindAction::Close);
                        }
                    });

                    if self.show_replace {
                        ui.horizontal(|ui| {
                            ui.add_space(22.0);
                            let edit = TextEdit::singleline(&mut self.replacement)
                                .id(Id::unique("find_replacement"))
                                .hint_text("Replace")
                                .lock_focus(true)
                                .desired_width(field_w);
                            let response = ui.add(edit);
                            if std::mem::take(&mut self.focus_replacement) {
                                response.request_focus();
                            } else if response.has_focus() && tab {
                                self.focus_query = true;
                            }
                            if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                action = Some(FindAction::Replace);
                                response.request_focus();
                            }
                            let button = |text: &str| egui::Button::new(RichText::new(text).small()).fill(theme.surface);
                            if icon_button(ui, Icon::Replace, 24.0, theme, "Replace this match (Enter)").clicked() {
                                action = Some(FindAction::Replace);
                            }
                            if ui.add(button("All")).on_hover_text("Replace all matches").clicked() {
                                action = Some(FindAction::ReplaceAll);
                            }
                        });
                    }
                });
            });
        action
    }
}

/// A small on/off button. Returns true when it was toggled.
fn flag(ui: &mut egui::Ui, on: &mut bool, text: &str, hover: &str, theme: &Theme) -> bool {
    let color = if *on { theme.bg } else { theme.text_dim };
    let fill = if *on { theme.accent } else { Color32::TRANSPARENT };
    let button = egui::Button::new(RichText::new(text).small().strong().color(color)).fill(fill).corner_radius(6);
    let clicked = ui.add_sized(vec2(26.0, 22.0), button).on_hover_text(hover).clicked();
    if clicked {
        *on = !*on;
    }
    clicked
}

/// A small arrow that points right (closed) or down (open), turning smoothly.
fn chevron(ui: &mut egui::Ui, open: bool, theme: &Theme) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(18.0, 22.0), egui::Sense::click());
    let t = ui.ctx().animate_bool_with_time(response.id, open, 0.12);
    let angle = t * std::f32::consts::FRAC_PI_2;
    let (sin, cos) = angle.sin_cos();
    let rotate = |x: f32, y: f32| rect.center() + vec2(x * cos - y * sin, x * sin + y * cos);
    let color = if response.hovered() { theme.text } else { theme.text_dim };
    let stroke = Stroke::new(1.5, color);
    ui.painter().line_segment([rotate(-2.0, -4.0), rotate(2.0, 0.0)], stroke);
    ui.painter().line_segment([rotate(2.0, 0.0), rotate(-2.0, 4.0)], stroke);
    response
}


/// Selects the whole text of a text field (so typing replaces the old query).
fn select_all(ctx: &Context, id: Id, text: &str) {
    if let Some(mut state) = TextEdit::load_state(ctx, id) {
        state.cursor.set_char_range(Some(CCursorRange::select_all_str(text)));
        state.store(ctx, id);
    }
}
