//! Color themes: built-in ones plus user themes from `%APPDATA%\Code Pad\themes\*.toml`.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::RwLock;

#[derive(Clone, Debug)]
pub struct Theme {
    pub name: String,
    pub dark: bool,
    /// The window background the panels float on.
    pub canvas: Color32,
    /// Editor background.
    pub bg: Color32,
    /// Sidebar and popup background.
    pub panel: Color32,
    /// Hovered / selected rows, buttons.
    pub surface: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub accent: Color32,
    pub syntax: Syntax,
}

/// Colors for code. Each maps to a group of syntax scopes (see `highlight.rs`).
#[derive(Clone, Debug)]
pub struct Syntax {
    pub comment: Color32,
    pub keyword: Color32,
    /// Control flow: if, for, return, use, ...
    pub control: Color32,
    pub string: Color32,
    pub number: Color32,
    pub function: Color32,
    pub type_: Color32,
    pub constant: Color32,
    /// Variables, parameters and fields.
    pub variable: Color32,
    pub macro_: Color32,
    pub attribute: Color32,
    pub operator: Color32,
}

fn hex(value: u32) -> Color32 {
    Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

/// The built-in themes follow well-known VS Code color themes: calm, flat and
/// easy to read.
#[rustfmt::skip]
fn builtin_themes() -> Vec<Theme> {
    vec![
        Theme {
            name: "Dark Modern".into(), dark: true,
            canvas: hex(0x181818), bg: hex(0x1f1f1f), panel: hex(0x181818), surface: hex(0x2a2d2e), border: hex(0x2b2b2b),
            text: hex(0xcccccc), text_dim: hex(0x8b8b8b), accent: hex(0x0078d4),
            syntax: Syntax {
                comment: hex(0x6a9955), keyword: hex(0x569cd6), control: hex(0xc586c0), string: hex(0xce9178),
                number: hex(0xb5cea8), function: hex(0xdcdcaa), type_: hex(0x4ec9b0), constant: hex(0x4fc1ff),
                variable: hex(0x9cdcfe), macro_: hex(0xdcdcaa), attribute: hex(0x9cdcfe), operator: hex(0xd4d4d4),
            },
        },
        Theme {
            name: "Light Modern".into(), dark: false,
            canvas: hex(0xf8f8f8), bg: hex(0xffffff), panel: hex(0xf8f8f8), surface: hex(0xe8e8e8), border: hex(0xe5e5e5),
            text: hex(0x3b3b3b), text_dim: hex(0x868686), accent: hex(0x005fb8),
            syntax: Syntax {
                comment: hex(0x008000), keyword: hex(0x0000ff), control: hex(0xaf00db), string: hex(0xa31515),
                number: hex(0x098658), function: hex(0x795e26), type_: hex(0x267f99), constant: hex(0x0070c1),
                variable: hex(0x001080), macro_: hex(0x795e26), attribute: hex(0xe50000), operator: hex(0x3b3b3b),
            },
        },
        Theme {
            name: "One Dark".into(), dark: true,
            canvas: hex(0x21252b), bg: hex(0x282c34), panel: hex(0x21252b), surface: hex(0x2c313a), border: hex(0x181a1f),
            text: hex(0xabb2bf), text_dim: hex(0x7f848e), accent: hex(0x4d78cc),
            syntax: Syntax {
                comment: hex(0x7f848e), keyword: hex(0xc678dd), control: hex(0xc678dd), string: hex(0x98c379),
                number: hex(0xd19a66), function: hex(0x61afef), type_: hex(0xe5c07b), constant: hex(0xd19a66),
                variable: hex(0xe06c75), macro_: hex(0x56b6c2), attribute: hex(0xd19a66), operator: hex(0x56b6c2),
            },
        },
        Theme {
            name: "GitHub Dark".into(), dark: true,
            canvas: hex(0x010409), bg: hex(0x0d1117), panel: hex(0x010409), surface: hex(0x161b22), border: hex(0x30363d),
            text: hex(0xe6edf3), text_dim: hex(0x7d8590), accent: hex(0x2f81f7),
            syntax: Syntax {
                comment: hex(0x8b949e), keyword: hex(0xff7b72), control: hex(0xff7b72), string: hex(0xa5d6ff),
                number: hex(0x79c0ff), function: hex(0xd2a8ff), type_: hex(0xffa657), constant: hex(0x79c0ff),
                variable: hex(0xffa657), macro_: hex(0xd2a8ff), attribute: hex(0x79c0ff), operator: hex(0xff7b72),
            },
        },
        Theme {
            name: "Dracula".into(), dark: true,
            canvas: hex(0x191a21), bg: hex(0x282a36), panel: hex(0x21222c), surface: hex(0x44475a), border: hex(0x191a21),
            text: hex(0xf8f8f2), text_dim: hex(0x6272a4), accent: hex(0xbd93f9),
            syntax: Syntax {
                comment: hex(0x6272a4), keyword: hex(0xff79c6), control: hex(0xff79c6), string: hex(0xf1fa8c),
                number: hex(0xbd93f9), function: hex(0x50fa7b), type_: hex(0x8be9fd), constant: hex(0xbd93f9),
                variable: hex(0xf8f8f2), macro_: hex(0x50fa7b), attribute: hex(0x50fa7b), operator: hex(0xff79c6),
            },
        },
        Theme {
            name: "Monokai".into(), dark: true,
            canvas: hex(0x1e1f1c), bg: hex(0x272822), panel: hex(0x1e1f1c), surface: hex(0x3e3d32), border: hex(0x1a1a17),
            text: hex(0xf8f8f2), text_dim: hex(0x90908a), accent: hex(0xa6e22e),
            syntax: Syntax {
                comment: hex(0x88846f), keyword: hex(0xf92672), control: hex(0xf92672), string: hex(0xe6db74),
                number: hex(0xae81ff), function: hex(0xa6e22e), type_: hex(0x66d9ef), constant: hex(0xae81ff),
                variable: hex(0xf8f8f2), macro_: hex(0xa6e22e), attribute: hex(0xa6e22e), operator: hex(0xf92672),
            },
        },
    ]
}

// ----------------------------------------------------------------------
// Registry
// ----------------------------------------------------------------------

/// All themes. Entries are leaked so they can be handed out as `&'static`;
/// that only happens at startup and when the user reloads their themes.
static REGISTRY: RwLock<Vec<&'static Theme>> = RwLock::new(Vec::new());

fn ensure_loaded() {
    if REGISTRY.read().map(|r| r.is_empty()).unwrap_or(true) {
        reload();
    }
}

/// (Re)loads built-in and user themes. Returns errors for user theme files that could not be read.
pub fn reload() -> Vec<String> {
    let mut themes: Vec<&'static Theme> = builtin_themes().into_iter().map(|t| &*Box::leak(Box::new(t))).collect();
    let mut errors = Vec::new();
    if let Some(dir) = themes_dir()
        && let Ok(entries) = std::fs::read_dir(dir)
    {
        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "toml"))
            .collect();
        paths.sort();
        for path in paths {
            let file_name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|text| ThemeFile::parse(&text)) {
                Ok(theme) => {
                    // A user theme with the name of a built-in one replaces it.
                    themes.retain(|t| t.name != theme.name);
                    themes.push(Box::leak(Box::new(theme)));
                }
                Err(err) => errors.push(format!("{file_name}: {err}")),
            }
        }
    }
    if let Ok(mut registry) = REGISTRY.write() {
        *registry = themes;
    }
    errors
}

pub fn all() -> Vec<&'static Theme> {
    ensure_loaded();
    REGISTRY.read().map(|r| r.clone()).unwrap_or_default()
}

pub fn by_name(name: &str) -> &'static Theme {
    let themes = all();
    themes.iter().copied().find(|t| t.name == name).unwrap_or(themes[0])
}

/// The theme that comes after `name` in the list (wraps around).
pub fn next(name: &str) -> &'static Theme {
    let themes = all();
    let index = themes.iter().position(|t| t.name == name).unwrap_or(0);
    themes[(index + 1) % themes.len()]
}

pub fn themes_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("Code Pad").join("themes"))
}

/// Writes a copy of `base` into the themes folder as a starting point. Returns its path.
pub fn create_user_theme(base: &Theme) -> Result<PathBuf, String> {
    let dir = themes_dir().ok_or("No config folder found")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut n = 1;
    let (name, path) = loop {
        let name = if n == 1 { "My Theme".to_string() } else { format!("My Theme {n}") };
        let path = dir.join(format!("{}.toml", name.to_lowercase().replace(' ', "-")));
        if !path.exists() && all().iter().all(|t| t.name != name) {
            break (name, path);
        }
        n += 1;
    };
    let mut theme = base.clone();
    theme.name = name;
    let text = format!(
        "# Code Pad theme. Edit the colors, then press \"Reload themes\" in the settings.\n\n{}",
        toml::to_string_pretty(&ThemeFile::from(&theme)).map_err(|e| e.to_string())?
    );
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
}

// ----------------------------------------------------------------------
// Theme files
// ----------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
struct ThemeFile {
    name: String,
    dark: bool,
    ui: UiColors,
    syntax: SyntaxColors,
}

#[derive(Serialize, Deserialize)]
struct UiColors {
    /// Optional: the window background behind the panels (derived from `panel` if missing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    canvas: Option<String>,
    background: String,
    panel: String,
    surface: String,
    border: String,
    text: String,
    text_dim: String,
    accent: String,
}

#[derive(Serialize, Deserialize)]
struct SyntaxColors {
    comment: String,
    keyword: String,
    /// Optional: control-flow keywords (same as `keyword` if missing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    control: Option<String>,
    string: String,
    number: String,
    function: String,
    #[serde(rename = "type")]
    type_: String,
    constant: String,
    /// Optional: variables and parameters (same as the text if missing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    variable: Option<String>,
    #[serde(rename = "macro")]
    macro_: String,
    attribute: String,
    operator: String,
}

fn darken(c: Color32, factor: f32) -> Color32 {
    let f = |v: u8| (v as f32 * factor).round() as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

fn to_hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn parse_hex(field: &str, value: &str) -> Result<Color32, String> {
    let digits = value.trim().trim_start_matches('#');
    if digits.len() != 6 {
        return Err(format!("`{field}` must look like \"#1a2b3c\", got \"{value}\""));
    }
    u32::from_str_radix(digits, 16).map(hex).map_err(|_| format!("`{field}` is not a valid color: \"{value}\""))
}

impl From<&Theme> for ThemeFile {
    fn from(t: &Theme) -> Self {
        let s = &t.syntax;
        ThemeFile {
            name: t.name.clone(),
            dark: t.dark,
            ui: UiColors {
                canvas: Some(to_hex(t.canvas)),
                background: to_hex(t.bg),
                panel: to_hex(t.panel),
                surface: to_hex(t.surface),
                border: to_hex(t.border),
                text: to_hex(t.text),
                text_dim: to_hex(t.text_dim),
                accent: to_hex(t.accent),
            },
            syntax: SyntaxColors {
                comment: to_hex(s.comment),
                keyword: to_hex(s.keyword),
                control: Some(to_hex(s.control)),
                string: to_hex(s.string),
                number: to_hex(s.number),
                function: to_hex(s.function),
                type_: to_hex(s.type_),
                constant: to_hex(s.constant),
                variable: Some(to_hex(s.variable)),
                macro_: to_hex(s.macro_),
                attribute: to_hex(s.attribute),
                operator: to_hex(s.operator),
            },
        }
    }
}

impl ThemeFile {
    fn parse(text: &str) -> Result<Theme, String> {
        let f: ThemeFile = toml::from_str(text).map_err(|e| e.message().to_string())?;
        let (u, s) = (&f.ui, &f.syntax);
        let panel = parse_hex("ui.panel", &u.panel)?;
        let canvas = match &u.canvas {
            Some(c) => parse_hex("ui.canvas", c)?,
            None => darken(panel, if f.dark { 0.6 } else { 0.92 }),
        };
        let text = parse_hex("ui.text", &u.text)?;
        let keyword = parse_hex("syntax.keyword", &s.keyword)?;
        let optional = |field: &str, value: &Option<String>, fallback: Color32| match value {
            Some(v) => parse_hex(field, v),
            None => Ok(fallback),
        };
        Ok(Theme {
            name: f.name.clone(),
            dark: f.dark,
            canvas,
            bg: parse_hex("ui.background", &u.background)?,
            panel,
            surface: parse_hex("ui.surface", &u.surface)?,
            border: parse_hex("ui.border", &u.border)?,
            text,
            text_dim: parse_hex("ui.text_dim", &u.text_dim)?,
            accent: parse_hex("ui.accent", &u.accent)?,
            syntax: Syntax {
                comment: parse_hex("syntax.comment", &s.comment)?,
                keyword,
                control: optional("syntax.control", &s.control, keyword)?,
                string: parse_hex("syntax.string", &s.string)?,
                number: parse_hex("syntax.number", &s.number)?,
                function: parse_hex("syntax.function", &s.function)?,
                type_: parse_hex("syntax.type", &s.type_)?,
                constant: parse_hex("syntax.constant", &s.constant)?,
                variable: optional("syntax.variable", &s.variable, text)?,
                macro_: parse_hex("syntax.macro", &s.macro_)?,
                attribute: parse_hex("syntax.attribute", &s.attribute)?,
                operator: parse_hex("syntax.operator", &s.operator)?,
            },
        })
    }
}

// ----------------------------------------------------------------------
// Applying a theme to egui
// ----------------------------------------------------------------------

impl Theme {
    /// Applies this theme and the font size to every egui style.
    pub fn apply(&self, ctx: &egui::Context, font_size: f32) {
        ctx.set_theme(if self.dark { egui::Theme::Dark } else { egui::Theme::Light });

        let mut visuals = if self.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        visuals.override_text_color = Some(self.text);
        visuals.panel_fill = self.panel;
        visuals.window_fill = self.panel;
        visuals.window_stroke = Stroke::new(1.0, self.border);
        visuals.extreme_bg_color = self.bg;
        visuals.faint_bg_color = self.surface;
        visuals.hyperlink_color = self.accent;
        visuals.selection.bg_fill = self.accent.gamma_multiply(0.35);
        visuals.selection.stroke = Stroke::new(1.0, self.accent);
        visuals.window_corner_radius = CornerRadius::same(12);
        visuals.menu_corner_radius = CornerRadius::same(10);
        visuals.window_shadow = egui::Shadow { offset: [0, 12], blur: 40, spread: 0, color: Color32::from_black_alpha(if self.dark { 110 } else { 40 }) };
        visuals.popup_shadow = egui::Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha(if self.dark { 90 } else { 30 }) };
        visuals.text_edit_bg_color = Some(self.canvas);

        let radius = CornerRadius::same(6);
        let widgets = &mut visuals.widgets;
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.border);
        widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.text_dim);
        widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        widgets.inactive.bg_fill = self.surface;
        widgets.inactive.bg_stroke = Stroke::NONE;
        widgets.inactive.fg_stroke = Stroke::new(1.0, self.text);
        widgets.hovered.weak_bg_fill = self.surface;
        widgets.hovered.bg_fill = self.surface;
        widgets.hovered.bg_stroke = Stroke::NONE;
        widgets.hovered.fg_stroke = Stroke::new(1.0, self.text);
        widgets.active.weak_bg_fill = self.accent.gamma_multiply(0.25);
        widgets.active.bg_fill = self.accent.gamma_multiply(0.25);
        widgets.active.bg_stroke = Stroke::NONE;
        widgets.active.fg_stroke = Stroke::new(1.0, self.text);
        widgets.open.weak_bg_fill = self.surface;
        for w in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            w.corner_radius = radius;
            w.expansion = 0.0;
        }

        ctx.all_styles_mut(|style| {
            style.visuals = visuals.clone();
            style.spacing.item_spacing = egui::vec2(6.0, 4.0);
            style.spacing.button_padding = egui::vec2(10.0, 5.0);
            style.spacing.interact_size.y = 26.0;
            style.spacing.slider_rail_height = 4.0;
            style.text_styles = [
                (TextStyle::Small, FontId::new(font_size * 0.8, FontFamily::Proportional)),
                (TextStyle::Body, FontId::new(font_size, FontFamily::Proportional)),
                (TextStyle::Button, FontId::new(font_size, FontFamily::Proportional)),
                (TextStyle::Heading, FontId::new(font_size * 2.4, FontFamily::Proportional)),
                (TextStyle::Monospace, FontId::new(font_size, FontFamily::Monospace)),
            ]
            .into();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_file_round_trip() {
        let original = &builtin_themes()[0];
        let text = toml::to_string_pretty(&ThemeFile::from(original)).unwrap();
        let parsed = ThemeFile::parse(&text).unwrap();
        assert_eq!(parsed.name, original.name);
        assert_eq!(parsed.bg, original.bg);
        assert_eq!(parsed.syntax.macro_, original.syntax.macro_);
    }

    #[test]
    fn bad_color_gives_a_readable_error() {
        let mut text = toml::to_string_pretty(&ThemeFile::from(&builtin_themes()[0])).unwrap();
        text = text.replacen("#1f1f1f", "blue", 1);
        let err = ThemeFile::parse(&text).unwrap_err();
        assert!(err.contains("ui.background"), "{err}");
    }
}
