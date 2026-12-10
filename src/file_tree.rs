//! Lazily loaded folder tree for the sidebar.

use crate::icons;
use crate::theme::Theme;
use eframe::egui::{Align2, CursorIcon, FontId, Id, Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Folders that are almost never interesting to browse and can be huge.
pub const SKIPPED_DIRS: &[&str] = &[".git", "target", "node_modules"];
/// Suffix of the temporary file written while saving.
pub const TEMP_SUFFIX: &str = ".codepad-tmp";

pub struct Node {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    /// `None` until the folder is expanded for the first time.
    children: Option<Vec<Node>>,
}

impl Node {
    pub fn new(path: &Path) -> Self {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        Self { path: path.to_path_buf(), name, is_dir: path.is_dir(), children: None }
    }

    fn load_children(&mut self) -> &mut Vec<Node> {
        self.children.get_or_insert_with(|| {
            let mut nodes: Vec<Node> = std::fs::read_dir(&self.path)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| Node::new(&entry.path()))
                .filter(|node| !(node.is_dir && SKIPPED_DIRS.contains(&node.name.as_str())))
                // Leftovers of an interrupted save.
                .filter(|node| !node.name.ends_with(TEMP_SUFFIX))
                .collect();
            // Folders first, then files, both alphabetical (case-insensitive).
            nodes.sort_by_key(|n| (!n.is_dir, n.name.to_lowercase()));
            nodes
        })
    }

    /// Draws the children of this (root) node.
    pub fn ui_root(&mut self, ui: &mut Ui, selected: &mut Option<PathBuf>, style: &TreeStyle<'_>) {
        ui.spacing_mut().item_spacing.y = 1.0;
        for child in self.load_children() {
            child.ui(ui, selected, 0, style);
        }
    }

    fn ui(&mut self, ui: &mut Ui, selected: &mut Option<PathBuf>, depth: usize, style: &TreeStyle<'_>) {
        let ctx = ui.ctx().clone();
        let theme = style.theme;
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
        let id = Id::unique(("tree_row", &self.path));
        let is_selected = !self.is_dir && selected.as_deref() == Some(self.path.as_path());
        let hover = ctx.animate_bool_with_time(id.with("hover"), response.hovered(), style.anim * 0.6);
        let active = ctx.animate_bool_with_time(id.with("active"), is_selected, style.anim);
        let painter = ui.painter_at(rect.intersect(ui.clip_rect()));

        // Background: hover and the open file.
        if hover > 0.0 && active < 1.0 {
            painter.rect_filled(rect, 6.0, theme.surface.gamma_multiply(0.55 * hover * (1.0 - active)));
        }
        if active > 0.0 {
            painter.rect_filled(rect, 6.0, theme.accent.gamma_multiply(0.13 * active));
            let bar = Rect::from_min_size(pos2(rect.left(), rect.top() + 6.0), vec2(2.5, (ROW_H - 12.0) * active));
            painter.rect_filled(bar, 1.5, theme.accent.gamma_multiply(active));
        }

        // Indent guides.
        for d in 0..depth {
            let x = rect.left() + INDENT_LEFT + d as f32 * INDENT + 5.0;
            painter.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(1.0, theme.border.gamma_multiply(0.8)));
        }

        let x = rect.left() + INDENT_LEFT + depth as f32 * INDENT;
        let font = FontId::proportional(style.font_size * 0.95);
        let text_color = if is_selected { theme.text } else { crate::chrome::lerp(theme.text_dim, theme.text, 0.55 + 0.45 * hover) };
        let text_clip = painter.with_clip_rect(Rect::from_min_max(rect.min, pos2(rect.right() - 18.0, rect.bottom())));

        if self.is_dir {
            let open_id = id.with("open");
            let mut open = ctx.data_mut(|d| *d.get_persisted_mut_or_default::<bool>(open_id));
            if response.clicked() {
                open = !open;
                ctx.data_mut(|d| d.insert_persisted(open_id, open));
            }
            let t = ctx.animate_bool_with_time(open_id.with("anim"), open, style.anim);
            icons::chevron(&painter, pos2(x + 5.0, rect.center().y), 10.0, t, theme.text_dim);
            text_clip.text(pos2(x + 16.0, rect.center().y), Align2::LEFT_CENTER, &self.name, font, text_color);

            if t > 0.0 {
                self.children_ui(ui, selected, depth, style, open_id, t);
            }
        } else {
            let mark = icons::file_color(&self.path, theme.text_dim);
            icons::file_mark(&painter, pos2(x + 5.0, rect.center().y), 6.0, mark.gamma_multiply(0.6 + 0.4 * active.max(hover)));
            text_clip.text(pos2(x + 16.0, rect.center().y), Align2::LEFT_CENTER, &self.name, font, text_color);
            if style.dirty.contains(&self.path) {
                painter.circle_filled(pos2(rect.right() - 10.0, rect.center().y), 3.5, theme.accent);
            }
            if response.clicked() {
                *selected = Some(self.path.clone());
            }
        }
        if response.hovered() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
    }

    /// The children of an open folder; while opening or closing they are clipped
    /// to a growing (or shrinking) height.
    fn children_ui(&mut self, ui: &mut Ui, selected: &mut Option<PathBuf>, depth: usize, style: &TreeStyle<'_>, id: Id, t: f32) {
        let height_id = id.with("height");
        let full: f32 = ui.ctx().data(|d| d.get_temp(height_id)).unwrap_or(0.0);
        let shown = if t >= 1.0 { f32::INFINITY } else { full * t };
        let top = ui.cursor().min;
        let width = ui.available_width();
        let mut child = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(top, vec2(width, 100_000.0))));
        child.spacing_mut().item_spacing.y = 1.0;
        let clip = Rect::from_min_size(top, vec2(width, shown.min(100_000.0)));
        child.set_clip_rect(clip.intersect(ui.clip_rect()));
        if t < 1.0 {
            child.multiply_opacity(t);
        }
        for node in self.load_children() {
            node.ui(&mut child, selected, depth + 1, style);
        }
        let height = child.min_rect().height();
        ui.ctx().data_mut(|d| d.insert_temp(height_id, height));
        let used = if t >= 1.0 { height } else { (height * t).min(height) };
        if used > 0.0 {
            ui.allocate_exact_size(vec2(width, used), Sense::hover());
        }
    }
}

const ROW_H: f32 = 26.0;
const INDENT: f32 = 14.0;
const INDENT_LEFT: f32 = 10.0;

/// What the tree needs to know to draw itself.
pub struct TreeStyle<'a> {
    pub theme: &'a Theme,
    pub font_size: f32,
    /// Seconds for one animation (0 = effects off).
    pub anim: f32,
    /// Files with unsaved changes.
    pub dirty: &'a HashSet<PathBuf>,
}
