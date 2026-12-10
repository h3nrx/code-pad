//! Editor font choice: egui's built-in Hack, or a coding font installed on the system.

use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontId};
use std::path::PathBuf;
use std::sync::Arc;

pub const BUILT_IN: &str = "Hack";

/// Well-known coding fonts and the files they come in (first match wins).
const KNOWN_FONTS: &[(&str, &[&str])] = &[
    (
        "JetBrains Mono",
        &["JetBrainsMono-Regular.ttf", "JetBrainsMonoNerdFontMono-Regular.ttf", "JetBrainsMonoNLNerdFontMono-Regular.ttf"],
    ),
    ("Cascadia Code", &["CascadiaCode.ttf"]),
    ("Cascadia Mono", &["CascadiaMono.ttf"]),
    ("Fira Code", &["FiraCode-Regular.ttf", "FiraCodeNerdFontMono-Regular.ttf"]),
    ("Source Code Pro", &["SourceCodePro-Regular.ttf"]),
    ("Consolas", &["consola.ttf"]),
];

fn font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(windir) = std::env::var_os("WINDIR") {
        dirs.push(PathBuf::from(windir).join("Fonts"));
    }
    // Fonts installed "for this user only".
    if let Some(local) = dirs::data_local_dir() {
        dirs.push(local.join("Microsoft").join("Windows").join("Fonts"));
    }
    dirs
}

fn find_file(name: &str) -> Option<PathBuf> {
    let (_, files) = KNOWN_FONTS.iter().find(|(n, _)| *n == name)?;
    let dirs = font_dirs();
    files.iter().flat_map(|f| dirs.iter().map(move |d| d.join(f))).find(|p| p.is_file())
}

/// Fonts the user can pick from: the built-in one plus installed ones.
pub fn available() -> Vec<&'static str> {
    std::iter::once(BUILT_IN)
        .chain(KNOWN_FONTS.iter().map(|(n, _)| *n).filter(|n| find_file(n).is_some()))
        .collect()
}

/// Interface fonts: the system's Segoe UI in two weights (egui's own font as fallback).
const UI_FONTS: &[(&str, &str)] = &[("ui-regular", "segoeui.ttf"), ("ui-light", "segoeuil.ttf")];
const LIGHT: &str = "light";

/// A thin weight of the interface font (big titles).
pub fn light(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(LIGHT.into()))
}

fn add_ui_fonts(defs: &mut FontDefinitions) {
    let fallback = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut loaded = |key: &str, file: &str| -> Option<String> {
        let path = font_dirs().into_iter().map(|d| d.join(file)).find(|p| p.is_file())?;
        let bytes = std::fs::read(path).ok()?;
        defs.font_data.insert(key.to_string(), Arc::new(FontData::from_owned(bytes)));
        Some(key.to_string())
    };
    let regular = loaded(UI_FONTS[0].0, UI_FONTS[0].1);
    let light = loaded(UI_FONTS[1].0, UI_FONTS[1].1).or(regular.clone());
    let family = |first: Option<String>| first.into_iter().chain(fallback.iter().cloned()).collect::<Vec<_>>();
    defs.families.insert(FontFamily::Proportional, family(regular));
    defs.families.insert(FontFamily::Name(LIGHT.into()), family(light));
}

/// Sets up the interface fonts and makes `name` the monospace font.
/// Returns the editor font actually used (falls back to Hack).
pub fn apply(ctx: &egui::Context, name: &str) -> &'static str {
    let mut defs = FontDefinitions::default();
    add_ui_fonts(&mut defs);
    let mut used = BUILT_IN;
    if name != BUILT_IN
        && let Some((known, _)) = KNOWN_FONTS.iter().find(|(n, _)| *n == name)
        && let Some(bytes) = find_file(name).and_then(|p| std::fs::read(p).ok())
    {
        defs.font_data.insert(known.to_string(), Arc::new(FontData::from_owned(bytes)));
        if let Some(mono) = defs.families.get_mut(&FontFamily::Monospace) {
            // Keep the built-in fonts after it as fallback for missing glyphs.
            mono.insert(0, known.to_string());
        }
        used = known;
    }
    ctx.set_fonts(defs);
    used
}
