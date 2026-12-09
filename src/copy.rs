use base64::Engine;
use std::{
    collections::HashSet,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyKind {
    Auto,
    FilePath,
    DirPath,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathStyle {
    Relative,
    Absolute,
}

impl PathStyle {
    pub fn toggle(self) -> Self {
        match self {
            Self::Relative => Self::Absolute,
            Self::Absolute => Self::Relative,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchItem {
    pub path: PathBuf,
    pub rel_path: String,
    pub line: Option<usize>,
    pub line_text: Option<String>,
    pub spans: Vec<(usize, usize)>,
}

pub fn format_item(item: &MatchItem, root: &Path, kind: CopyKind, style: PathStyle) -> String {
    match kind {
        CopyKind::Auto => {
            let base = base_path(item, style);
            match item.line {
                Some(line) => format!("{base}:{line}"),
                None => base,
            }
        }
        CopyKind::FilePath => base_path(item, style),
        CopyKind::DirPath => format_dir(item, root, style),
    }
}

pub fn format_payload(
    items: &[&MatchItem],
    root: &Path,
    kind: CopyKind,
    style: PathStyle,
) -> String {
    if kind == CopyKind::DirPath {
        let mut seen = HashSet::new();
        let mut lines = Vec::new();
        for item in items {
            let formatted = format_item(item, root, kind, style);
            if seen.insert(formatted.clone()) {
                lines.push(formatted);
            }
        }
        lines.join("\n")
    } else {
        items
            .iter()
            .map(|item| format_item(item, root, kind, style))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub fn write_osc52(writer: &mut impl Write, payload: &str) -> io::Result<()> {
    let encoded = base64::engine::general_purpose::STANDARD.encode(payload.as_bytes());
    write!(writer, "\x1b]52;c;{encoded}\x07")?;
    writer.flush()
}

pub fn summarize_payload(payload: &str) -> String {
    let mut lines = payload.lines();
    let Some(first) = lines.next() else {
        return String::new();
    };
    let extra = lines.count();
    if extra > 0 {
        format!("{first} (+{extra})")
    } else {
        first.to_owned()
    }
}

fn base_path(item: &MatchItem, style: PathStyle) -> String {
    match style {
        PathStyle::Relative => {
            if item.rel_path.is_empty() {
                ".".to_owned()
            } else {
                item.rel_path.clone()
            }
        }
        PathStyle::Absolute => item.path.to_string_lossy().into_owned(),
    }
}

fn format_dir(item: &MatchItem, root: &Path, style: PathStyle) -> String {
    let parent = item.path.parent();
    match style {
        PathStyle::Relative => {
            if let Some(parent) = parent
                && let Ok(rel) = parent.strip_prefix(root)
            {
                let text = rel.to_string_lossy();
                return if text.is_empty() {
                    ".".to_owned()
                } else {
                    text.into_owned()
                };
            }
            let rel_parent = Path::new(&item.rel_path).parent();
            match rel_parent {
                Some(p) if !p.as_os_str().is_empty() => p.to_string_lossy().into_owned(),
                _ => ".".to_owned(),
            }
        }
        PathStyle::Absolute => match parent {
            Some(p) if !p.as_os_str().is_empty() => p.to_string_lossy().into_owned(),
            _ => root.to_string_lossy().into_owned(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_item(root: &Path, rel: &str, line: Option<usize>) -> MatchItem {
        MatchItem {
            path: root.join(rel),
            rel_path: rel.to_owned(),
            line,
            line_text: line.map(|_| "test: cargo test".to_owned()),
            spans: Vec::new(),
        }
    }

    #[test]
    fn formats_auto_file_and_dir_relative_and_absolute() {
        let root = Path::new("/repo/project");
        let root_file = sample_item(root, "justfile", Some(4));
        let nested = sample_item(root, "src/app/mod.rs", None);

        assert_eq!(
            format_item(&root_file, root, CopyKind::Auto, PathStyle::Relative),
            "justfile:4"
        );
        assert_eq!(
            format_item(&root_file, root, CopyKind::Auto, PathStyle::Absolute),
            "/repo/project/justfile:4"
        );
        assert_eq!(
            format_item(&root_file, root, CopyKind::FilePath, PathStyle::Relative),
            "justfile"
        );
        assert_eq!(
            format_item(&root_file, root, CopyKind::DirPath, PathStyle::Relative),
            "."
        );
        assert_eq!(
            format_item(&root_file, root, CopyKind::DirPath, PathStyle::Absolute),
            "/repo/project"
        );
        assert_eq!(
            format_item(&nested, root, CopyKind::Auto, PathStyle::Relative),
            "src/app/mod.rs"
        );
        assert_eq!(
            format_item(&nested, root, CopyKind::DirPath, PathStyle::Relative),
            "src/app"
        );
    }

    #[test]
    fn format_payload_dedups_dirs_in_order() {
        let root = Path::new("/repo/project");
        let a = sample_item(root, "src/a.rs", Some(1));
        let b = sample_item(root, "src/b.rs", Some(5));
        let c = sample_item(root, "tests/c.rs", Some(9));
        let d = sample_item(root, "src/a.rs", Some(12));
        let items = [&a, &b, &c, &d];

        assert_eq!(
            format_payload(&items, root, CopyKind::DirPath, PathStyle::Relative),
            "src\ntests"
        );
        assert_eq!(
            format_payload(&items, root, CopyKind::Auto, PathStyle::Relative),
            "src/a.rs:1\nsrc/b.rs:5\ntests/c.rs:9\nsrc/a.rs:12"
        );
    }

    #[test]
    fn write_osc52_encodes_utf8_and_terminates_with_bel() {
        let mut buf = Vec::new();
        write_osc52(&mut buf, "한글/경로.rs:3").unwrap();
        let expected_b64 = base64::engine::general_purpose::STANDARD.encode("한글/경로.rs:3");
        assert_eq!(buf, format!("\x1b]52;c;{expected_b64}\x07").as_bytes());
    }

    #[test]
    fn summarize_payload_handles_empty_single_and_multi_line() {
        assert_eq!(summarize_payload(""), "");
        assert_eq!(summarize_payload("justfile:2"), "justfile:2");
        assert_eq!(
            summarize_payload("src/a.rs:1\nsrc/b.rs:5\ntests/c.rs:9"),
            "src/a.rs:1 (+2)"
        );
    }
}
