//! Syntax highlighting with syntect, using grammars bundled by `two-face`.
//!
//! Lines are highlighted lazily (only up to what is visible) and cached, together
//! with the parser state at the start of each line. An edit only throws away the
//! cache from the edited line on, and the work is spread over frames with a time
//! budget so big files never freeze the UI.

use crate::theme::Theme;
use eframe::egui::Color32;
use ropey::Rope;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use syntect::highlighting::{
    FontStyle, HighlightState, Highlighter, RangedHighlightIterator, ScopeSelectors, StyleModifier,
    Theme as SynTheme, ThemeItem, ThemeSettings,
};
use syntect::parsing::{ParseState, ScopeStack, SyntaxReference, SyntaxSet};

/// Lines longer than this (minified files) stop highlighting for the rest of the file.
const MAX_LINE_LEN: usize = 5_000;

pub fn syntax_set() -> &'static SyntaxSet {
    static SET: OnceLock<SyntaxSet> = OnceLock::new();
    SET.get_or_init(two_face::syntax::extra_newlines)
}

/// Loads the grammars in the background so the first file opens quickly.
pub fn preload() {
    std::thread::spawn(|| {
        syntax_set();
    });
}

/// Picks the grammar from the file extension, then from the first line (e.g. `#!/bin/bash`).
pub fn syntax_for(path: Option<&Path>, first_line: &str) -> &'static SyntaxReference {
    let set = syntax_set();
    let by_name = path.and_then(|p| {
        let file_name = p.file_name()?.to_string_lossy().to_string();
        let ext = p.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
        // Some grammars match whole file names (e.g. "Makefile", "Dockerfile").
        set.find_syntax_by_extension(&file_name).or_else(|| set.find_syntax_by_extension(&ext))
    });
    by_name
        .or_else(|| set.find_syntax_by_first_line(first_line))
        .unwrap_or_else(|| set.find_syntax_plain_text())
}

/// A run of characters in one color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub len: usize,
    pub color: Color32,
    pub italic: bool,
}

pub struct LineHighlighter {
    /// Path the grammar was picked for (re-picked after "Save as").
    path: Option<PathBuf>,
    syntax: Option<&'static SyntaxReference>,
    /// Address of the `&'static Theme` the cache was built with.
    theme_key: usize,
    syn_theme: Option<Arc<SynTheme>>,
    /// Parser state at the start of line `i` (one more entry than `lines`).
    states: Vec<(ParseState, HighlightState)>,
    lines: Vec<Vec<Span>>,
    /// Hit a giant line: the rest of the file is shown without colors.
    gave_up: bool,
}

impl Default for LineHighlighter {
    fn default() -> Self {
        Self {
            path: None,
            syntax: None,
            theme_key: 0,
            syn_theme: None,
            states: Vec::new(),
            lines: Vec::new(),
            gave_up: false,
        }
    }
}

impl LineHighlighter {
    /// Forget everything from `line` on (call after an edit there).
    pub fn invalidate_from(&mut self, line: usize) {
        self.lines.truncate(line);
        self.states.truncate(line + 1);
        self.gave_up = false;
    }

    fn reset(&mut self) {
        self.lines.clear();
        self.states.clear();
        self.gave_up = false;
    }

    pub fn line(&self, index: usize) -> Option<&[Span]> {
        self.lines.get(index).map(Vec::as_slice)
    }

    /// Highlights lines until `upto` (exclusive) or until the time budget is used up.
    /// Returns true when everything requested is done.
    pub fn update(&mut self, rope: &Rope, path: Option<&Path>, theme: &'static Theme, upto: usize, budget: Duration) -> bool {
        let set = syntax_set();
        if self.syntax.is_none() || self.path.as_deref() != path {
            let first_line: String = rope.line(0).chars().take(200).collect();
            let syntax = syntax_for(path, &first_line);
            if self.syntax.map(|s| &s.name) != Some(&syntax.name) {
                self.reset();
            }
            self.syntax = Some(syntax);
            self.path = path.map(Path::to_path_buf);
        }
        let theme_key = theme as *const Theme as usize;
        if self.theme_key != theme_key || self.syn_theme.is_none() {
            self.theme_key = theme_key;
            self.syn_theme = Some(Arc::new(syntect_theme(theme)));
            self.reset();
        }
        let (Some(syntax), Some(syn_theme)) = (self.syntax, self.syn_theme.clone()) else { return true };
        let highlighter = Highlighter::new(&syn_theme);

        if self.states.is_empty() {
            self.states.push((ParseState::new(syntax), HighlightState::new(&highlighter, ScopeStack::new())));
        }

        let upto = upto.min(rope.len_lines());
        let started = Instant::now();
        let mut line_text = String::new();
        while self.lines.len() < upto && !self.gave_up {
            let index = self.lines.len();
            let line = rope.line(index);
            if line.len_chars() > MAX_LINE_LEN {
                self.gave_up = true;
                break;
            }
            line_text.clear();
            line_text.extend(line.chunks());

            let (mut parse_state, mut highlight_state) = self.states[index].clone();
            let ops = parse_state.parse_line(&line_text, set).unwrap_or_default();
            let mut spans: Vec<Span> = Vec::new();
            for (style, _text, range) in
                RangedHighlightIterator::new(&mut highlight_state, &ops, &line_text, &highlighter)
            {
                let len = line_text[range].trim_end_matches(['\n', '\r']).chars().count();
                if len == 0 {
                    continue;
                }
                let fg = style.foreground;
                let span = Span {
                    len,
                    color: Color32::from_rgb(fg.r, fg.g, fg.b),
                    italic: style.font_style.contains(FontStyle::ITALIC),
                };
                match spans.last_mut() {
                    Some(last) if last.color == span.color && last.italic == span.italic => last.len += len,
                    _ => spans.push(span),
                }
            }
            self.lines.push(spans);
            self.states.push((parse_state, highlight_state));

            if started.elapsed() > budget {
                return self.lines.len() >= upto;
            }
        }
        true
    }
}

/// Builds a syntect theme from our palette: each color covers a group of scopes.
fn syntect_theme(theme: &Theme) -> SynTheme {
    let s = &theme.syntax;
    let rules: &[(&str, Color32, bool)] = &[
        ("comment, punctuation.definition.comment", s.comment, true),
        ("variable.other, variable.parameter, meta.field, entity.name.variable", s.variable, false),
        ("keyword, storage, entity.name.tag, markup.list", s.keyword, false),
        ("keyword.control, keyword.other.use, keyword.other.import", s.control, false),
        ("keyword.operator, punctuation.accessor, punctuation.separator.namespace", s.operator, false),
        ("string, constant.character, markup.raw, markup.quote", s.string, false),
        ("constant.numeric", s.number, false),
        ("constant.language, constant.other, support.constant, variable.other.constant, constant.character.escape", s.constant, false),
        ("entity.name.function, support.function, variable.function, meta.function-call.identifier, markup.heading", s.function, false),
        ("entity.name.type, entity.name.struct, entity.name.enum, entity.name.class, entity.name.trait, entity.name.impl, entity.other.inherited-class, support.type, support.class, storage.type.numeric, storage.type.primitive", s.type_, false),
        ("support.macro, entity.name.macro, meta.macro, variable.language", s.macro_, false),
        ("meta.annotation, meta.attribute, entity.other.attribute-name, meta.decorator, punctuation.definition.annotation", s.attribute, false),
        ("markup.bold, markup.italic", s.constant, false),
        ("invalid", s.macro_, false),
    ];
    let color = |c: Color32| syntect::highlighting::Color { r: c.r(), g: c.g(), b: c.b(), a: 255 };
    let scopes = rules
        .iter()
        .filter_map(|(selector, c, italic)| {
            Some(ThemeItem {
                scope: ScopeSelectors::from_str(selector).ok()?,
                style: StyleModifier {
                    foreground: Some(color(*c)),
                    background: None,
                    font_style: italic.then_some(FontStyle::ITALIC),
                },
            })
        })
        .collect();
    SynTheme {
        name: Some(theme.name.clone()),
        author: None,
        settings: ThemeSettings { foreground: Some(color(theme.text)), ..ThemeSettings::default() },
        scopes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_gets_colored_and_edits_only_redo_the_rest() {
        let theme = crate::theme::by_name("Midnight");
        let rope = Rope::from_str("// hi\nfn main() {\n    let x = 42;\n}\n");
        let mut h = LineHighlighter::default();
        assert!(h.update(&rope, Some(Path::new("main.rs")), theme, 10, Duration::from_secs(5)));

        let comment = h.line(0).unwrap();
        assert_eq!(comment[0].color, theme.syntax.comment);
        assert!(comment[0].italic);
        let fn_line = h.line(1).unwrap();
        assert_eq!(fn_line[0].color, theme.syntax.keyword, "{fn_line:?}");
        let number = h.line(2).unwrap().iter().find(|s| s.color == theme.syntax.number);
        assert!(number.is_some(), "42 should be a number: {:?}", h.line(2));

        h.invalidate_from(2);
        assert!(h.line(1).is_some() && h.line(2).is_none());
        assert!(h.update(&rope, Some(Path::new("main.rs")), theme, 10, Duration::from_secs(5)));
        assert!(h.line(2).is_some());
    }

    #[test]
    fn picks_grammar_by_extension_and_shebang() {
        assert_eq!(syntax_for(Some(Path::new("a.py")), "").name, "Python");
        assert_eq!(syntax_for(Some(Path::new("Cargo.toml")), "").name, "TOML");
        assert_eq!(syntax_for(None, "#!/bin/bash").name, "Bourne Again Shell (bash)");
        assert_eq!(syntax_for(Some(Path::new("notes.xyz")), "hello").name, "Plain Text");
    }
}
