//! Tabs that grow out of the top edge of the editor sheet. The active tab is
//! part of the sheet itself and travels between tabs on springs; the others
//! are plain labels with a hairline between them. Drag and drop reorders.

use crate::chrome::{self, Hump, animate, lerp};
use crate::editor::Document;
use crate::icons::{self, Icon};
use crate::theme::Theme;
use eframe::egui::{self, Align2, CursorIcon, FontId, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use std::collections::HashMap;

const PAD_X: f32 = 14.0;
const MARK: f32 = 7.0;
const CLOSE_SIZE: f32 = 18.0;
const MIN_TAB_W: f32 = 96.0;
const MAX_TAB_W: f32 = 240.0;
const NEW_BUTTON_W: f32 = 34.0;
/// Owner id of the "Start" tab's shape (document ids count up from 1).
const START_OWNER: u64 = u64::MAX;

pub enum TabAction {
    Activate(usize),
    Close(usize),
    New,
    /// A tab was dragged from one place to another.
    Move(usize, usize),
}

pub struct TabBarOptions {
    pub font_size: f32,
    /// Seconds for one standard animation (0 = effects off).
    pub anim_time: f32,
}

/// Draws the tabs in `area` (the strip of the title bar above `sheet`).
/// Returns what was clicked and where the active tab's shape is, so the
/// sheet's outline can run around it.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    area: Rect,
    sheet: Rect,
    docs: &[Document],
    active: Option<usize>,
    theme: &Theme,
    options: &TabBarOptions,
    scroll: &mut f32,
) -> (Option<TabAction>, Option<Hump>) {
    let ctx = ui.ctx().clone();
    let painter = ui.painter().clone();
    let font = FontId::proportional(options.font_size * 0.93);
    let top = area.top() + chrome::TAB_TOP;
    let bottom = sheet.top();
    let cy = (top + bottom) / 2.0;
    if docs.is_empty() {
        return start_tab(ui, area, sheet, theme, options, &font);
    }
    let labels = tab_labels(docs);
    let mut action = None;

    // --- Layout: target positions, with new tabs growing in ----------------
    let mut tabs = Vec::with_capacity(docs.len());
    let mut slots: Vec<(f32, f32)> = Vec::with_capacity(docs.len());
    let mut x = 0.0;
    for (index, doc) in docs.iter().enumerate() {
        let (name, hint) = &labels[index];
        let name_w = painter.layout_no_wrap(name.clone(), font.clone(), theme.text).size().x;
        let hint_w = hint
            .as_ref()
            .map_or(0.0, |h| painter.layout_no_wrap(h.clone(), font.clone(), theme.text_dim).size().x + 6.0);
        let full_w = (PAD_X + MARK + 9.0 + name_w + hint_w + 10.0 + CLOSE_SIZE + 8.0).clamp(MIN_TAB_W, MAX_TAB_W);
        let appear = appear_factor(doc, options.anim_time);
        if appear < 1.0 {
            ctx.request_repaint();
        }
        let width = full_w * appear;
        let shown_x = animate(&ctx, Id::unique(("tab_x", doc.id)), x, options.anim_time * 0.8);
        tabs.push((index, doc, shown_x, width, appear));
        slots.push((x, width));
        x += width;
    }
    let total_w = x + NEW_BUTTON_W;

    // --- Horizontal scrolling when tabs don't fit ---------------------------
    let max_scroll = (total_w - area.width()).max(0.0);
    if ui.rect_contains_pointer(area) {
        let delta = ui.input(|i| i.smooth_scroll_delta());
        *scroll -= delta.x + delta.y;
    }
    if let Some(&(start, w)) = active.and_then(|a| slots.get(a)) {
        if start < *scroll {
            *scroll = start;
        } else if start + w > *scroll + area.width() - NEW_BUTTON_W {
            *scroll = start + w - area.width() + NEW_BUTTON_W;
        }
    }
    *scroll = scroll.clamp(0.0, max_scroll);
    let shown_scroll = animate(&ctx, Id::unique("tab_scroll"), *scroll, options.anim_time);

    let overflow = total_w > area.width();
    let right = if overflow { area.right() - NEW_BUTTON_W } else { area.right() };
    let tabs_area = Rect::from_min_max(pos2(area.left(), area.top()), pos2(right, bottom));

    // --- Interaction (and drag and drop) -------------------------------------
    let mut rows = Vec::new();
    let mut dragged_active = None;
    for (index, doc, tab_x, width, appear) in tabs {
        let mut rect = Rect::from_min_size(pos2(area.left() + tab_x - shown_scroll, top), vec2(width, bottom - top));
        let tab_id = Id::unique(("tab", doc.id));
        let dragging = ctx.dragged_id() == Some(tab_id);
        if !dragging && (rect.right() < tabs_area.left() || rect.left() > tabs_area.right() || width < 1.0) {
            continue;
        }
        let response = ui.interact(rect.intersect(tabs_area), tab_id, Sense::click_and_drag());

        // The tab follows the mouse, neighbours make room.
        let grab_id = tab_id.with("grab");
        if response.dragged() && docs.len() > 1
            && let Some(pointer) = ctx.pointer_interact_pos()
        {
            let grab = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(grab_id, || pointer.x - rect.left()));
            let left = (pointer.x - grab).clamp(tabs_area.left(), tabs_area.right() - width);
            rect = rect.translate(vec2(left - rect.left(), 0.0));
            ctx.set_cursor_icon(CursorIcon::Grabbing);
            let center = rect.center().x - area.left() + shown_scroll;
            let slot_center = |i: usize| slots[i].0 + slots[i].1 / 2.0;
            if index + 1 < slots.len() && center > slot_center(index + 1) {
                action = Some(TabAction::Move(index, index + 1));
            } else if index > 0 && center < slot_center(index - 1) {
                action = Some(TabAction::Move(index, index - 1));
            }
            if Some(index) == active {
                dragged_active = Some(rect);
            }
        }
        if response.drag_stopped() {
            ctx.data_mut(|d| d.remove::<f32>(grab_id));
        }
        rows.push((index, doc, rect, appear, response));
    }

    // --- The active tab: part of the sheet, moving on springs ----------------
    let target = dragged_active.or_else(|| rows.iter().find(|r| Some(r.0) == active).map(|r| r.2));
    let hump = target.map(|t| {
        let (x0, x1) = (t.left().max(tabs_area.left()), t.right().min(tabs_area.right()));
        let time = if dragged_active.is_some() { 0.0 } else { options.anim_time };
        let owner = active.and_then(|a| docs.get(a)).map_or(0, |d| d.id);
        let (x0, x1) = chrome::spring_edges(&ctx, Id::unique("tab_hump"), sheet.left(), owner, x0, x1, time);
        Hump { x0, x1, top }
    });
    if let Some(h) = &hump {
        chrome::paint_hump(&painter.with_clip_rect(ctx.content_rect()), sheet, h, theme.bg, theme.canvas);
    }

    // --- Hover states, then hairlines between the plain tabs -----------------
    let hovers: Vec<f32> = rows
        .iter()
        .map(|(_, _, _, _, response)| {
            let hovered = response.hovered() || response.contains_pointer();
            ctx.animate_bool_with_time(response.id.with("hover"), hovered, options.anim_time * 0.6)
        })
        .collect();
    for i in 0..rows.len().saturating_sub(1) {
        let x = rows[i].2.right();
        let near_hump = hump.is_some_and(|h| x > h.x0 - 14.0 && x < h.x1 + 14.0);
        let hovered = hovers[i].max(hovers[i + 1]);
        let alpha = (1.0 - hovered) * rows[i].3.min(rows[i + 1].3);
        if !near_hump && alpha > 0.0 {
            painter.with_clip_rect(tabs_area).vline(x, (cy - 8.0)..=(cy + 8.0), Stroke::new(1.0, theme.border.gamma_multiply(alpha)));
        }
    }

    // --- Labels on top -------------------------------------------------------
    for (row, (index, doc, rect, appear, response)) in rows.into_iter().enumerate() {
        let is_active = Some(index) == active;
        let hover_t = hovers[row];
        let close_rect = close_rect_of(rect, cy);
        let close = ui.interact(close_rect.intersect(tabs_area), response.id.with("close"), Sense::click());
        let hovered = response.hovered() || close.hovered();
        // A press that starts on the close button closes; it doesn't switch.
        let on_close = ui.input(|i| i.pointer.press_origin()).is_some_and(|p| close_rect.contains(p));
        let clip = painter.with_clip_rect(rect.intersect(tabs_area));
        if !is_active && hover_t > 0.0 {
            let bg = Rect::from_min_max(pos2(rect.left() + 4.0, top + 3.0), pos2(rect.right() - 4.0, bottom - 5.0));
            clip.rect_filled(bg, 7.0, theme.surface.gamma_multiply(0.5 * hover_t));
        }

        let path = doc.path.as_deref().unwrap_or(std::path::Path::new(""));
        let mark_alpha = if is_active { 1.0 } else { 0.45 + 0.55 * hover_t };
        let mark_center = pos2(rect.left() + PAD_X + MARK / 2.0, cy);
        icons::file_mark(&clip, mark_center, MARK, icons::file_color(path, theme.text_dim).gamma_multiply(mark_alpha * appear));

        let (name, hint) = &labels[index];
        let color = if is_active { theme.text } else { lerp(theme.text_dim, theme.text, hover_t * 0.7) };
        let text_clip = clip.with_clip_rect(Rect::from_min_max(rect.min, pos2(close_rect.left() - 2.0, rect.bottom())));
        let painted = text_clip.text(pos2(rect.left() + PAD_X + MARK + 9.0, cy), Align2::LEFT_CENTER, name, font.clone(), color.gamma_multiply(appear));
        if let Some(hint) = hint {
            let pos = pos2(painted.right() + 6.0, cy);
            text_clip.text(pos, Align2::LEFT_CENTER, hint, font.clone(), theme.text_dim.gamma_multiply(0.7 * appear));
        }

        // Close button, or a dot for unsaved changes.
        if close.hovered() {
            clip.rect_filled(close_rect, 5.0, theme.surface);
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        if hovered || (is_active && !doc.is_dirty()) {
            let c = if close.hovered() { theme.text } else { theme.text_dim };
            let alpha = if hovered { 1.0 } else { 0.6 };
            icons::paint(&clip, icons::icon_rect(close_rect.center(), 12.0), Icon::Close, c.gamma_multiply(alpha));
        } else if doc.is_dirty() {
            clip.circle_filled(close_rect.center(), 3.5, theme.accent);
        }

        if close.clicked() || response.middle_clicked() {
            action = Some(TabAction::Close(index));
        } else if (response.clicked() || response.is_pointer_button_down_on() && !is_active && !on_close) && action.is_none() {
            action = Some(TabAction::Activate(index));
        }
        if let Some(path) = &doc.path {
            let keys = if index < 9 { format!("   Ctrl+{}", index + 1) } else { String::new() };
            response.on_hover_text_at_pointer(format!("{}{keys}", path.display()));
        }
    }

    // "+" right after the last tab.
    let plus_left = if overflow { tabs_area.right() } else { area.left() + x - shown_scroll };
    if plus_button(ui, pos2(plus_left + NEW_BUTTON_W / 2.0, cy), theme, options.anim_time) {
        action = Some(TabAction::New);
    }
    (action, hump)
}

fn close_rect_of(tab: Rect, cy: f32) -> Rect {
    Rect::from_center_size(pos2(tab.right() - 8.0 - CLOSE_SIZE / 2.0, cy), vec2(CLOSE_SIZE, CLOSE_SIZE))
}

/// With no files open, the sheet shows the start page under a "Start" tab.
fn start_tab(ui: &mut Ui, area: Rect, sheet: Rect, theme: &Theme, options: &TabBarOptions, font: &FontId) -> (Option<TabAction>, Option<Hump>) {
    let ctx = ui.ctx().clone();
    let painter = ui.painter().with_clip_rect(ctx.content_rect());
    let top = area.top() + chrome::TAB_TOP;
    let cy = (top + sheet.top()) / 2.0;
    let name_w = painter.layout_no_wrap("Start".into(), font.clone(), theme.text).size().x;
    let w = PAD_X + name_w + PAD_X + 8.0;
    let (x0, x1) = chrome::spring_edges(&ctx, Id::unique("tab_hump"), sheet.left(), START_OWNER, area.left(), area.left() + w, options.anim_time);
    let hump = Hump { x0, x1, top };
    chrome::paint_hump(&painter, sheet, &hump, theme.bg, theme.canvas);
    let clip = painter.with_clip_rect(Rect::from_min_max(pos2(x0, top), pos2(x1, sheet.top())));
    clip.text(pos2(x0 + PAD_X + 4.0, cy), Align2::LEFT_CENTER, "Start", font.clone(), theme.text);
    let new = plus_button(ui, pos2(x1 + NEW_BUTTON_W / 2.0, cy), theme, options.anim_time);
    (new.then_some(TabAction::New), Some(hump))
}

/// The "+" for a new file. True when clicked.
fn plus_button(ui: &mut Ui, center: egui::Pos2, theme: &Theme, anim_time: f32) -> bool {
    let rect = Rect::from_center_size(center, vec2(26.0, 26.0));
    let plus = ui.interact(rect, Id::unique("tab_new"), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(plus.id, plus.hovered(), anim_time * 0.6);
    if hover > 0.0 {
        ui.painter().rect_filled(rect, 7.0, theme.surface.gamma_multiply(hover));
    }
    if plus.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    icons::paint(ui.painter(), icons::icon_rect(rect.center(), 13.0), Icon::Plus, lerp(theme.text_dim, theme.text, hover));
    plus.on_hover_text("New file (Ctrl+N)").clicked()
}

/// 0 → 1 while a freshly opened tab slides in.
fn appear_factor(doc: &Document, anim_time: f32) -> f32 {
    if anim_time <= 0.0 {
        return 1.0;
    }
    let t = (doc.opened_at.elapsed().as_secs_f32() / anim_time).min(1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Tab names; files with the same name get their parent folder as a hint.
fn tab_labels(docs: &[Document]) -> Vec<(String, Option<String>)> {
    let names: Vec<String> = docs.iter().map(Document::file_name).collect();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for name in &names {
        *counts.entry(name.as_str()).or_default() += 1;
    }
    docs.iter()
        .zip(&names)
        .map(|(doc, name)| {
            let hint = (counts[name.as_str()] > 1)
                .then(|| doc.path.as_ref()?.parent()?.file_name().map(|p| p.to_string_lossy().into_owned()))
                .flatten();
            (name.clone(), hint)
        })
        .collect()
}
