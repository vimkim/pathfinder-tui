use crate::{copy::MatchItem, worker::Cancellation};
use ignore::{WalkBuilder, WalkState};
use regex::{Regex, RegexBuilder};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

pub const MAX_TOTAL_RESULTS: usize = 2000;
pub const MAX_MATCHES_PER_FILE: usize = 50;
pub const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;
const BINARY_PROBE_BYTES: usize = 8192;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchQuery {
    pub root: PathBuf,
    pub file_include: String,
    pub file_exclude: String,
    pub content_include: String,
    pub content_exclude: String,
    pub use_regex: bool,
    pub show_hidden: bool,
    pub include_ignored: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResult {
    pub items: Vec<MatchItem>,
    pub truncated: bool,
    pub error: Option<String>,
    pub elapsed_ms: u128,
}

#[derive(Clone)]
enum Matcher {
    Empty,
    All(Vec<Regex>),
    Any(Vec<Regex>),
    Single(Regex),
}

impl Matcher {
    fn compile_include(query: &str, use_regex: bool) -> Result<Self, String> {
        if query.trim().is_empty() {
            return Ok(Self::Empty);
        }
        if use_regex {
            Ok(Self::Single(compile_regex(query)?))
        } else {
            let regexes = query
                .split_whitespace()
                .map(|token| compile_regex(&regex::escape(token)))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Self::All(regexes))
        }
    }

    fn compile_exclude(query: &str, use_regex: bool) -> Result<Self, String> {
        if query.trim().is_empty() {
            return Ok(Self::Empty);
        }
        if use_regex {
            Ok(Self::Single(compile_regex(query)?))
        } else {
            let regexes = query
                .split_whitespace()
                .map(|token| compile_regex(&regex::escape(token)))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Self::Any(regexes))
        }
    }

    fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }

    fn matches_include(&self, text: &str) -> bool {
        match self {
            Self::Empty => true,
            Self::All(list) => list.iter().all(|re| re.is_match(text)),
            Self::Any(list) => list.iter().any(|re| re.is_match(text)),
            Self::Single(re) => re.is_match(text),
        }
    }

    fn matches_exclude(&self, text: &str) -> bool {
        match self {
            Self::Empty => false,
            Self::All(list) => list.iter().all(|re| re.is_match(text)),
            Self::Any(list) => list.iter().any(|re| re.is_match(text)),
            Self::Single(re) => re.is_match(text),
        }
    }

    fn collect_spans(&self, text: &str) -> Vec<(usize, usize)> {
        let mut spans = Vec::new();
        match self {
            Self::Empty => return spans,
            Self::All(list) | Self::Any(list) => {
                for re in list {
                    for mat in re.find_iter(text) {
                        if mat.start() < mat.end() {
                            spans.push((mat.start(), mat.end()));
                        }
                    }
                }
            }
            Self::Single(re) => {
                for mat in re.find_iter(text) {
                    if mat.start() < mat.end() {
                        spans.push((mat.start(), mat.end()));
                    }
                }
            }
        }
        merge_spans(spans)
    }
}

fn compile_regex(pattern: &str) -> Result<Regex, String> {
    RegexBuilder::new(pattern)
        .case_insensitive(!pattern.chars().any(char::is_uppercase))
        .build()
        .map_err(|err| {
            err.to_string()
                .lines()
                .last()
                .unwrap_or("Invalid regex")
                .to_owned()
        })
}

fn merge_spans(mut spans: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    if spans.len() <= 1 {
        return spans;
    }
    spans.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(spans.len());
    for (start, end) in spans {
        if let Some(last) = merged.last_mut()
            && start <= last.1
        {
            last.1 = last.1.max(end);
            continue;
        }
        merged.push((start, end));
    }
    merged
}

struct CompiledMatchers {
    file_include: Matcher,
    file_exclude: Matcher,
    content_include: Matcher,
    content_exclude: Matcher,
}

impl CompiledMatchers {
    fn from_query(query: &SearchQuery) -> Result<Self, String> {
        Ok(Self {
            file_include: Matcher::compile_include(&query.file_include, query.use_regex)?,
            file_exclude: Matcher::compile_exclude(&query.file_exclude, query.use_regex)?,
            content_include: Matcher::compile_include(&query.content_include, query.use_regex)?,
            content_exclude: Matcher::compile_exclude(&query.content_exclude, query.use_regex)?,
        })
    }
}

struct Collector {
    items: Vec<MatchItem>,
    truncated: bool,
}

impl Collector {
    fn push_batch(&mut self, mut batch: Vec<MatchItem>) -> bool {
        if batch.is_empty() {
            return false;
        }
        let remaining = MAX_TOTAL_RESULTS.saturating_sub(self.items.len());
        if remaining == 0 {
            self.truncated = true;
            return true;
        }
        if batch.len() > remaining {
            batch.truncate(remaining);
            self.items.extend(batch);
            self.truncated = true;
            return true;
        }
        self.items.extend(batch);
        false
    }
}

pub fn run_search(query: &SearchQuery, cancel: &Cancellation) -> SearchResult {
    let start = Instant::now();
    if !query.root.is_dir() {
        return SearchResult {
            items: Vec::new(),
            truncated: false,
            error: Some(format!("Not a directory: {}", query.root.display())),
            elapsed_ms: start.elapsed().as_millis(),
        };
    }

    let matchers = match CompiledMatchers::from_query(query) {
        Ok(m) => Arc::new(m),
        Err(error) => {
            return SearchResult {
                items: Vec::new(),
                truncated: false,
                error: Some(error),
                elapsed_ms: start.elapsed().as_millis(),
            };
        }
    };

    let collector = Arc::new(Mutex::new(Collector {
        items: Vec::new(),
        truncated: false,
    }));
    let stopped = Arc::new(AtomicBool::new(false));
    let root = Arc::new(query.root.clone());

    let mut builder = WalkBuilder::new(&query.root);
    builder
        .follow_links(true)
        .standard_filters(!query.include_ignored)
        .require_git(false)
        .hidden(!query.show_hidden)
        .filter_entry(|entry| entry.depth() == 0 || entry.file_name() != ".git");

    builder.build_parallel().run(|| {
        let matchers = Arc::clone(&matchers);
        let collector = Arc::clone(&collector);
        let stopped = Arc::clone(&stopped);
        let root = Arc::clone(&root);
        let cancel = cancel.clone();

        Box::new(move |entry| {
            if cancel.cancelled() || stopped.load(Ordering::Acquire) {
                return WalkState::Quit;
            }
            let Ok(entry) = entry else {
                return WalkState::Continue;
            };
            if !entry.file_type().is_some_and(|ft| ft.is_file()) {
                return WalkState::Continue;
            }

            let abs_path = entry.into_path();
            let rel_path = relative_string(&abs_path, &root);

            if !matchers.file_include.matches_include(&rel_path)
                || matchers.file_exclude.matches_exclude(&rel_path)
            {
                return WalkState::Continue;
            }

            let batch =
                if matchers.content_include.is_empty() && matchers.content_exclude.is_empty() {
                    vec![MatchItem {
                        path: abs_path,
                        spans: matchers.file_include.collect_spans(&rel_path),
                        rel_path,
                        line: None,
                        line_text: None,
                    }]
                } else {
                    match search_file_content(
                        &abs_path,
                        &rel_path,
                        &matchers.file_include,
                        &matchers.content_include,
                        &matchers.content_exclude,
                        &cancel,
                    ) {
                        Some(items) => items,
                        None => return WalkState::Continue,
                    }
                };

            if batch.is_empty() {
                return WalkState::Continue;
            }
            if cancel.cancelled() || stopped.load(Ordering::Acquire) {
                return WalkState::Quit;
            }

            let mut guard = collector.lock().unwrap();
            if guard.push_batch(batch) {
                stopped.store(true, Ordering::Release);
                return WalkState::Quit;
            }
            WalkState::Continue
        })
    });

    if cancel.cancelled() {
        return SearchResult {
            items: Vec::new(),
            truncated: false,
            error: None,
            elapsed_ms: start.elapsed().as_millis(),
        };
    }

    let mut guard = collector.lock().unwrap();
    let mut items = std::mem::take(&mut guard.items);
    let truncated = guard.truncated;
    drop(guard);

    if matchers.content_include.is_empty() {
        let has_file_include = !matchers.file_include.is_empty();
        items.sort_by(|a, b| {
            let a_base = has_file_include && basename_matches(&matchers.file_include, &a.rel_path);
            let b_base = has_file_include && basename_matches(&matchers.file_include, &b.rel_path);
            b_base
                .cmp(&a_base)
                .then_with(|| a.rel_path.len().cmp(&b.rel_path.len()))
                .then_with(|| a.rel_path.cmp(&b.rel_path))
        });
    } else {
        items.sort_by(|a, b| {
            a.rel_path
                .cmp(&b.rel_path)
                .then_with(|| a.line.cmp(&b.line))
        });
    }

    SearchResult {
        items,
        truncated,
        error: None,
        elapsed_ms: start.elapsed().as_millis(),
    }
}

fn basename_matches(matcher: &Matcher, rel_path: &str) -> bool {
    Path::new(rel_path)
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| matcher.matches_include(name))
}

fn relative_string(abs_path: &Path, root: &Path) -> String {
    match abs_path.strip_prefix(root) {
        Ok(rel) => rel.to_string_lossy().into_owned(),
        Err(_) => abs_path.to_string_lossy().into_owned(),
    }
}

fn search_file_content(
    abs_path: &Path,
    rel_path: &str,
    file_include: &Matcher,
    content_include: &Matcher,
    content_exclude: &Matcher,
    cancel: &Cancellation,
) -> Option<Vec<MatchItem>> {
    let file = File::open(abs_path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES as u64 {
        return None;
    }

    let mut bytes = Vec::with_capacity(meta.len().min(MAX_FILE_BYTES as u64) as usize);
    file.take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > MAX_FILE_BYTES {
        return None;
    }

    let probe_len = bytes.len().min(BINARY_PROBE_BYTES);
    if bytes[..probe_len].contains(&0) {
        return None;
    }

    let text = std::str::from_utf8(&bytes).ok()?;

    if content_include.is_empty() {
        for line in text.lines() {
            if cancel.cancelled() {
                return None;
            }
            if content_exclude.matches_exclude(line) {
                return None;
            }
        }
        return Some(vec![MatchItem {
            path: abs_path.to_path_buf(),
            rel_path: rel_path.to_owned(),
            line: None,
            line_text: None,
            spans: file_include.collect_spans(rel_path),
        }]);
    }

    let mut matches = Vec::new();
    let has_exclude = !content_exclude.is_empty();

    for (idx, raw_line) in text.lines().enumerate() {
        if cancel.cancelled() {
            return None;
        }
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if has_exclude && content_exclude.matches_exclude(line) {
            return None;
        }
        if matches.len() < MAX_MATCHES_PER_FILE && content_include.matches_include(line) {
            let spans = content_include.collect_spans(line);
            matches.push(MatchItem {
                path: abs_path.to_path_buf(),
                rel_path: rel_path.to_owned(),
                line: Some(idx + 1),
                line_text: Some(line.to_owned()),
                spans,
            });
            if !has_exclude && matches.len() >= MAX_MATCHES_PER_FILE {
                break;
            }
        }
    }

    Some(matches)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn base_query(root: &Path) -> SearchQuery {
        SearchQuery {
            root: root.to_path_buf(),
            file_include: String::new(),
            file_exclude: String::new(),
            content_include: String::new(),
            content_exclude: String::new(),
            use_regex: false,
            show_hidden: false,
            include_ignored: false,
        }
    }

    fn write_fixture(dir: &Path, rel: &str, bytes: &[u8]) {
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn finds_just_path_and_test_content_like_motivating_example() {
        let dir = TempDir::new().unwrap();
        write_fixture(dir.path(), "justfile", b"default:\n\tcargo test\n");
        write_fixture(dir.path(), "scripts/just_helper.sh", b"echo test\n");
        write_fixture(dir.path(), "src/main.rs", b"fn test() {}\n");

        let mut q = base_query(dir.path());
        q.file_include = "just".into();
        q.content_include = "test".into();

        let res = run_search(&q, &Cancellation::never());
        assert!(res.error.is_none());
        assert_eq!(res.items.len(), 2);
        assert_eq!(res.items[0].rel_path, "justfile");
        assert_eq!(res.items[0].line, Some(2));
        assert_eq!(res.items[0].line_text.as_deref(), Some("\tcargo test"));
        assert_eq!(res.items[1].rel_path, "scripts/just_helper.sh");
        assert_eq!(res.items[1].line, Some(1));
    }

    #[test]
    fn literal_include_and_exclude_rules() {
        let dir = TempDir::new().unwrap();
        write_fixture(dir.path(), "src/app_test.rs", b"alpha beta\n");
        write_fixture(dir.path(), "src/app_prod.rs", b"alpha gamma\n");
        write_fixture(dir.path(), "target/app_test.rs", b"alpha beta\n");

        let mut q = base_query(dir.path());
        q.file_include = "src app".into();
        q.file_exclude = "prod target".into();
        let res = run_search(&q, &Cancellation::never());
        assert_eq!(res.items.len(), 1);
        assert_eq!(res.items[0].rel_path, "src/app_test.rs");
    }

    #[test]
    fn content_exclude_rejects_whole_file_with_or_without_content_include() {
        let dir = TempDir::new().unwrap();
        write_fixture(dir.path(), "keep.rs", b"fn run() {}\nfn check() {}\n");
        write_fixture(
            dir.path(),
            "drop.rs",
            b"fn run() {}\n// TODO remove\nfn check() {}\n",
        );

        let mut q1 = base_query(dir.path());
        q1.content_include = "fn".into();
        q1.content_exclude = "TODO".into();
        let res1 = run_search(&q1, &Cancellation::never());
        assert_eq!(res1.items.len(), 2);
        assert!(res1.items.iter().all(|item| item.rel_path == "keep.rs"));

        let mut q2 = base_query(dir.path());
        q2.content_exclude = "TODO".into();
        let res2 = run_search(&q2, &Cancellation::never());
        assert_eq!(res2.items.len(), 1);
        assert_eq!(res2.items[0].rel_path, "keep.rs");
        assert_eq!(res2.items[0].line, None);
    }

    #[test]
    fn smart_case_works_in_literal_and_regex_modes() {
        let dir = TempDir::new().unwrap();
        write_fixture(dir.path(), "a.txt", b"hello\nHello\n");

        let mut lower = base_query(dir.path());
        lower.content_include = "hello".into();
        let res_lower = run_search(&lower, &Cancellation::never());
        assert_eq!(res_lower.items.len(), 2);

        let mut upper = base_query(dir.path());
        upper.content_include = "Hello".into();
        let res_upper = run_search(&upper, &Cancellation::never());
        assert_eq!(res_upper.items.len(), 1);
        assert_eq!(res_upper.items[0].line, Some(2));
    }

    #[test]
    fn regex_mode_and_invalid_regex_error() {
        let dir = TempDir::new().unwrap();
        write_fixture(dir.path(), "a.rs", b"fn alpha_1() {}\nfn beta() {}\n");

        let mut valid = base_query(dir.path());
        valid.use_regex = true;
        valid.content_include = r"alpha_\d+".into();
        let res = run_search(&valid, &Cancellation::never());
        assert!(res.error.is_none());
        assert_eq!(res.items.len(), 1);
        assert_eq!(res.items[0].line, Some(1));

        let mut invalid = base_query(dir.path());
        invalid.use_regex = true;
        invalid.content_include = "[unclosed".into();
        let err_res = run_search(&invalid, &Cancellation::never());
        assert!(err_res.error.is_some());
        assert!(err_res.items.is_empty());
    }

    #[test]
    fn handles_korean_filenames_and_utf8_spans_safely() {
        let dir = TempDir::new().unwrap();
        write_fixture(
            dir.path(),
            "문서/한글_테스트.md",
            "첫 줄\n검색 대상 키워드입니다\n".as_bytes(),
        );

        let mut q = base_query(dir.path());
        q.file_include = "한글".into();
        q.content_include = "키워드".into();
        let res = run_search(&q, &Cancellation::never());
        assert_eq!(res.items.len(), 1);
        let item = &res.items[0];
        assert_eq!(item.rel_path, "문서/한글_테스트.md");
        assert_eq!(item.line, Some(2));
        let line_text = item.line_text.as_deref().unwrap();
        assert_eq!(item.spans.len(), 1);
        let (s, e) = item.spans[0];
        assert_eq!(&line_text[s..e], "키워드");

        // Also ensure case-folding UTF-8 characters produce valid UTF-8 byte spans.
        write_fixture(dir.path(), "utf8.txt", "İhello\n".as_bytes());
        let mut q2 = base_query(dir.path());
        q2.content_include = "hello".into();
        let res2 = run_search(&q2, &Cancellation::never());
        assert_eq!(res2.items.len(), 1);
        let line2 = res2.items[0].line_text.as_deref().unwrap();
        let (s2, e2) = res2.items[0].spans[0];
        assert_eq!(&line2[s2..e2], "hello");
    }

    #[test]
    fn skips_binary_files_on_content_search_and_keeps_on_path_search() {
        let dir = TempDir::new().unwrap();
        write_fixture(dir.path(), "bin.dat", b"test\x00binary");
        write_fixture(dir.path(), "txt.md", b"test plain");

        let mut content_q = base_query(dir.path());
        content_q.content_include = "test".into();
        let res = run_search(&content_q, &Cancellation::never());
        assert_eq!(res.items.len(), 1);
        assert_eq!(res.items[0].rel_path, "txt.md");

        let path_q = base_query(dir.path());
        let path_res = run_search(&path_q, &Cancellation::never());
        assert_eq!(path_res.items.len(), 2);
    }

    #[test]
    fn path_sort_prioritizes_basename_then_length_then_lexicographical() {
        let dir = TempDir::new().unwrap();
        write_fixture(dir.path(), "z_dir/just/a.txt", b"");
        write_fixture(dir.path(), "a_dir/justfile", b"");
        write_fixture(dir.path(), "justfile", b"");

        let mut q = base_query(dir.path());
        q.file_include = "just".into();
        let res = run_search(&q, &Cancellation::never());
        let rels: Vec<_> = res.items.iter().map(|i| i.rel_path.as_str()).collect();
        assert_eq!(rels, vec!["justfile", "a_dir/justfile", "z_dir/just/a.txt"]);
    }

    #[test]
    fn cancelled_search_returns_empty_without_items() {
        let dir = TempDir::new().unwrap();
        write_fixture(dir.path(), "a.txt", b"hello");

        let cancel = Cancellation::from_fn(|| true);
        let res = run_search(&base_query(dir.path()), &cancel);
        assert!(res.items.is_empty());
        assert!(res.error.is_none());
    }

    #[test]
    fn hidden_and_ignored_toggles_control_visibility() {
        let dir = TempDir::new().unwrap();
        write_fixture(dir.path(), ".gitignore", b"ignored.txt\n");
        write_fixture(dir.path(), ".hidden.txt", b"hidden");
        write_fixture(dir.path(), "ignored.txt", b"ignored");
        write_fixture(dir.path(), "visible.txt", b"visible");

        let default_res = run_search(&base_query(dir.path()), &Cancellation::never());
        let rels: Vec<_> = default_res
            .items
            .iter()
            .map(|i| i.rel_path.as_str())
            .collect();
        assert_eq!(rels, vec!["visible.txt"]);

        let mut hidden_q = base_query(dir.path());
        hidden_q.show_hidden = true;
        let hidden_res = run_search(&hidden_q, &Cancellation::never());
        let hidden_rels: Vec<_> = hidden_res
            .items
            .iter()
            .map(|i| i.rel_path.as_str())
            .collect();
        assert_eq!(
            hidden_rels,
            vec![".gitignore", ".hidden.txt", "visible.txt"]
        );

        let mut ignored_q = base_query(dir.path());
        ignored_q.include_ignored = true;
        let ignored_res = run_search(&ignored_q, &Cancellation::never());
        let ignored_rels: Vec<_> = ignored_res
            .items
            .iter()
            .map(|i| i.rel_path.as_str())
            .collect();
        assert_eq!(ignored_rels, vec!["ignored.txt", "visible.txt"]);
    }

    #[cfg(unix)]
    #[test]
    fn follows_symlinked_files_and_skips_dangling_symlinks() {
        let dir = TempDir::new().unwrap();
        let target_dir = TempDir::new().unwrap();
        let real_just = target_dir.path().join("justfile");
        fs::write(&real_just, "test:\n\tctest --output-on-failure\n").unwrap();

        std::os::unix::fs::symlink(&real_just, dir.path().join("justfile")).unwrap();
        std::os::unix::fs::symlink(
            target_dir.path().join("missing"),
            dir.path().join("broken_just"),
        )
        .unwrap();

        let mut q = base_query(dir.path());
        q.file_include = "just".into();
        q.content_include = "ctest".into();

        let res = run_search(&q, &Cancellation::never());
        assert!(res.error.is_none());
        assert_eq!(res.items.len(), 1);
        assert_eq!(res.items[0].rel_path, "justfile");
        assert_eq!(res.items[0].line, Some(2));
    }
}
