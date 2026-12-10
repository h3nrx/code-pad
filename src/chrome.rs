//! The window's own chrome: sheets (sidebar, editor) with tabs that grow out
//! of their top edge, springy motion for those tabs, title bar buttons,
//! window resizing, the icon rail and small shared widgets.

use crate::icons::{self, Icon};
use crate::theme::Theme;
use eframe::egui::{
    self, Align2, Color32, Context, CornerRadius, CursorIcon, FontId, Id, Painter, Pos2, Rect, Response, Sense,
    Shape, Stroke, Ui, ViewportCommand, pos2, vec2,
};
use std::f32::consts::{FRAC_PI_2, PI};

pub const TITLE_H: f32 = 46.0;
pub const RAIL_W: f32 = 52.0;
pub const STATUS_H: f32 = 30.0;
/// Space between the sheets and the window edge.
pub const GAP: f32 = 8.0;
/// Corner radius of the sheets.
pub const SHEET_R: f32 = 10.0;
/// How far below the top of the title bar the tabs start.
pub const TAB_TOP: f32 = 8.0;
/// Top corners of a tab, and the curve where it flows into its sheet.
const TAB_R: f32 = 9.0;
const FILLET: f32 = 8.0;
const WINDOW_BUTTON_W: f32 = 46.0;
const RESIZE_EDGE: f32 = 5.0;

/// Paints the window background (one calm color).
pub fn paint_canvas(ctx: &Context, theme: &Theme) {
    let painter = ctx.layer_painter(egui::LayerId::background());
    painter.rect_filled(ctx.content_rect(), 0.0, theme.canvas);
}

// ----------------------------------------------------------------------
// Sheets and their tabs
// ----------------------------------------------------------------------

/// A tab that sticks up out of a sheet's top edge: from `x0` to `x1`, its
/// top at `top`. The sheet and the tab are drawn as one shape.
#[derive(Clone, Copy, Debug)]
pub struct Hump {
    pub x0: f32,
    pub x1: f32,
    pub top: f32,
}

/// Corner and curve sizes where a tab meets its sheet. A tab right at the
/// sheet's edge continues that edge straight up (like a folder tab); further
/// in, the sheet keeps its round corner and the tab flows out with a curve.
struct Joint {
    /// Curves at the tab's left and right foot.
    fillet_l: f32,
    fillet_r: f32,
    /// The sheet's top corners.
    corner_l: f32,
    corner_r: f32,
    /// The tab's own top corners.
    tab_r: f32,
}

fn joint(sheet: Rect, hump: Option<&Hump>) -> Joint {
    let Some(h) = hump else {
        return Joint { fillet_l: 0.0, fillet_r: 0.0, corner_l: SHEET_R, corner_r: SHEET_R, tab_r: 0.0 };
    };
    let room = SHEET_R + FILLET;
    let left = ((h.x0 - sheet.left()).max(0.0) / room).min(1.0);
    let right = ((sheet.right() - h.x1).max(0.0) / room).min(1.0);
    Joint {
        fillet_l: FILLET * left,
        fillet_r: FILLET * right,
        corner_l: SHEET_R * left,
        corner_r: SHEET_R * right,
        tab_r: TAB_R.min((h.x1 - h.x0) / 2.0).min((sheet.top() - h.top) / 2.0).max(0.0),
    }
}

/// Corner radii for filling a sheet that has `hump` on top.
pub fn sheet_corners(sheet: Rect, hump: Option<&Hump>) -> CornerRadius {
    let j = joint(sheet, hump);
    let r = SHEET_R as u8;
    CornerRadius { nw: j.corner_l.round() as u8, ne: j.corner_r.round() as u8, sw: r, se: r }
}

/// Fills a sheet (with square-ish top corners where its tab needs them).
pub fn paint_sheet(painter: &Painter, sheet: Rect, hump: Option<&Hump>, fill: Color32) {
    painter.rect_filled(sheet, sheet_corners(sheet, hump), fill);
}

/// Fills the tab part of a sheet, including the curves at its feet.
/// `canvas` is the color around the sheet (the curves are cut out of it).
pub fn paint_hump(painter: &Painter, sheet: Rect, hump: &Hump, fill: Color32, canvas: Color32) {
    let j = joint(sheet, Some(hump));
    let t = sheet.top();
    let r = j.tab_r.round() as u8;
    let body = Rect::from_min_max(pos2(hump.x0, hump.top), pos2(hump.x1, t + 1.0));
    painter.rect_filled(body, CornerRadius { nw: r, ne: r, sw: 0, se: 0 }, fill);
    for (fillet, edge, dir) in [(j.fillet_l, hump.x0, -1.0), (j.fillet_r, hump.x1, 1.0)] {
        if fillet < 0.5 {
            continue;
        }
        let square = Rect::from_two_pos(pos2(edge, t + 1.0), pos2(edge + dir * fillet, t - fillet));
        painter.rect_filled(square, 0.0, fill);
        let cut = painter.with_clip_rect(square);
        cut.circle_filled(pos2(edge + dir * fillet, t - fillet), fillet, canvas);
    }
}

/// The outline around a sheet and its tab, as one line.
pub fn sheet_outline(painter: &Painter, sheet: Rect, hump: Option<&Hump>, color: Color32) {
    let j = joint(sheet, hump);
    let s = sheet.shrink(0.5);
    let mut points: Vec<Pos2> = Vec::with_capacity(80);
    let mut arc = |center: Pos2, radius: f32, from: f32, to: f32| {
        if radius < 0.05 {
            points.push(center);
            return;
        }
        let steps = ((radius * 0.9).ceil() as usize).clamp(3, 10);
        for i in 0..=steps {
            let a = from + (to - from) * i as f32 / steps as f32;
            points.push(center + vec2(a.cos(), a.sin()) * radius);
        }
    };
    let (l, r, t, b) = (s.left(), s.right(), s.top(), s.bottom());
    arc(pos2(l + j.corner_l, t + j.corner_l), j.corner_l, PI, 1.5 * PI);
    if let Some(h) = hump {
        let (x0, x1, top) = (h.x0 + 0.5, h.x1 - 0.5, h.top + 0.5);
        arc(pos2(x0 - j.fillet_l, t - j.fillet_l), j.fillet_l, FRAC_PI_2, 0.0);
        arc(pos2(x0 + j.tab_r, top + j.tab_r), j.tab_r, PI, 1.5 * PI);
        arc(pos2(x1 - j.tab_r, top + j.tab_r), j.tab_r, 1.5 * PI, 2.0 * PI);
        arc(pos2(x1 + j.fillet_r, t - j.fillet_r), j.fillet_r, PI, FRAC_PI_2);
    }
    arc(pos2(r - j.corner_r, t + j.corner_r), j.corner_r, 1.5 * PI, 2.0 * PI);
    arc(pos2(r - SHEET_R, b - SHEET_R), SHEET_R, 0.0, FRAC_PI_2);
    arc(pos2(l + SHEET_R, b - SHEET_R), SHEET_R, FRAC_PI_2, PI);
    painter.add(Shape::closed_line(points, Stroke::new(1.0, color)));
}

// ----------------------------------------------------------------------
// Springs
// ----------------------------------------------------------------------

#[derive(Clone, Copy, Default)]
struct Edges {
    /// Edges relative to the origin they were measured from.
    x0: f32,
    x1: f32,
    v0: f32,
    v1: f32,
    /// What the shape belongs to (a tab, a folder).
    owner: u64,
    /// Still travelling after the owner changed.
    moving: bool,
    ready: bool,
}

/// Moves both edges of a tab toward `x0..x1` like springs. The edge in front
/// is stiffer than the one behind, so the tab stretches on its way over and
/// pulls itself together when it arrives.
///
/// The springs only run when `owner` changes (another tab became active).
/// While the same owner just moves (its sheet is resized, a neighbour closes)
/// the shape sticks to it. Positions are kept relative to `origin`, the left
/// edge of the sheet, so a sheet that moves carries the shape along.
/// `time` scales the motion (0 = jump).
pub fn spring_edges(ctx: &Context, id: Id, origin: f32, owner: u64, x0: f32, x1: f32, time: f32) -> (f32, f32) {
    let (t0, t1) = (x0 - origin, x1 - origin);
    let mut e = ctx.data(|d| d.get_temp::<Edges>(id)).unwrap_or_default();
    if e.ready && e.owner != owner {
        e.owner = owner;
        e.moving = true;
    }
    if !e.ready || time <= 0.0 || !e.moving {
        e = Edges { x0: t0, x1: t1, v0: 0.0, v1: 0.0, owner, moving: false, ready: true };
    } else {
        let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 1.0 / 20.0);
        // Natural frequencies; `time` is the length of a normal UI animation.
        let (fast, slow) = (6.2 / time, 3.4 / time);
        let moving_right = t0 + t1 > e.x0 + e.x1;
        let (w0, w1) = if moving_right { (slow, fast) } else { (fast, slow) };
        let steps = (dt / (1.0 / 240.0)).ceil().max(1.0) as usize;
        let h = dt / steps as f32;
        for _ in 0..steps {
            spring_step(&mut e.x0, &mut e.v0, t0, w0, h);
            spring_step(&mut e.x1, &mut e.v1, t1, w1, h);
        }
        let settled = (e.x0 - t0).abs() < 0.3 && (e.x1 - t1).abs() < 0.3 && e.v0.abs() < 3.0 && e.v1.abs() < 3.0;
        if settled {
            e = Edges { x0: t0, x1: t1, v0: 0.0, v1: 0.0, owner, moving: false, ready: true };
        } else {
            ctx.request_repaint();
        }
    }
    ctx.data_mut(|d| d.insert_temp(id, e));
    (origin + e.x0, origin + e.x1.max(e.x0 + 4.0))
}

/// One step of a critically damped spring (no overshoot).
fn spring_step(x: &mut f32, v: &mut f32, target: f32, w: f32, dt: f32) {
    let a = w * w * (target - *x) - 2.0 * w * *v;
    *v += a * dt;
    *x += *v * dt;
}

// ----------------------------------------------------------------------
// Text
// ----------------------------------------------------------------------

/// Paints a line of interface text; returns where it ended up.
pub fn text(painter: &Painter, pos: Pos2, align: Align2, text: &str, size: f32, color: Color32) -> Rect {
    painter.text(pos, align, text, FontId::proportional(size), color)
}

/// Cuts `text` at the end with "…" until it fits `width`.
pub fn fit_end(painter: &Painter, text: &str, font: &FontId, width: f32) -> String {
    let fits = |s: &str| painter.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE).size().x <= width;
    if fits(text) {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    for keep in (1..chars.len()).rev() {
        let short: String = chars[..keep].iter().collect::<String>() + "…";
        if fits(&short) {
            return short;
        }
    }
    "…".to_string()
}

/// Shortens `text` in the middle ("C:\Users\…\Code Pad") until it fits `width`.
pub fn fit_middle(painter: &Painter, text: &str, font: &FontId, width: f32) -> Option<String> {
    let fits = |s: &str| painter.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE).size().x <= width;
    if fits(text) {
        return Some(text.to_string());
    }
    let chars: Vec<char> = text.chars().collect();
    let mut keep = chars.len();
    while keep > 4 {
        keep -= 1;
        let head: String = chars[..keep / 2].iter().collect();
        let tail: String = chars[chars.len() - (keep - keep / 2)..].iter().collect();
        let short = format!("{head}…{tail}");
        if fits(&short) {
            return Some(short);
        }
    }
    None
}

// ----------------------------------------------------------------------
// Window: dragging, resizing, buttons
// ----------------------------------------------------------------------

pub enum WindowAction {
    Minimize,
    ToggleMaximize,
    Close,
}

/// Lets the user resize the frameless window from its edges.
pub fn resize_edges(ctx: &Context) {
    use egui::viewport::ResizeDirection as Dir;
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if maximized {
        return;
    }
    let rect = ctx.content_rect();
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let e = RESIZE_EDGE;
    let (left, right) = (pos.x - rect.left() < e, rect.right() - pos.x < e);
    let (top, bottom) = (pos.y - rect.top() < e, rect.bottom() - pos.y < e);
    let direction = match (left, right, top, bottom) {
        (true, _, true, _) => Some((Dir::NorthWest, CursorIcon::ResizeNorthWest)),
        (_, true, true, _) => Some((Dir::NorthEast, CursorIcon::ResizeNorthEast)),
        (true, _, _, true) => Some((Dir::SouthWest, CursorIcon::ResizeSouthWest)),
        (_, true, _, true) => Some((Dir::SouthEast, CursorIcon::ResizeSouthEast)),
        (true, ..) => Some((Dir::West, CursorIcon::ResizeWest)),
        (_, true, ..) => Some((Dir::East, CursorIcon::ResizeEast)),
        (_, _, true, _) => Some((Dir::North, CursorIcon::ResizeNorth)),
        (_, _, _, true) => Some((Dir::South, CursorIcon::ResizeSouth)),
        _ => None,
    };
    if let Some((dir, cursor)) = direction {
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }
}

/// The empty part of the title bar: drag to move, double-click to maximize.
pub fn title_drag_area(ui: &Ui, rect: Rect) {
    let response = ui.interact(rect, Id::unique("title_drag"), Sense::click_and_drag());
    if response.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if response.double_clicked() {
        toggle_maximize(ui.ctx());
    }
}

pub fn toggle_maximize(ctx: &Context) {
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
}

/// Minimize / maximize / close, drawn at the right end of `bar`.
pub fn window_buttons(ui: &Ui, bar: Rect, theme: &Theme, fade: f32) -> Option<WindowAction> {
    let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
    let buttons = [
        (Icon::Minimize, WindowAction::Minimize),
        (if maximized { Icon::Restore } else { Icon::Maximize }, WindowAction::ToggleMaximize),
        (Icon::Close, WindowAction::Close),
    ];
    let mut action = None;
    for (i, (icon, kind)) in buttons.into_iter().enumerate() {
        let x = bar.right() - WINDOW_BUTTON_W * (3 - i) as f32;
        let rect = Rect::from_min_size(pos2(x, bar.top()), vec2(WINDOW_BUTTON_W, bar.height() - TAB_TOP));
        let response = ui.interact(rect, Id::unique(("window_button", i)), Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), fade);
        let is_close = matches!(kind, WindowAction::Close);
        let close_red = Color32::from_rgb(0xe5, 0x48, 0x4d);
        if hover > 0.0 {
            let fill = if is_close { close_red } else { theme.surface };
            // Hangs from the top edge: only the lower corners are round.
            let corners = if is_close { CornerRadius { sw: 8, ..CornerRadius::ZERO } } else { CornerRadius { sw: 8, se: 8, ..CornerRadius::ZERO } };
            ui.painter().rect_filled(rect, corners, fill.gamma_multiply(hover));
        }
        let color = if is_close && hover > 0.5 { Color32::WHITE } else { lerp(theme.text_dim, theme.text, hover) };
        icons::paint(ui.painter(), icons::icon_rect(rect.center(), 12.0), icon, color);
        if response.clicked() {
            action = Some(kind);
        }
    }
    action
}

pub fn window_buttons_width() -> f32 {
    WINDOW_BUTTON_W * 3.0
}

// ----------------------------------------------------------------------
// Icon rail
// ----------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RailItem {
    Files,
    Search,
    Commands,
    Settings,
}

/// The slim column of icons on the left. `active` says which items are "on",
/// `disabled` which can't be used right now.
pub fn rail(ui: &mut Ui, rect: Rect, theme: &Theme, active: &[RailItem], disabled: &[RailItem], anim: f32) -> Option<RailItem> {
    let size = 36.0;
    let top_items = [
        (RailItem::Files, Icon::Files, "Files  (Ctrl+B)"),
        (RailItem::Search, Icon::Search, "Find in file  (Ctrl+F)"),
        (RailItem::Commands, Icon::Command, "Commands  (Ctrl+Shift+P)"),
    ];
    let mut slots: Vec<(RailItem, Icon, &str, Rect)> = top_items
        .iter()
        .enumerate()
        .map(|(i, &(item, icon, tip))| {
            let center = pos2(rect.center().x, rect.top() + size / 2.0 + i as f32 * (size + 6.0));
            (item, icon, tip, Rect::from_center_size(center, vec2(size, size)))
        })
        .collect();
    let settings_center = pos2(rect.center().x, rect.bottom() - size / 2.0);
    slots.push((RailItem::Settings, Icon::Settings, "Settings  (Ctrl+,)", Rect::from_center_size(settings_center, vec2(size, size))));

    // A soft square glides to the first item that is on.
    let marked = slots.iter().find(|s| active.contains(&s.0)).map(|s| s.3);
    let visible = ui.ctx().animate_bool_with_time(Id::unique("rail_marker_on"), marked.is_some(), anim);
    if let Some(target) = marked.or_else(|| ui.ctx().data(|d| d.get_temp::<Rect>(Id::unique("rail_last")))) {
        ui.ctx().data_mut(|d| d.insert_temp(Id::unique("rail_last"), target));
        let y = animate(ui.ctx(), Id::unique("rail_marker_y"), target.center().y, anim);
        let pill = Rect::from_center_size(pos2(target.center().x, y), vec2(size, size));
        ui.painter().rect_filled(pill, 9.0, theme.surface.gamma_multiply(visible));
    }

    let mut clicked = None;
    for (item, icon, tip, slot) in slots {
        let off = disabled.contains(&item);
        let sense = if off { Sense::hover() } else { Sense::click() };
        let tip = if off && item == RailItem::Search { "Find in file  (open a file first)" } else { tip };
        let response = ui.interact(slot, Id::unique(("rail", item as u8)), sense).on_hover_text(tip);
        let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered() && !off, anim * 0.7);
        let on = active.contains(&item);
        if hover > 0.0 && !on {
            ui.painter().rect_filled(slot, 9.0, theme.surface.gamma_multiply(0.5 * hover));
        }
        let color = if off {
            theme.text_dim.gamma_multiply(0.35)
        } else if on {
            theme.accent
        } else {
            lerp(theme.text_dim, theme.text, hover)
        };
        icons::paint(ui.painter(), icons::icon_rect(slot.center(), 18.0), icon, color);
        if response.hovered() && !off {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if response.clicked() {
            clicked = Some(item);
        }
    }
    clicked
}

// ----------------------------------------------------------------------
// Small shared pieces
// ----------------------------------------------------------------------

/// A borderless icon button with a soft hover background.
pub fn icon_button(ui: &mut Ui, icon: Icon, size: f32, theme: &Theme, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.12);
    if hover > 0.0 {
        ui.painter().rect_filled(rect, CornerRadius::same(6), theme.surface.gamma_multiply(hover));
    }
    let color = lerp(theme.text_dim, theme.text, hover);
    icons::paint(ui.painter(), icons::icon_rect(rect.center(), rect.width() * 0.55), icon, color);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if tooltip.is_empty() { response } else { response.on_hover_text(tooltip) }
}

pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()), mix(a.a(), b.a()))
}

pub fn animate(ctx: &Context, id: Id, target: f32, time: f32) -> f32 {
    if time <= 0.0 { target } else { ctx.animate_value_with_time(id, target, time) }
}

/// Eased 0 → 1 for something that started `elapsed` seconds ago and takes `time`.
pub fn ease_in(elapsed: f32, time: f32) -> f32 {
    if time <= 0.0 {
        return 1.0;
    }
    let t = (elapsed / time).clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Smooth 0 → 1 → for a linear `t` (slow start and end).
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
