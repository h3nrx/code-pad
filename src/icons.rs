//! Hand-drawn line icons (no emoji, no icon font) and file-type colors.
//!
//! Every icon is drawn on a 16 x 16 grid and scaled into the given rectangle,
//! so they stay crisp at any size and take the theme's colors.

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Files,
    Search,
    Command,
    Settings,
    Plus,
    Close,
    ChevronRight,
    Minimize,
    Maximize,
    Restore,
    Folder,
    ArrowUp,
    ArrowDown,
    Replace,
}

/// Draws `icon` into `rect` with lines of `color`.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let scale = rect.width().min(rect.height()) / 16.0;
    let origin = rect.center() - eframe::egui::vec2(8.0, 8.0) * scale;
    let p = |x: f32, y: f32| origin + eframe::egui::vec2(x, y) * scale;
    let stroke = Stroke::new((1.35 * scale).clamp(1.0, 2.2), color);
    let line = |points: &[(f32, f32)]| {
        let pts: Vec<Pos2> = points.iter().map(|&(x, y)| p(x, y)).collect();
        painter.add(Shape::line(pts, stroke));
    };
    let closed = |points: &[(f32, f32)]| {
        let pts: Vec<Pos2> = points.iter().map(|&(x, y)| p(x, y)).collect();
        painter.add(Shape::closed_line(pts, stroke));
    };

    match icon {
        Icon::Files => {
            line(&[(6.0, 3.5), (6.0, 1.8), (10.2, 1.8), (13.2, 4.8), (13.2, 11.2), (11.5, 11.2)]);
            closed(&[(2.8, 4.5), (7.5, 4.5), (10.8, 7.8), (10.8, 14.2), (2.8, 14.2)]);
            line(&[(7.5, 4.5), (7.5, 7.8), (10.8, 7.8)]);
        }
        Icon::Search => {
            painter.circle_stroke(p(7.0, 7.0), 4.6 * scale, stroke);
            line(&[(10.4, 10.4), (14.0, 14.0)]);
        }
        Icon::Command => {
            line(&[(2.8, 4.5), (6.8, 8.0), (2.8, 11.5)]);
            line(&[(8.5, 12.0), (13.5, 12.0)]);
        }
        Icon::Settings => {
            // Two sliders with round knobs: few lines, still readable when small.
            for (y, knob) in [(4.8, 10.2), (11.2, 5.8)] {
                line(&[(1.8, y), (knob - 2.6, y)]);
                line(&[(knob + 2.6, y), (14.2, y)]);
                painter.circle_stroke(p(knob, y), 2.3 * scale, stroke);
            }
        }
        Icon::Plus => {
            line(&[(8.0, 3.0), (8.0, 13.0)]);
            line(&[(3.0, 8.0), (13.0, 8.0)]);
        }
        Icon::Close => {
            line(&[(4.2, 4.2), (11.8, 11.8)]);
            line(&[(11.8, 4.2), (4.2, 11.8)]);
        }
        Icon::ChevronRight => line(&[(6.2, 3.8), (10.2, 8.0), (6.2, 12.2)]),
        Icon::Minimize => line(&[(3.0, 8.5), (13.0, 8.5)]),
        Icon::Maximize => {
            painter.rect_stroke(
                Rect::from_min_max(p(3.5, 3.5), p(12.5, 12.5)),
                1.5 * scale,
                stroke,
                eframe::egui::StrokeKind::Middle,
            );
        }
        Icon::Restore => {
            painter.rect_stroke(
                Rect::from_min_max(p(3.0, 5.5), p(10.5, 13.0)),
                1.2 * scale,
                stroke,
                eframe::egui::StrokeKind::Middle,
            );
            line(&[(5.5, 5.5), (5.5, 3.0), (13.0, 3.0), (13.0, 10.5), (10.5, 10.5)]);
        }
        Icon::Folder => closed(&[(1.8, 4.0), (6.0, 4.0), (7.6, 5.8), (14.2, 5.8), (14.2, 12.8), (1.8, 12.8)]),
        Icon::ArrowUp => {
            line(&[(8.0, 13.0), (8.0, 3.2)]);
            line(&[(4.0, 7.0), (8.0, 3.0), (12.0, 7.0)]);
        }
        Icon::ArrowDown => {
            line(&[(8.0, 3.0), (8.0, 12.8)]);
            line(&[(4.0, 9.0), (8.0, 13.0), (12.0, 9.0)]);
        }
        Icon::Replace => {
            line(&[(2.5, 6.0), (11.5, 6.0)]);
            line(&[(9.0, 3.5), (11.5, 6.0), (9.0, 8.5)]);
            line(&[(13.5, 10.5), (4.5, 10.5)]);
            line(&[(7.0, 8.0), (4.5, 10.5), (7.0, 13.0)]);
        }
    }
}

/// The app icon for the window and the taskbar.
pub fn app_icon() -> eframe::egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).expect("bundled icon is a valid PNG")
}

/// A chevron that turns from pointing right (t = 0) to pointing down (t = 1).
pub fn chevron(painter: &Painter, center: Pos2, size: f32, t: f32, color: Color32) {
    let angle = t.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
    let (sin, cos) = angle.sin_cos();
    let s = size / 8.0;
    let rotate = |x: f32, y: f32| center + eframe::egui::vec2((x * cos - y * sin) * s, (x * sin + y * cos) * s);
    let points = vec![rotate(-1.8, -3.6), rotate(1.8, 0.0), rotate(-1.8, 3.6)];
    painter.add(Shape::line(points, Stroke::new(1.4, color)));
}

/// A small rounded square in the file type's color (instead of file icons).
pub fn file_mark(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    painter.rect_filled(Rect::from_center_size(center, eframe::egui::vec2(size, size)), size * 0.3, color);
}

/// Color that stands for a file type.
pub fn file_color(path: &Path, fallback: Color32) -> Color32 {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let rgb = |r, g, b| Color32::from_rgb(r, g, b);
    match name.as_str() {
        "cargo.toml" | "cargo.lock" => return rgb(0xf0, 0x85, 0x5a),
        "dockerfile" => return rgb(0x4f, 0x9c, 0xf0),
        ".gitignore" | ".gitattributes" => return rgb(0xf0, 0x6e, 0x4f),
        _ => {}
    }
    match ext.as_str() {
        "rs" => rgb(0xf0, 0x85, 0x5a),
        "py" | "pyw" => rgb(0x5c, 0xa8, 0xf5),
        "js" | "mjs" | "cjs" | "jsx" => rgb(0xf2, 0xd0, 0x5c),
        "ts" | "tsx" => rgb(0x4f, 0x9c, 0xf0),
        "json" | "jsonc" => rgb(0xe8, 0xc0, 0x6a),
        "toml" | "yaml" | "yml" | "ini" | "cfg" | "conf" => rgb(0x9b, 0x8c, 0xf2),
        "md" | "markdown" | "txt" | "rst" => rgb(0x8a, 0xb4, 0xc9),
        "html" | "htm" | "xml" | "svg" => rgb(0xf0, 0x6e, 0x4f),
        "css" | "scss" | "sass" | "less" => rgb(0x56, 0x9c, 0xf0),
        "c" | "h" | "cpp" | "hpp" | "cc" | "cs" => rgb(0x7a, 0x9e, 0xf7),
        "go" => rgb(0x5f, 0xd4, 0xe6),
        "java" | "kt" => rgb(0xe0, 0x8a, 0x4a),
        "lua" | "luau" => rgb(0x6a, 0x7c, 0xf0),
        "sh" | "bash" | "ps1" | "bat" | "cmd" => rgb(0x8f, 0xd0, 0x6a),
        "sql" => rgb(0xe0, 0x9f, 0xe8),
        "png" | "jpg" | "jpeg" | "gif" | "ico" | "webp" => rgb(0xc9, 0x7c, 0xe8),
        _ => fallback,
    }
}

/// A square of `size` around `center`, for placing icons.
pub fn icon_rect(center: Pos2, size: f32) -> Rect {
    Rect::from_center_size(center, eframe::egui::vec2(size, size))
}
