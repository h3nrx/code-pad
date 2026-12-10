//! The editor widget: draws a `Document` and turns keyboard/mouse input into edits.

use super::document::{Document, TAB_WIDTH, display_line};
use super::effects::{EffectOptions, GLOW_TIME, pulse_alpha};
use super::highlight::Span;
use eframe::egui::text::{LayoutJob, TextFormat};
use ropey::RopeSlice;
use std::time::Duration;
use crate::theme::Theme;
use eframe::egui::{
    Align2, Color32, CursorIcon, Event, EventFilter, FontId, Id, Key, Pos2, Rect, Response, Sense, Ui, Vec2, pos2,
    vec2,
};
use std::f32::consts::TAU;

const PAD_TOP: f32 = 10.0;
const PAD_LEFT: f32 = 16.0;
/// Width of the minimap on the right (it also works as the scrollbar).
const MINIMAP_W: f32 = 74.0;
/// Height of one line in the minimap.
const MAP_LINE: f32 = 3.0;
/// Width of one character column in the minimap.
const MAP_COL: f32 = 1.1;
const MAP_PAD: f32 = 6.0;
/// The cursor stays solid this long after typing or moving before it starts blinking.
const BLINK_DELAY: f32 = 0.6;
const BLINK_PERIOD: f32 = 1.1;
/// Time per frame the syntax highlighter may use.
const HIGHLIGHT_BUDGET: Duration = Duration::from_millis(6);

pub struct EditorOptions<'a> {
    pub font_size: f32,
    pub effects: EffectOptions,
    pub request_focus: bool,
    /// False while a dialog is open: no typing into the editor.
    pub keyboard: bool,
    /// Search matches to mark (char ranges, sorted) and which one is current.
    pub matches: &'a [(usize, usize)],
    pub current_match: Option<usize>,
}

/// Geometry of the editor for the current frame.
struct Layout {
    rect: Rect,
    text_rect: Rect,
    gutter_w: f32,
    char_w: f32,
    line_h: f32,
    row_h: f32,
    text_left: f32,
    /// Scroll offset as shown on screen (may trail the document's target while gliding).
    scroll: Vec2,
}

impl Layout {
    fn line_y(&self, line: usize) -> f32 {
        self.line_yf(line as f32)
    }
    fn line_yf(&self, line: f32) -> f32 {
        self.rect.top() + PAD_TOP + line * self.line_h - self.scroll.y
    }
    fn col_x(&self, col: usize) -> f32 {
        self.col_xf(col as f32)
    }
    fn col_xf(&self, col: f32) -> f32 {
        self.text_left + col * self.char_w - self.scroll.x
    }
    /// Screen position of a point given in content pixels.
    fn content_to_screen(&self, p: Pos2) -> Pos2 {
        pos2(self.text_left + p.x - self.scroll.x, self.rect.top() + PAD_TOP + p.y - self.scroll.y)
    }
    /// Char index under a screen position.
    fn pos_at(&self, doc: &Document, p: Pos2) -> usize {
        let line = ((p.y - self.rect.top() - PAD_TOP + self.scroll.y) / self.line_h).floor().max(0.0) as usize;
        if line >= doc.len_lines() {
            return doc.rope.len_chars();
        }
        let col = ((p.x - self.text_left + self.scroll.x) / self.char_w).round().max(0.0) as usize;
        doc.pos_at(line, col)
    }
}

pub fn show(ui: &mut Ui, doc: &mut Document, theme: &'static Theme, options: &EditorOptions<'_>) -> Response {
    let font = FontId::monospace(options.font_size);
    let (char_w, row_h) = ui.ctx().fonts_mut(|f| (f.glyph_width(&font, 'M'), f.row_height(&font)));
    let line_h = (row_h * 1.45).round();

    let rect = ui.available_rect_before_wrap();
    let id = Id::unique("code_pad_editor");
    let response = ui.interact(rect, id, Sense::click_and_drag());

    let digits = doc.len_lines().to_string().len().max(3);
    let gutter_w = (digits as f32 + 2.5) * char_w;
    let text_rect = Rect::from_min_max(pos2(rect.left() + gutter_w, rect.top()), pos2(rect.right() - MINIMAP_W, rect.bottom()));
    let mut layout = Layout {
        rect,
        text_rect,
        gutter_w,
        char_w,
        line_h,
        row_h,
        text_left: text_rect.left() + PAD_LEFT,
        scroll: doc.fx.scroll,
    };

    // --- Focus ---------------------------------------------------------
    if options.request_focus || response.clicked() || response.drag_started() || response.is_pointer_button_down_on() {
        response.request_focus();
    }
    let focused = response.has_focus();
    if focused {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false },
            )
        });
    }

    // --- Input -----------------------------------------------------------
    let page_lines = ((rect.height() / line_h) as isize - 2).max(1);
    if focused && options.keyboard {
        handle_keyboard(ui, doc, page_lines, &layout, &options.effects);
    }
    handle_mouse(ui, &response, doc, &layout);

    if response.contains_pointer() {
        // The wheel is already smooth: move the shown offset along so it doesn't lag.
        let delta = ui.input(|i| i.smooth_scroll_delta());
        doc.scroll -= delta;
        doc.fx.scroll -= delta;
    }

    // --- Scrolling -------------------------------------------------------
    let view_h = rect.height() - PAD_TOP;
    let max_scroll_y = (doc.len_lines().saturating_sub(1)) as f32 * line_h;
    let content_w = doc.max_line_cols() as f32 * char_w + PAD_LEFT * 2.0;
    let max_scroll_x = (content_w - text_rect.width()).max(0.0);

    if doc.scroll_to_cursor {
        doc.scroll_to_cursor = false;
        let (line, offset) = doc.line_and_offset(doc.selection.head);
        let col = doc.visual_col(line, offset);
        let y = line as f32 * line_h;
        let margin_y = (2.0 * line_h).min(view_h / 3.0);
        let outside = y < doc.scroll.y || y + line_h > doc.scroll.y + view_h;
        if std::mem::take(&mut doc.scroll_center) && outside {
            // Jumps (search, go to line) put the target in the middle.
            doc.scroll.y = y - (view_h - line_h) / 2.0;
        } else if y < doc.scroll.y + margin_y {
            doc.scroll.y = y - margin_y;
        } else if y + line_h > doc.scroll.y + view_h - margin_y {
            doc.scroll.y = y + line_h - view_h + margin_y;
        }
        let x = col as f32 * char_w;
        let view_w = text_rect.width() - PAD_LEFT * 2.0;
        let margin_x = (4.0 * char_w).min(view_w / 3.0);
        if x < doc.scroll.x + margin_x {
            doc.scroll.x = x - margin_x;
        } else if x > doc.scroll.x + view_w - margin_x {
            doc.scroll.x = x - view_w + margin_x;
        }
    }
    let map_state = minimap_input(ui, id, doc, &layout, max_scroll_y);

    doc.scroll.y = doc.scroll.y.clamp(0.0, max_scroll_y);
    doc.scroll.x = doc.scroll.x.clamp(0.0, max_scroll_x);
    doc.fx.scroll.y = doc.fx.scroll.y.clamp(0.0, max_scroll_y);
    doc.fx.scroll.x = doc.fx.scroll.x.clamp(0.0, max_scroll_x);

    // --- Effects ---------------------------------------------------------
    let (cursor_line, cursor_offset) = doc.line_and_offset(doc.selection.head);
    let cursor_col = doc.visual_col(cursor_line, cursor_offset);
    let dt = doc.fx.frame_dt();
    let target_scroll = doc.scroll;
    let moving = doc.fx.step(
        dt,
        &options.effects,
        vec2(cursor_col as f32, cursor_line as f32),
        cursor_line as f32,
        target_scroll,
    );
    if moving {
        ui.ctx().request_repaint();
    }
    layout.scroll = doc.fx.scroll;

    // --- Painting --------------------------------------------------------
    paint(ui, doc, &layout, theme, &font, focused, options);
    minimap_paint(ui, id, doc, &layout, theme, max_scroll_y, map_state, options);

    if response.hovered() && ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| text_rect.contains(p)) {
        ui.ctx().set_cursor_icon(CursorIcon::Text);
    }
    response
}

fn handle_keyboard(ui: &Ui, doc: &mut Document, page_lines: isize, layout: &Layout, fx: &EffectOptions) {
    let events = ui.input(|i| i.events.clone());
    for event in events {
        match event {
            Event::Text(text) => {
                if !text.chars().any(char::is_control) {
                    let (line0, off0) = doc.line_and_offset(doc.selection.start());
                    let col0 = doc.visual_col(line0, off0);
                    doc.insert_text(&text);
                    let (line1, off1) = doc.line_and_offset(doc.selection.head);
                    let col1 = doc.visual_col(line1, off1);
                    if line0 == line1 && !text.trim().is_empty() {
                        if fx.glow {
                            doc.fx.add_pulse(line1, col0, col1);
                        }
                        if fx.sparks > 0.0 {
                            let at = pos2(col1 as f32 * layout.char_w, (line1 as f32 + 0.5) * layout.line_h);
                            doc.fx.add_sparks(at, fx.sparks);
                        }
                    }
                }
            }
            Event::Paste(text) => doc.insert_text(&text),
            Event::Copy => {
                if let Some(text) = doc.copy() {
                    ui.ctx().copy_text(text);
                }
            }
            Event::Cut => {
                if let Some(text) = doc.cut() {
                    ui.ctx().copy_text(text);
                }
            }
            Event::Key { key, pressed: true, modifiers, .. } => {
                let shift = modifiers.shift;
                let ctrl = modifiers.command;
                match key {
                    Key::ArrowLeft => doc.move_left(shift, ctrl),
                    Key::ArrowRight => doc.move_right(shift, ctrl),
                    Key::ArrowUp => doc.move_vertical(-1, shift),
                    Key::ArrowDown => doc.move_vertical(1, shift),
                    Key::PageUp => doc.move_vertical(-page_lines, shift),
                    Key::PageDown => doc.move_vertical(page_lines, shift),
                    Key::Home if ctrl => doc.set_cursor(0, shift),
                    Key::End if ctrl => doc.set_cursor(doc.rope.len_chars(), shift),
                    Key::Home => doc.move_home(shift),
                    Key::End => doc.move_end(shift),
                    Key::Backspace => doc.backspace(ctrl),
                    Key::Delete => doc.delete_forward(ctrl),
                    Key::Enter => doc.insert_newline(),
                    Key::Tab if shift => doc.dedent(),
                    Key::Tab => doc.indent(),
                    Key::A if ctrl => doc.select_all(),
                    Key::Z if ctrl && shift => doc.redo(),
                    Key::Z if ctrl => doc.undo(),
                    Key::Y if ctrl => doc.redo(),
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

fn handle_mouse(ui: &Ui, response: &Response, doc: &mut Document, layout: &Layout) {
    let Some(pointer) = response.interact_pointer_pos() else { return };
    let pos = layout.pos_at(doc, pointer);
    let (pressed, shift) = ui.input(|i| (i.pointer.primary_pressed(), i.modifiers.shift));

    if response.triple_clicked() {
        doc.select_line_at(pos);
    } else if response.double_clicked() {
        doc.select_word_at(pos);
    } else if pressed {
        doc.set_cursor(pos, shift);
        doc.scroll_to_cursor = false;
    } else if response.dragged() {
        // Dragging past the edge scrolls (set_cursor requests scroll-to-cursor).
        doc.set_cursor(pos, true);
    }
}

/// Where the minimap sits and how far its content is scrolled.
struct Minimap {
    rect: Rect,
    /// Map pixels scrolled off the top (when the file is taller than the map).
    offset: f32,
    slider: Rect,
}

impl Minimap {
    fn new(layout: &Layout, total_lines: usize, scroll_y: f32, max_scroll: f32) -> Self {
        let rect = Rect::from_min_max(pos2(layout.rect.right() - MINIMAP_W, layout.rect.top()), layout.rect.max);
        let view_lines = (layout.rect.height() - PAD_TOP) / layout.line_h;
        let slider_h = (view_lines * MAP_LINE).max(16.0);
        // Room below the last line, so the slider can follow the text all the way down.
        let content_h = MAP_PAD + total_lines as f32 * MAP_LINE + slider_h;
        let progress = if max_scroll > 0.0 { (scroll_y / max_scroll).clamp(0.0, 1.0) } else { 0.0 };
        let offset = (content_h - rect.height()).max(0.0) * progress;
        let top = rect.top() + MAP_PAD + scroll_y / layout.line_h * MAP_LINE - offset;
        let slider = Rect::from_min_size(pos2(rect.left() + 2.0, top), vec2(rect.width() - 6.0, slider_h));
        Self { rect, offset, slider }
    }

    fn line_y(&self, line: f32) -> f32 {
        self.rect.top() + MAP_PAD + line * MAP_LINE - self.offset
    }

    /// Text line under a y position in the map.
    fn line_at(&self, y: f32) -> f32 {
        (y - self.rect.top() - MAP_PAD + self.offset) / MAP_LINE
    }
}

/// Clicking or dragging the minimap scrolls. Returns (dragged, hovered) for drawing.
fn minimap_input(ui: &Ui, id: Id, doc: &mut Document, layout: &Layout, max_scroll: f32) -> (bool, bool) {
    let total = doc.len_lines();
    let map = Minimap::new(layout, total, doc.fx.scroll.y, max_scroll);
    let response = ui.interact(map.rect, id.with("minimap"), Sense::click_and_drag());
    if max_scroll <= 0.0 {
        return (false, response.hovered());
    }
    let view_h = layout.rect.height() - PAD_TOP;
    let center_on = |doc: &mut Document, y: f32| {
        let line = map.line_at(y);
        doc.scroll.y = (line * layout.line_h - view_h / 2.0).clamp(0.0, max_scroll);
    };
    if response.drag_started()
        && let Some(origin) = ui.input(|i| i.pointer.press_origin())
        && !map.slider.contains(origin)
    {
        // Grabbing outside the slider: jump there first, then drag.
        center_on(doc, origin.y);
        doc.fx.scroll.y = doc.scroll.y;
    }
    if response.dragged() {
        // How many screen pixels the slider moves per pixel of scrolling.
        let top_at = |scroll: f32| Minimap::new(layout, total, scroll, max_scroll).slider.top();
        let ratio = (top_at(max_scroll) - top_at(0.0)) / max_scroll;
        if ratio > 0.0 {
            doc.scroll.y = (doc.scroll.y + response.drag_delta().y / ratio).clamp(0.0, max_scroll);
            doc.fx.scroll.y = doc.scroll.y;
        }
    } else if response.clicked()
        && let Some(p) = response.interact_pointer_pos()
    {
        center_on(doc, p.y);
    }
    (response.dragged(), response.hovered())
}

/// Collects the runs of visible (non-blank) characters of a line piece.
fn push_runs(chars: impl Iterator<Item = char>, color: Color32, col: &mut usize, runs: &mut Vec<(usize, usize, Color32)>) {
    let mut start = None;
    for c in chars {
        let width = if c == '\t' { TAB_WIDTH - *col % TAB_WIDTH } else { 1 };
        if c.is_whitespace() {
            if let Some(s) = start.take() {
                runs.push((s, *col, color));
            }
        } else if start.is_none() {
            start = Some(*col);
        }
        *col += width;
    }
    if let Some(s) = start {
        runs.push((s, *col, color));
    }
}

#[allow(clippy::too_many_arguments)]
fn minimap_paint(
    ui: &Ui,
    id: Id,
    doc: &mut Document,
    layout: &Layout,
    theme: &'static Theme,
    max_scroll: f32,
    state: (bool, bool),
    options: &EditorOptions<'_>,
) {
    let total = doc.len_lines();
    let map = Minimap::new(layout, total, layout.scroll.y, max_scroll);
    let painter = ui.painter_at(map.rect.intersect(ui.clip_rect()));
    let (dragged, hovered) = state;

    // A faint line separates the map from the text.
    let sep_x = map.rect.left() + 0.5;
    painter.line_segment(
        [pos2(sep_x, map.rect.top() + 10.0), pos2(sep_x, map.rect.bottom() - 10.0)],
        eframe::egui::Stroke::new(1.0, theme.border.gamma_multiply(0.6)),
    );

    // Slider for the visible part (only when there is something to scroll, or on hover).
    let fits = total as f32 * layout.line_h <= layout.rect.height() - PAD_TOP;
    if !fits || hovered || dragged {
        let strength = if dragged {
            0.16
        } else if hovered {
            0.11
        } else {
            0.06
        };
        let strength = ui.ctx().animate_value_with_time(id.with("minimap_fade"), strength, 0.15);
        painter.rect_filled(map.slider, 4.0, theme.text.gamma_multiply(strength));
    }

    // The code itself, as tiny colored bars.
    let first = (map.line_at(map.rect.top()).floor().max(0.0)) as usize;
    let last = (first + (map.rect.height() / MAP_LINE) as usize + 2).min(total);
    if !doc.update_highlight(theme, last, HIGHLIGHT_BUDGET) {
        ui.ctx().request_repaint();
    }
    let left = map.rect.left() + 9.0;
    let max_cols = ((map.rect.right() - 8.0 - left) / MAP_COL) as usize;
    let mut runs = Vec::new();
    for line in first..last {
        runs.clear();
        let mut col = 0;
        let mut chars = doc.line(line).chars();
        match doc.highlighted_line(line) {
            Some(spans) if !spans.is_empty() => {
                for span in spans {
                    push_runs(chars.by_ref().take(span.len), span.color, &mut col, &mut runs);
                }
                push_runs(chars, theme.text, &mut col, &mut runs);
            }
            _ => push_runs(chars, theme.text_dim, &mut col, &mut runs),
        }
        let y = map.line_y(line as f32);
        for &(a, b, color) in &runs {
            if a >= max_cols {
                break;
            }
            let r = Rect::from_min_max(
                pos2(left + a as f32 * MAP_COL, y),
                pos2(left + b.min(max_cols) as f32 * MAP_COL, y + MAP_LINE - 1.0),
            );
            painter.rect_filled(r, 0.0, color.gamma_multiply(0.6));
        }
    }

    // Marks on the right edge: search matches and the cursor.
    let len = doc.rope.len_chars();
    for (i, &(start, _)) in options.matches.iter().enumerate().take(4000) {
        if start > len {
            break;
        }
        let y = map.line_y(doc.rope.char_to_line(start) as f32);
        if y < map.rect.top() - 2.0 || y > map.rect.bottom() {
            continue;
        }
        let current = options.current_match == Some(i);
        let color = theme.syntax.function.gamma_multiply(if current { 1.0 } else { 0.7 });
        painter.rect_filled(Rect::from_min_size(pos2(left - 2.0, y - 0.5), vec2(map.rect.right() - left - 4.0, MAP_LINE)), 1.0, color.gamma_multiply(0.25));
        painter.rect_filled(Rect::from_min_size(pos2(map.rect.right() - 6.0, y - 0.5), vec2(3.0, MAP_LINE)), 1.0, color);
    }
    let cursor_y = map.line_y(doc.fx.cursor.y);
    painter.rect_filled(
        Rect::from_min_size(pos2(left - 2.0, cursor_y - 0.5), vec2(map.rect.right() - left - 4.0, MAP_LINE)),
        1.0,
        theme.accent.gamma_multiply(0.28),
    );
    painter.rect_filled(Rect::from_min_size(pos2(map.rect.right() - 6.0, cursor_y - 1.0), vec2(3.0, MAP_LINE + 1.0)), 1.0, theme.accent);
}

fn paint(
    ui: &Ui,
    doc: &mut Document,
    layout: &Layout,
    theme: &'static Theme,
    font: &FontId,
    focused: bool,
    options: &EditorOptions<'_>,
) {
    let fx = &options.effects;
    let rect = layout.rect;
    let painter = ui.painter_at(rect);
    // Keep a small gap between line numbers and horizontally scrolled text.
    let mut text_clip = layout.text_rect;
    text_clip.min.x += PAD_LEFT * 0.5;
    let text_painter = painter.with_clip_rect(text_clip.intersect(ui.clip_rect()));

    let total_lines = doc.len_lines();
    let first = ((layout.scroll.y - PAD_TOP) / layout.line_h).floor().max(0.0) as usize;
    let last = (first + (rect.height() / layout.line_h).ceil() as usize + 2).min(total_lines);
    let text_offset = (layout.line_h - layout.row_h) / 2.0;

    // Color what is visible; big files finish over the next frames.
    if !doc.update_highlight(theme, last, HIGHLIGHT_BUDGET) {
        ui.ctx().request_repaint();
    }

    let selection = doc.selection;
    let (cursor_line, _) = doc.line_and_offset(selection.head);

    // Current line highlight (glides along with the cursor).
    if selection.is_empty() {
        let y = layout.line_yf(doc.fx.band);
        let band = Rect::from_min_max(
            pos2(rect.left() + layout.gutter_w - layout.char_w * 0.2, y + 2.0),
            pos2(layout.text_rect.right() - 6.0, y + layout.line_h - 2.0),
        );
        painter.rect_filled(band, 4.0, theme.surface.gamma_multiply(0.38));
        // A soft wash of the accent color from the line number block.
        let wash = Rect::from_min_max(band.min, pos2(band.left() + band.width().min(320.0), band.bottom()));
        horizontal_gradient(&painter, wash, theme.accent.gamma_multiply(if focused { 0.11 } else { 0.05 }));
    }

    // Search matches.
    if !options.matches.is_empty() {
        let first_char = doc.rope.line_to_char(first);
        let last_char = doc.rope.line_to_char(last);
        let from = options.matches.partition_point(|&(_, end)| end < first_char);
        for (i, &(start, end)) in options.matches.iter().enumerate().skip(from) {
            // Matches can be one frame old right after an edit.
            if start > last_char || end > doc.rope.len_chars() {
                break;
            }
            let current = options.current_match == Some(i);
            let (l0, o0) = doc.line_and_offset(start);
            let (l1, o1) = doc.line_and_offset(end);
            for line in l0.max(first)..=l1.min(last.saturating_sub(1)) {
                let c0 = if line == l0 { doc.visual_col(line, o0) } else { 0 };
                let c1 = if line == l1 { doc.visual_col(line, o1) } else { doc.visual_col(line, usize::MAX) + 1 };
                let y = layout.line_y(line);
                let r = Rect::from_min_max(
                    pos2(layout.col_x(c0) - 1.0, y + 2.0),
                    pos2(layout.col_x(c1.max(c0 + 1)) + 1.0, y + layout.line_h - 2.0),
                );
                let fill = if current { 0.2 } else { 0.14 };
                text_painter.rect_filled(r, 3.0, theme.syntax.function.gamma_multiply(fill));
                if current {
                    text_painter.rect_stroke(
                        r,
                        3.0,
                        eframe::egui::Stroke::new(1.0, theme.syntax.function.gamma_multiply(0.8)),
                        eframe::egui::StrokeKind::Inside,
                    );
                }
            }
        }
    }

    // Glow behind freshly typed text.
    let glow_life = fx.time(GLOW_TIME);
    for pulse in &doc.fx.pulses {
        if pulse.line < first || pulse.line >= last {
            continue;
        }
        let alpha = pulse_alpha(pulse, glow_life);
        if alpha <= 0.0 {
            continue;
        }
        let y = layout.line_y(pulse.line);
        let grow = 2.0 * (1.0 - alpha);
        let r = Rect::from_min_max(
            pos2(layout.col_x(pulse.col_start) - 1.0, y + 3.0),
            pos2(layout.col_x(pulse.col_end) + 1.0, y + layout.line_h - 3.0),
        )
        .expand(grow);
        text_painter.rect_filled(r, 4.0, theme.accent.gamma_multiply(0.22 * alpha));
    }

    // Selection.
    if !selection.is_empty() {
        let (start_line, start_off) = doc.line_and_offset(selection.start());
        let (end_line, end_off) = doc.line_and_offset(selection.end());
        let color = theme.accent.gamma_multiply(0.28);
        for line in start_line.max(first)..=end_line.min(last.saturating_sub(1)) {
            let c0 = if line == start_line { doc.visual_col(line, start_off) } else { 0 };
            let c1 = if line == end_line {
                doc.visual_col(line, end_off)
            } else {
                // Show the selected line break as one extra cell.
                doc.visual_col(line, usize::MAX) + 1
            };
            if c1 <= c0 {
                continue;
            }
            let y = layout.line_y(line);
            let r = Rect::from_min_max(pos2(layout.col_x(c0), y), pos2(layout.col_x(c1), y + layout.line_h));
            text_painter.rect_filled(r, 3.0, color);
        }
    }

    // Text and line numbers.
    let number_x = rect.left() + layout.gutter_w - layout.char_w;
    for line in first..last {
        let y = layout.line_y(line);
        let pos = pos2(layout.text_left - layout.scroll.x, y + text_offset);
        match doc.highlighted_line(line) {
            Some(spans) if !spans.is_empty() => {
                let job = colored_line(doc.line(line), spans, font, theme.text);
                text_painter.galley(pos, ui.painter().layout_job(job), theme.text);
            }
            _ => {
                let text = display_line(doc.line(line));
                if !text.is_empty() {
                    text_painter.text(pos, Align2::LEFT_TOP, text, font.clone(), theme.text);
                }
            }
        }
        if line != cursor_line {
            let number = (line + 1).to_string();
            painter.text(pos2(number_x, y + text_offset), Align2::RIGHT_TOP, number, font.clone(), theme.text_dim.gamma_multiply(0.55));
        }
    }

    // The current line number sits in a solid accent block (an outline when unfocused).
    let y = layout.line_yf(doc.fx.band);
    let block = Rect::from_min_max(
        pos2(rect.left() + 7.0, y + 3.0),
        pos2(rect.left() + layout.gutter_w - layout.char_w * 0.45, y + layout.line_h - 3.0),
    );
    let number_color = if focused {
        painter.rect_filled(block, 4.0, theme.accent);
        theme.bg
    } else {
        painter.rect_stroke(block, 4.0, eframe::egui::Stroke::new(1.0, theme.accent.gamma_multiply(0.6)), eframe::egui::StrokeKind::Inside);
        theme.accent
    };
    painter.text(pos2(number_x, y + text_offset), Align2::RIGHT_TOP, (cursor_line + 1).to_string(), font.clone(), number_color);

    // Sparks.
    for spark in &doc.fx.sparks {
        let t = spark.age / spark.life;
        let alpha = (1.0 - t).powf(1.5);
        let p = layout.content_to_screen(spark.pos);
        text_painter.circle_filled(p, spark.size * (1.0 - 0.4 * t), theme.accent.gamma_multiply(alpha));
    }

    // Cursor.
    if focused {
        let alpha = cursor_alpha(ui, doc, fx.soft_blink);
        if alpha > 0.0 {
            let x = layout.col_xf(doc.fx.cursor.x);
            let y = layout.line_yf(doc.fx.cursor.y);
            let caret = Rect::from_min_size(pos2(x - 1.0, y + 2.0), vec2(2.0, layout.line_h - 4.0));
            text_painter.rect_filled(caret, 1.0, with_alpha(theme.accent, alpha));
        }
    }
}

/// Builds the colored text of one line, expanding tabs like `display_line`.
fn colored_line(line: RopeSlice<'_>, spans: &[Span], font: &FontId, default: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut chars = line.chars();
    let mut col = 0;
    let mut piece = String::new();
    let append = |job: &mut LayoutJob, piece: &mut String, color: Color32, italic: bool| {
        if !piece.is_empty() {
            let format = TextFormat { font_id: font.clone(), color, italics: italic, ..Default::default() };
            job.append(piece, 0.0, format);
            piece.clear();
        }
    };
    for span in spans {
        for c in chars.by_ref().take(span.len) {
            if c == '\t' {
                let n = TAB_WIDTH - col % TAB_WIDTH;
                piece.extend(std::iter::repeat_n(' ', n));
                col += n;
            } else {
                piece.push(c);
                col += 1;
            }
        }
        append(&mut job, &mut piece, span.color, span.italic);
    }
    // Anything the highlighter didn't cover (shouldn't happen) in the default color.
    piece.extend(chars.map(|c| if c == '\t' { ' ' } else { c }));
    append(&mut job, &mut piece, default, false);
    job
}

/// Opacity of the cursor: solid while active, then a soft fade (or a hard blink without effects).
fn cursor_alpha(ui: &Ui, doc: &Document, effects: bool) -> f32 {
    let idle = doc.last_activity.elapsed().as_secs_f32();
    if idle < BLINK_DELAY {
        ui.ctx().request_repaint_after_secs(BLINK_DELAY - idle);
        return 1.0;
    }
    let t = idle - BLINK_DELAY;
    if effects {
        ui.ctx().request_repaint();
        // Starts fully visible, eases out and back in.
        0.5 + 0.5 * (t * TAU / BLINK_PERIOD).cos()
    } else {
        let half = BLINK_PERIOD / 2.0;
        let phase = t % BLINK_PERIOD;
        ui.ctx().request_repaint_after_secs(if phase < half { half - phase } else { BLINK_PERIOD - phase });
        if phase < half { 1.0 } else { 0.0 }
    }
}

/// A rectangle that fades from `color` on the left to transparent on the right.
fn horizontal_gradient(painter: &eframe::egui::Painter, rect: Rect, color: Color32) {
    let mut mesh = eframe::egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), color);
    mesh.colored_vertex(rect.left_bottom(), color);
    mesh.colored_vertex(rect.right_top(), Color32::TRANSPARENT);
    mesh.colored_vertex(rect.right_bottom(), Color32::TRANSPARENT);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(mesh);
}

fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    color.gamma_multiply(alpha.clamp(0.0, 1.0))
}
