use crate::i18n::Labels;
use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};
use std::{
    collections::{HashMap, VecDeque},
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};
use syntect::{
    easy::HighlightLines,
    highlighting::{Color as SyntectColor, StyleModifier, Theme, ThemeItem},
    parsing::SyntaxSet,
    util::LinesWithEndings,
};

const MAX_PREVIEW_BYTES: usize = 2 * 1024 * 1024;
const MAX_HIGHLIGHT_LINES: usize = 3000;
const MAX_LINE_BYTES: usize = 4096;
const CACHE_CAPACITY: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreviewStatus {
    Ready,
    Binary,
    InvalidUtf8,
    TooLarge,
    CannotRead(String),
}

impl PreviewStatus {
    pub fn message(&self, labels: &Labels) -> Option<String> {
        match self {
            Self::Ready => None,
            Self::Binary => Some(labels.binary_preview.to_owned()),
            Self::InvalidUtf8 => Some(labels.invalid_utf8_preview.to_owned()),
            Self::TooLarge => Some(labels.too_large_preview.to_owned()),
            Self::CannotRead(err) => Some(format!("{}: {err}", labels.cannot_read_preview)),
        }
    }
}

#[derive(Clone, Debug)]
pub struct PreviewDoc {
    pub lines: Vec<Line<'static>>,
    pub status: PreviewStatus,
    pub total_lines: usize,
    pub target_line: Option<usize>,
}

impl PreviewDoc {
    pub fn initial_scroll(&self, viewport_height: usize) -> usize {
        let Some(target) = self.target_line else {
            return 0;
        };
        if viewport_height == 0 {
            return 0;
        }
        let target_idx = target.saturating_sub(1);
        let centered = target_idx.saturating_sub(viewport_height / 2);
        centered.min(self.total_lines.saturating_sub(viewport_height))
    }
}

pub struct PreviewCache {
    syntaxes: SyntaxSet,
    theme: Theme,
    no_color: bool,
    entries: HashMap<(PathBuf, Option<usize>), PreviewDoc>,
    order: VecDeque<(PathBuf, Option<usize>)>,
}

impl Default for PreviewCache {
    fn default() -> Self {
        Self::new()
    }
}

impl PreviewCache {
    pub fn new() -> Self {
        let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
        Self::with_no_color(no_color)
    }

    pub fn with_no_color(no_color: bool) -> Self {
        let syntaxes = SyntaxSet::load_defaults_newlines();
        let theme = default_theme();
        Self {
            syntaxes,
            theme,
            no_color,
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }

    pub fn get_or_load(&mut self, path: &Path, target_line: Option<usize>) -> &PreviewDoc {
        let key = (path.to_path_buf(), target_line);
        if !self.entries.contains_key(&key) {
            let doc = self.load_doc(path, target_line);
            if self.entries.len() >= CACHE_CAPACITY
                && let Some(oldest) = self.order.pop_front()
            {
                self.entries.remove(&oldest);
            }
            self.order.push_back(key.clone());
            self.entries.insert(key.clone(), doc);
        }
        &self.entries[&key]
    }

    fn load_doc(&self, path: &Path, target_line: Option<usize>) -> PreviewDoc {
        let file = match File::open(path) {
            Ok(file) => file,
            Err(err) => {
                return PreviewDoc {
                    lines: Vec::new(),
                    status: PreviewStatus::CannotRead(err.to_string()),
                    total_lines: 0,
                    target_line,
                };
            }
        };

        let mut bytes = Vec::new();
        if let Err(err) = file
            .take(MAX_PREVIEW_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
        {
            return PreviewDoc {
                lines: Vec::new(),
                status: PreviewStatus::CannotRead(err.to_string()),
                total_lines: 0,
                target_line,
            };
        }

        if bytes.len() > MAX_PREVIEW_BYTES {
            return PreviewDoc {
                lines: Vec::new(),
                status: PreviewStatus::TooLarge,
                total_lines: 0,
                target_line,
            };
        }

        if bytes[..bytes.len().min(8192)].contains(&0) {
            return PreviewDoc {
                lines: Vec::new(),
                status: PreviewStatus::Binary,
                total_lines: 0,
                target_line,
            };
        }

        let Ok(text) = std::str::from_utf8(&bytes) else {
            return PreviewDoc {
                lines: Vec::new(),
                status: PreviewStatus::InvalidUtf8,
                total_lines: 0,
                target_line,
            };
        };

        let syntax = if self.no_color {
            None
        } else {
            path.file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| self.syntaxes.find_syntax_by_extension(n))
                .or_else(|| {
                    path.extension()
                        .and_then(|e| e.to_str())
                        .and_then(|e| self.syntaxes.find_syntax_by_extension(e))
                })
                .or_else(|| {
                    text.lines()
                        .next()
                        .filter(|line| line.len() <= MAX_LINE_BYTES)
                        .and_then(|line| self.syntaxes.find_syntax_by_first_line(line))
                })
        };

        let mut highlighter = syntax.map(|s| HighlightLines::new(s, &self.theme));
        let highlight_limit = target_line
            .map(|line| line.saturating_add(400))
            .unwrap_or(MAX_HIGHLIGHT_LINES)
            .max(MAX_HIGHLIGHT_LINES);

        let raw_lines: Vec<&str> = LinesWithEndings::from(text).collect();
        let total_lines = raw_lines.len();
        let num_width = total_lines.max(1).to_string().len().max(3);
        let mut lines = Vec::with_capacity(total_lines);

        for (idx, raw) in raw_lines.into_iter().enumerate() {
            let line_num = idx + 1;
            let is_target = target_line == Some(line_num);
            let stripped = raw
                .strip_suffix('\n')
                .map_or(raw, |s| s.strip_suffix('\r').unwrap_or(s));

            if idx >= highlight_limit || raw.len() > MAX_LINE_BYTES {
                highlighter = None;
            }

            let mut spans = Vec::new();
            let prefix = if is_target {
                format!(">{line_num:>num_width$} │ ")
            } else {
                format!(" {line_num:>num_width$} │ ")
            };

            let gutter_style = if self.no_color {
                if is_target {
                    Style::default().add_modifier(Modifier::BOLD | Modifier::REVERSED)
                } else {
                    Style::default().add_modifier(Modifier::DIM)
                }
            } else if is_target {
                Style::default()
                    .fg(Color::Yellow)
                    .bg(Color::Rgb(45, 50, 62))
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::DarkGray)
            };
            spans.push(Span::styled(prefix, gutter_style));

            let target_bg = if !self.no_color && is_target {
                Some(Color::Rgb(45, 50, 62))
            } else {
                None
            };

            if let Some(hl) = highlighter.as_mut()
                && let Ok(styled) = hl.highlight_line(raw, &self.syntaxes)
            {
                for (style, fragment) in styled {
                    let clean = fragment
                        .strip_suffix('\n')
                        .map_or(fragment, |s| s.strip_suffix('\r').unwrap_or(s));
                    if clean.is_empty() {
                        continue;
                    }
                    let mut rat_style = Style::default().fg(Color::Rgb(
                        style.foreground.r,
                        style.foreground.g,
                        style.foreground.b,
                    ));
                    if let Some(bg) = target_bg {
                        rat_style = rat_style.bg(bg);
                    }
                    spans.push(Span::styled(clean.to_owned(), rat_style));
                }
            } else {
                let mut plain_style = Style::default();
                if self.no_color && is_target {
                    plain_style = plain_style.add_modifier(Modifier::BOLD | Modifier::REVERSED);
                } else if let Some(bg) = target_bg {
                    plain_style = plain_style.bg(bg);
                }
                spans.push(Span::styled(stripped.to_owned(), plain_style));
            }

            lines.push(Line::from(spans));
        }

        PreviewDoc {
            lines,
            status: PreviewStatus::Ready,
            total_lines,
            target_line,
        }
    }
}

fn default_theme() -> Theme {
    fn color(rgb: [u8; 3]) -> SyntectColor {
        SyntectColor {
            r: rgb[0],
            g: rgb[1],
            b: rgb[2],
            a: 255,
        }
    }
    let mut theme = Theme::default();
    theme.settings.foreground = Some(color([205, 214, 244]));
    theme.settings.background = Some(color([30, 30, 46]));
    for (scope, rgb) in [
        ("comment", [108, 112, 134]),
        ("string", [166, 227, 161]),
        ("constant.numeric, constant.language", [250, 179, 135]),
        ("keyword, storage", [203, 166, 247]),
        ("entity.name.function, support.function", [137, 180, 250]),
        (
            "entity.name.type, entity.name.class, support.type",
            [249, 226, 175],
        ),
        ("variable.parameter", [235, 160, 172]),
        ("punctuation", [186, 194, 222]),
        ("invalid", [243, 139, 168]),
    ] {
        theme.scopes.push(ThemeItem {
            scope: scope.parse().expect("built-in syntax scope"),
            style: StyleModifier {
                foreground: Some(color(rgb)),
                ..StyleModifier::default()
            },
        });
    }
    theme
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn loads_highlighted_rust_file_and_centers_target_line() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("demo.rs");
        let content: String = (1..=120).map(|i| format!("let x_{i} = {i};\n")).collect();
        fs::write(&file, content).unwrap();

        let mut cache = PreviewCache::with_no_color(false);
        let doc = cache.get_or_load(&file, Some(80));
        assert_eq!(doc.status, PreviewStatus::Ready);
        assert_eq!(doc.total_lines, 120);
        assert_eq!(doc.initial_scroll(20), 69);
        let line80: String = doc.lines[79]
            .spans
            .iter()
            .map(|s| s.content.as_ref())
            .collect();
        assert!(line80.starts_with("> 80"));
        assert!(line80.contains("let x_80 = 80;"));
    }

    #[test]
    fn detects_binary_and_no_color_renders_plain_styles() {
        let dir = TempDir::new().unwrap();
        let bin = dir.path().join("data.bin");
        fs::write(&bin, b"abc\x00def").unwrap();
        let txt = dir.path().join("code.rs");
        fs::write(&txt, "fn main() {}\n").unwrap();

        let mut cache = PreviewCache::with_no_color(true);
        assert_eq!(cache.get_or_load(&bin, None).status, PreviewStatus::Binary);

        let doc = cache.get_or_load(&txt, Some(1));
        assert_eq!(doc.status, PreviewStatus::Ready);
        assert!(doc.lines[0].spans.iter().all(|s| s.style.fg.is_none()));
    }
}
