//! The settings window. Every change applies immediately and is saved automatically.

use crate::config::{Config, MAX_FONT_SIZE, MIN_FONT_SIZE};
use crate::theme::{self, Theme};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Id, Rect, Response, RichText, Sense, Stroke, Ui, pos2, vec2,
};
use std::path::Path;

const WINDOW_SIZE: egui::Vec2 = vec2(660.0, 460.0);
const NAV_WIDTH: f32 = 130.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Appearance,
    Editor,
    Effects,
    About,
}

pub struct SettingsWindow {
    pub open: bool,
    page: Page,
    /// Problems with user theme files, shown on the Appearance page.
    theme_errors: Vec<String>,
    notice: Option<String>,
}

impl Default for SettingsWindow {
    fn default() -> Self {
        Self { open: false, page: Page::Appearance, theme_errors: Vec::new(), notice: None }
    }
}

impl SettingsWindow {
    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    pub fn show(&mut self, ctx: &egui::Context, config: &mut Config, fonts: &[&str]) {
        // Dim the app behind the window; fades in and out with it.
        let k = ctx.animate_bool_with_time(Id::unique("settings_backdrop"), self.open, config.anim_time(0.18));
        if k <= 0.0 {
            return;
        }
        if self.open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.open = false;
        }
        let t = theme::by_name(&config.theme);
        // The dim layer is above the panels but below every window. (Among the windows it would
        // end up on top, because egui draws plain painter layers after them.)
        let window_id = Id::unique("settings_window");
        let backdrop = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, Id::unique("settings_dim")));
        backdrop.rect_filled(ctx.content_rect(), 0.0, Color32::from_black_alpha((70.0 * k) as u8));
        let mut open = self.open;
        // Never bigger than the window.
        let screen = ctx.content_rect();
        let size = vec2(WINDOW_SIZE.x.min(screen.width() - 60.0), WINDOW_SIZE.y.min(screen.height() - 110.0));
        let frame = egui::Frame::new()
            .fill(t.panel)
            .stroke(Stroke::new(1.0, t.border))
            .corner_radius(10)
            .inner_margin(18)
            .shadow(egui::Shadow { offset: [0, 10], blur: 40, spread: 0, color: Color32::from_black_alpha(90) });

        egui::Window::new("Settings")
            .id(window_id)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .fixed_size(size)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .frame(frame)
            .open(&mut open)
            .fade_in(true)
            .fade_out(true)
            .show(ctx, |ui| {
                ui.set_min_size(size);
                // Header.
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Settings").font(crate::fonts::light(config.font_size * 1.9)).color(t.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::chrome::icon_button(ui, crate::icons::Icon::Close, 28.0, t, "Close (Esc)").clicked() {
                            self.open = false;
                        }
                    });
                });
                ui.add_space(12.0);

                ui.horizontal_top(|ui| {
                    // Navigation.
                    ui.vertical(|ui| {
                        ui.set_width(NAV_WIDTH);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for (page, label) in [
                            (Page::Appearance, "Appearance"),
                            (Page::Editor, "Editor"),
                            (Page::Effects, "Effects"),
                            (Page::About, "About"),
                        ] {
                            if nav_row(ui, label, self.page == page, t).clicked() {
                                self.page = page;
                            }
                        }
                    });
                    ui.add_space(10.0);
                    let (line_rect, _) = ui.allocate_exact_size(vec2(1.0, size.y - 60.0), Sense::hover());
                    ui.painter().vline(line_rect.center().x, line_rect.y_range(), Stroke::new(1.0, t.border));
                    ui.add_space(14.0);

                    // Page content.
                    ui.vertical(|ui| {
                        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match self.page {
                            Page::Appearance => self.appearance(ui, config, t),
                            Page::Editor => editor_page(ui, config, fonts, t),
                            Page::Effects => effects_page(ui, config, t),
                            Page::About => about_page(ui, t),
                        });
                    });
                });
            });
        ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, window_id));
        if !open {
            self.open = false;
        }
    }

    fn appearance(&mut self, ui: &mut Ui, config: &mut Config, t: &Theme) {
        section(ui, "Theme", t);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
            for candidate in theme::all() {
                if theme_card(ui, candidate, candidate.name == config.theme, t).clicked() {
                    config.theme = candidate.name.clone();
                }
            }
        });
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            if ui.add(egui::Button::new("Create my own theme").fill(t.surface)).clicked() {
                match theme::create_user_theme(t) {
                    Ok(path) => {
                        self.theme_errors = theme::reload();
                        self.notice = Some(format!("Created {}", path.display()));
                        open_in_system(&path);
                    }
                    Err(err) => self.notice = Some(format!("Could not create theme: {err}")),
                }
            }
            if ui.add(egui::Button::new("Open themes folder").fill(t.surface)).clicked()
                && let Some(dir) = theme::themes_dir()
            {
                let _ = std::fs::create_dir_all(&dir);
                open_in_system(&dir);
            }
            if ui.add(egui::Button::new("Reload themes").fill(t.surface)).clicked() {
                self.theme_errors = theme::reload();
                self.notice = Some(if self.theme_errors.is_empty() {
                    format!("{} themes loaded", theme::all().len())
                } else {
                    "Some theme files have problems:".to_string()
                });
            }
        });
        if let Some(notice) = &self.notice {
            ui.add_space(6.0);
            ui.label(RichText::new(notice).small().color(t.text_dim));
        }
        for error in &self.theme_errors {
            ui.label(RichText::new(error).small().color(t.syntax.macro_));
        }

        ui.add_space(18.0);
        section(ui, "Interface size", t);
        // Applied when you let go: resizing the whole interface while the
        // slider is under the mouse would make it jump around.
        size_slider(ui, "ui_size", &mut config.font_size, 11.0..=20.0, 0.5, t);
    }
}

fn editor_page(ui: &mut Ui, config: &mut Config, fonts: &[&str], t: &Theme) {
    section(ui, "Font", t);
    egui::ComboBox::from_id_salt("editor_font")
        .selected_text(&config.editor_font)
        .width(220.0)
        .show_ui(ui, |ui| {
            for font in fonts {
                ui.selectable_value(&mut config.editor_font, font.to_string(), *font);
            }
        });
    if !fonts.contains(&config.editor_font.as_str()) {
        ui.label(RichText::new(format!("\"{}\" is not installed, using Hack.", config.editor_font)).small().color(t.text_dim));
    }

    ui.add_space(16.0);
    section(ui, "Font size", t);
    size_slider(ui, "editor_size", &mut config.editor_font_size, MIN_FONT_SIZE..=MAX_FONT_SIZE, 1.0, t);
    ui.label(RichText::new("Tip: Ctrl + Plus / Minus or Ctrl + mouse wheel zooms, Ctrl + 0 resets.").small().color(t.text_dim));

    ui.add_space(16.0);
    section(ui, "Preview", t);
    let sample = "fn greet(name: &str) -> String {\n    format!(\"Hello, {name}!\") // 0O il1 {}[]\n}";
    egui::Frame::new().fill(t.bg).corner_radius(8).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(sample).monospace().size(config.editor_font_size).color(t.text));
    });

    ui.add_space(16.0);
    section(ui, "Startup", t);
    toggle_row(
        ui,
        &mut config.restore_session,
        "Reopen files",
        "Open the files from last time again, with cursor and scroll position.",
        t,
    );
}

fn effects_page(ui: &mut Ui, config: &mut Config, t: &Theme) {
    section(ui, "Animations", t);
    toggle_row(ui, &mut config.effects.enabled, "Enable animations", "Master switch for everything below.", t);
    ui.add_space(12.0);
    let e = &mut config.effects;
    ui.add_enabled_ui(e.enabled, |ui| {
        ui.label("Speed");
        ui.add(egui::Slider::new(&mut e.speed, 0.5..=2.0).step_by(0.1).suffix("×"));
        ui.add_space(14.0);

        section(ui, "Editor", t);
        toggle_row(ui, &mut e.cursor_glide, "Gliding cursor", "The cursor and the line highlight slide to their new place.", t);
        ui.add_space(8.0);
        toggle_row(ui, &mut e.smooth_scroll, "Smooth scrolling", "Page Down, Ctrl+End and jumps scroll softly.", t);
        ui.add_space(8.0);
        toggle_row(ui, &mut e.typing_glow, "Typing glow", "New characters light up for a moment.", t);
        ui.add_space(8.0);
        toggle_row(ui, &mut e.sparks, "Sparks", "Tiny sparks fly from the cursor while you type.", t);
        ui.add_enabled_ui(e.sparks, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(46.0);
                ui.label("Amount");
                ui.add(egui::Slider::new(&mut e.spark_amount, 0.1..=1.0).show_value(false));
            });
        });
    });
}

fn about_page(ui: &mut Ui, t: &Theme) {
    ui.label(RichText::new("Code Pad").font(crate::fonts::light(34.0)).color(t.text));
    ui.label(RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION"))).color(t.text_dim));
    ui.add_space(14.0);
    section(ui, "Shortcuts", t);
    egui::Grid::new("shortcuts").num_columns(2).spacing(vec2(24.0, 6.0)).show(ui, |ui| {
        for (keys, action) in [
            ("Ctrl+P", "Go to file"),
            ("Ctrl+Shift+P", "All commands"),
            ("Ctrl+G", "Go to line"),
            ("Ctrl+F / Ctrl+H", "Find / Replace"),
            ("F3 / Shift+F3", "Next / previous match"),
            ("Ctrl+O", "Open folder"),
            ("Ctrl+N", "New file"),
            ("Ctrl+S / Ctrl+Shift+S", "Save / Save as"),
            ("Ctrl+W", "Close tab"),
            ("Ctrl+Tab", "Next tab"),
            ("Ctrl+1 … 9", "Go to tab 1 … 9"),
            ("Ctrl+B", "Toggle sidebar"),
            ("Ctrl+Plus / Minus / 0", "Zoom"),
            ("Ctrl+,", "Settings"),
        ] {
            ui.label(RichText::new(keys).monospace().color(t.accent));
            ui.label(RichText::new(action).color(t.text_dim));
            ui.end_row();
        }
    });
    ui.add_space(14.0);
    if let Some(path) = Config::settings_path()
        && ui.add(egui::Button::new("Open settings file").fill(t.surface)).clicked()
    {
        open_in_system(&path);
    }
}

// ----------------------------------------------------------------------
// Widgets
// ----------------------------------------------------------------------

fn section(ui: &mut Ui, title: &str, t: &Theme) {
    let size = ui.style().text_styles[&egui::TextStyle::Body].size;
    ui.label(RichText::new(title).size(size * 1.02).color(t.text));
    ui.add_space(6.0);
}

/// A page in the settings navigation; the selected one sits on a soft fill.
fn nav_row(ui: &mut Ui, label: &str, selected: bool, t: &Theme) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(NAV_WIDTH, 34.0), Sense::click());
    let sel = ui.ctx().animate_bool_with_time(response.id.with("sel"), selected, 0.15);
    let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.12);
    let painter = ui.painter();
    let fill = (0.9 * sel).max(0.5 * hover);
    if fill > 0.0 {
        painter.rect_filled(rect, 7.0, t.surface.gamma_multiply(fill));
    }
    let size = ui.style().text_styles[&egui::TextStyle::Body].size;
    let text_color = lerp_color(t.text_dim, t.text, sel.max(hover));
    painter.text(pos2(rect.left() + 14.0, rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(size), text_color);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// A slider for sizes. The number follows the mouse, but the value is only
/// set when the mouse button is let go, so nothing re-lays out mid-drag.
fn size_slider(ui: &mut Ui, id: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, step: f32, t: &Theme) {
    let (lo, hi) = (*range.start(), *range.end());
    let (rect, response) = ui.allocate_exact_size(vec2(300.0, 28.0), Sense::click_and_drag());
    let track = Rect::from_min_max(pos2(rect.left() + 9.0, rect.center().y - 2.0), pos2(rect.left() + 231.0, rect.center().y + 2.0));
    let pending = Id::unique(("size_slider", id));
    let mut shown = ui.ctx().data(|d| d.get_temp::<f32>(pending)).unwrap_or(*value);
    let active = response.is_pointer_button_down_on() || response.dragged() || response.drag_stopped() || response.clicked();
    if active && let Some(p) = response.interact_pointer_pos() {
        let k = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0);
        shown = (((lo + k * (hi - lo)) / step).round() * step).clamp(lo, hi);
        ui.ctx().data_mut(|d| d.insert_temp(pending, shown));
    }
    if response.drag_stopped() || response.clicked() {
        *value = shown;
    }
    if !response.is_pointer_button_down_on() && !response.dragged() {
        ui.ctx().data_mut(|d| d.remove::<f32>(pending));
        if !response.drag_stopped() && !response.clicked() {
            shown = *value;
        }
    }

    let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered() || response.dragged(), 0.12);
    let painter = ui.painter();
    let k = (shown - lo) / (hi - lo);
    let x = egui::lerp(track.left()..=track.right(), k);
    painter.rect_filled(track, 2.0, t.surface);
    painter.rect_filled(Rect::from_min_max(track.min, pos2(x, track.bottom())), 2.0, t.accent);
    painter.circle_filled(pos2(x, track.center().y), 8.0 + 1.5 * hover, t.text);
    painter.circle_filled(pos2(x, track.center().y), 3.0, t.accent);
    let size = ui.style().text_styles[&egui::TextStyle::Body].size;
    let label = if step < 1.0 { format!("{shown:.1} pt") } else { format!("{shown:.0} pt") };
    painter.text(pos2(track.right() + 18.0, rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(size), t.text);
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(if response.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::PointingHand });
    }
}

/// A small preview of a theme: fake sidebar and code lines in its colors.
fn theme_card(ui: &mut Ui, candidate: &Theme, selected: bool, current: &Theme) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(150.0, 108.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.12);
    let painter = ui.painter();
    let preview = Rect::from_min_size(rect.min - vec2(0.0, 2.0 * hover), vec2(rect.width(), 78.0));

    painter.rect_filled(preview, 8.0, candidate.bg);
    let sidebar = Rect::from_min_size(preview.min, vec2(26.0, preview.height()));
    painter.rect_filled(sidebar, CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 }, candidate.panel);

    let s = &candidate.syntax;
    let lines: &[&[(Color32, f32)]] = &[
        &[(s.comment, 70.0)],
        &[(s.keyword, 16.0), (s.function, 30.0), (candidate.text, 12.0)],
        &[(s.keyword, 18.0), (candidate.text, 14.0), (s.string, 34.0)],
        &[(s.macro_, 26.0), (s.number, 12.0), (s.type_, 20.0)],
        &[(candidate.text, 10.0)],
    ];
    for (row, parts) in lines.iter().enumerate() {
        let mut x = sidebar.right() + 10.0 + if (1..4).contains(&row) { 8.0 } else { 0.0 };
        let y = preview.top() + 12.0 + row as f32 * 12.0;
        for (color, width) in parts.iter() {
            painter.rect_filled(Rect::from_min_size(pos2(x, y), vec2(*width, 5.0)), 2.5, *color);
            x += width + 5.0;
        }
    }

    let border = if selected {
        Stroke::new(2.0, current.accent)
    } else {
        Stroke::new(1.0, lerp_color(current.border, current.text_dim, hover))
    };
    painter.rect_stroke(preview, 8.0, border, egui::StrokeKind::Inside);
    let name_color = if selected { current.text } else { current.text_dim };
    painter.text(
        pos2(rect.left() + 2.0, preview.bottom() + 10.0),
        Align2::LEFT_TOP,
        &candidate.name,
        FontId::proportional(13.0),
        name_color,
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// An on/off switch with a label and a short description.
fn toggle_row(ui: &mut Ui, on: &mut bool, label: &str, description: &str, t: &Theme) {
    ui.horizontal(|ui| {
        let (rect, response) = ui.allocate_exact_size(vec2(38.0, 22.0), Sense::click());
        if response.clicked() {
            *on = !*on;
        }
        let k = ui.ctx().animate_bool_with_time(response.id, *on, 0.15);
        let painter = ui.painter();
        painter.rect_filled(rect, 11.0, lerp_color(t.surface, t.accent, k));
        let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, k);
        painter.circle_filled(pos2(x, rect.center().y), 8.0, if k > 0.5 { t.bg } else { t.text_dim });
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.label(label);
            ui.label(RichText::new(description).small().color(t.text_dim));
        });
    });
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// Opens a file or folder with its default program (Explorer, text editor, ...).
fn open_in_system(path: &Path) {
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(path).spawn();
    #[cfg(not(windows))]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}
