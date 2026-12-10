use crate::{
    copy::{self, CopyKind, MatchItem, PathStyle},
    i18n::{Labels, Locale},
    search::{SearchQuery, SearchResult},
};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use std::path::PathBuf;
use tui_input::{Input, backend::crossterm::to_input_request};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    FileInclude,
    ContentInclude,
    FileExclude,
    ContentExclude,
    RootDir,
    Results,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    None,
    TriggerSearch,
    OpenYazi,
    OpenEditor,
    Copy(CopyKind),
    Exit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusKind {
    Copied,
    Notice,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusMessage {
    pub kind: StatusKind,
    pub text: String,
}

pub struct App {
    pub file_include: Input,
    pub content_include: Input,
    pub file_exclude: Input,
    pub content_exclude: Input,
    pub root_dir: Input,
    pub active_root: PathBuf,
    pub root_dir_invalid: bool,
    pub focus: Focus,
    pub options_open: bool,
    pub help_open: bool,
    pub use_regex: bool,
    pub path_style: PathStyle,
    pub show_hidden: bool,
    pub include_ignored: bool,
    pub locale: Locale,
    pub results: Vec<MatchItem>,
    pub selected_idx: usize,
    pub marked: Vec<(PathBuf, Option<usize>)>,
    pub preview_scroll: isize,
    pub preview_height: usize,
    pub searching: bool,
    pub truncated: bool,
    pub search_error: Option<String>,
    pub status_message: Option<StatusMessage>,
    pub elapsed_ms: u128,
}

impl App {
    pub fn new(root: PathBuf, locale: Locale, path_style: PathStyle) -> Self {
        let root_text = root.to_string_lossy().into_owned();
        Self {
            file_include: Input::default(),
            content_include: Input::default(),
            file_exclude: Input::default(),
            content_exclude: Input::default(),
            root_dir: Input::new(root_text),
            active_root: root,
            root_dir_invalid: false,
            focus: Focus::FileInclude,
            options_open: false,
            help_open: false,
            use_regex: false,
            path_style,
            show_hidden: false,
            include_ignored: false,
            locale,
            results: Vec::new(),
            selected_idx: 0,
            marked: Vec::new(),
            preview_scroll: 0,
            preview_height: 20,
            searching: true,
            truncated: false,
            search_error: None,
            status_message: None,
            elapsed_ms: 0,
        }
    }

    pub fn labels(&self) -> &'static Labels {
        Labels::for_locale(self.locale)
    }

    pub fn search_query(&self) -> SearchQuery {
        SearchQuery {
            root: self.active_root.clone(),
            file_include: self.file_include.value().to_owned(),
            file_exclude: self.file_exclude.value().to_owned(),
            content_include: self.content_include.value().to_owned(),
            content_exclude: self.content_exclude.value().to_owned(),
            use_regex: self.use_regex,
            show_hidden: self.show_hidden,
            include_ignored: self.include_ignored,
        }
    }

    pub fn apply_search_result(&mut self, result: SearchResult) {
        let previous = self
            .results
            .get(self.selected_idx)
            .map(|item| (item.path.clone(), item.line));
        self.results = result.items;
        self.truncated = result.truncated;
        self.search_error = result.error;
        self.elapsed_ms = result.elapsed_ms;
        self.searching = false;

        if let Some((prev_path, prev_line)) = previous
            && let Some(pos) = self
                .results
                .iter()
                .position(|item| item.path == prev_path && item.line == prev_line)
        {
            self.selected_idx = pos;
        } else {
            self.selected_idx = 0;
        }
        self.preview_scroll = 0;
    }

    pub fn set_root_dir(&mut self, dir: PathBuf) {
        self.root_dir = Input::new(dir.to_string_lossy().into_owned());
        self.active_root = dir;
        self.root_dir_invalid = false;
        self.status_message = None;
    }

    pub fn set_copied_status(&mut self, summary: String) {
        self.status_message = Some(StatusMessage {
            kind: StatusKind::Copied,
            text: summary,
        });
    }

    pub fn set_notice(&mut self, text: String) {
        self.status_message = Some(StatusMessage {
            kind: StatusKind::Notice,
            text,
        });
    }

    pub fn selected_item(&self) -> Option<&MatchItem> {
        self.results.get(self.selected_idx)
    }

    pub fn is_marked(&self, item: &MatchItem) -> bool {
        self.marked
            .iter()
            .any(|(path, line)| path == &item.path && *line == item.line)
    }

    pub fn items_to_copy(&self) -> Vec<&MatchItem> {
        if !self.marked.is_empty() {
            let mut ordered = Vec::new();
            for (path, line) in &self.marked {
                if let Some(found) = self
                    .results
                    .iter()
                    .find(|item| &item.path == path && item.line == *line)
                {
                    ordered.push(found);
                }
            }
            if !ordered.is_empty() {
                return ordered;
            }
        }
        self.selected_item().into_iter().collect()
    }

    pub fn copy_payload(&self, kind: CopyKind) -> String {
        let items = self.items_to_copy();
        copy::format_payload(&items, &self.active_root, kind, self.path_style)
    }

    pub fn preview_top(&self, total_lines: usize, viewport_height: usize) -> usize {
        if total_lines == 0 || viewport_height == 0 {
            return 0;
        }
        let base = self.preview_base_top(viewport_height);
        let max_top = total_lines.saturating_sub(viewport_height) as isize;
        (base as isize + self.preview_scroll).clamp(0, max_top) as usize
    }

    fn preview_base_top(&self, viewport_height: usize) -> usize {
        self.selected_item()
            .and_then(|item| item.line)
            .map_or(0, |line| {
                line.saturating_sub(1).saturating_sub(viewport_height / 2)
            })
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Command {
        if key.modifiers.contains(KeyModifiers::ALT) {
            return Command::None;
        }
        self.status_message = None;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);

        if matches!(key.code, KeyCode::Char('c' | 'C' | 'q' | 'Q')) && ctrl {
            return Command::Exit;
        }

        if self.help_open {
            match key.code {
                KeyCode::F(1) | KeyCode::Esc | KeyCode::Enter | KeyCode::Char('?' | 'q' | 'Q') => {
                    self.help_open = false;
                }
                KeyCode::Char('l' | 'L') if ctrl => {
                    self.locale = self.locale.toggle();
                }
                _ => {}
            }
            return Command::None;
        }

        match key.code {
            KeyCode::Esc => return Command::None,
            KeyCode::F(1) => {
                self.help_open = true;
                return Command::None;
            }
            KeyCode::Enter => return Command::Copy(CopyKind::Auto),
            KeyCode::Tab => {
                self.cycle_focus(!shift);
                return Command::None;
            }
            KeyCode::BackTab => {
                self.cycle_focus(false);
                return Command::None;
            }
            KeyCode::Down => {
                self.move_selection(1);
                return Command::None;
            }
            KeyCode::Up => {
                self.move_selection(-1);
                return Command::None;
            }
            KeyCode::PageDown => {
                let step = self.preview_height.saturating_sub(2).max(1) as isize;
                self.preview_scroll = self.preview_scroll.saturating_add(step);
                return Command::None;
            }
            KeyCode::PageUp => {
                let step = self.preview_height.saturating_sub(2).max(1) as isize;
                let min_delta = -(self.preview_base_top(self.preview_height) as isize);
                self.preview_scroll = self.preview_scroll.saturating_sub(step).max(min_delta);
                return Command::None;
            }
            KeyCode::Char('n' | 'N') if ctrl => {
                self.move_selection(1);
                return Command::None;
            }
            KeyCode::Char('p' | 'P') if ctrl => {
                self.move_selection(-1);
                return Command::None;
            }
            KeyCode::Char('t' | 'T') if ctrl => {
                self.toggle_current_mark();
                return Command::None;
            }
            KeyCode::Char('f' | 'F') if ctrl => {
                return Command::Copy(CopyKind::FilePath);
            }
            KeyCode::Char('d' | 'D') if ctrl => {
                return Command::Copy(CopyKind::DirPath);
            }
            KeyCode::Char('o' | 'O') if ctrl => {
                self.options_open = !self.options_open;
                if !self.options_open
                    && matches!(
                        self.focus,
                        Focus::FileExclude | Focus::ContentExclude | Focus::RootDir
                    )
                {
                    self.focus = Focus::FileInclude;
                }
                return Command::None;
            }
            KeyCode::Char('e' | 'E') if ctrl => {
                self.use_regex = !self.use_regex;
                return Command::TriggerSearch;
            }
            KeyCode::Char('r' | 'R') if ctrl => {
                self.path_style = self.path_style.toggle();
                return Command::None;
            }
            KeyCode::Char('g' | 'G') if ctrl => {
                return Command::OpenYazi;
            }
            KeyCode::Char('j' | 'J') if ctrl => {
                return Command::OpenEditor;
            }
            KeyCode::Char('v' | 'V') if ctrl => {
                self.show_hidden = !self.show_hidden;
                return Command::TriggerSearch;
            }
            KeyCode::Char('x' | 'X') if ctrl => {
                self.include_ignored = !self.include_ignored;
                return Command::TriggerSearch;
            }
            KeyCode::Char('l' | 'L') if ctrl => {
                self.locale = self.locale.toggle();
                return Command::None;
            }
            _ => {}
        }

        if self.focus == Focus::Results {
            match (key.code, ctrl) {
                (KeyCode::Char(' '), false) => {
                    self.toggle_current_mark();
                }
                (KeyCode::Char('j'), false) => {
                    self.move_selection(1);
                }
                (KeyCode::Char('k'), false) => {
                    self.move_selection(-1);
                }
                (KeyCode::Char('/'), false) => {
                    self.focus = Focus::FileInclude;
                }
                (KeyCode::Char('?'), false) => {
                    self.help_open = true;
                }
                (KeyCode::Char('e'), false) => {
                    return Command::OpenEditor;
                }
                _ => {}
            }
            return Command::None;
        }

        if let Some(req) = to_input_request(&Event::Key(key)) {
            let changed = match self.focus {
                Focus::FileInclude => self.file_include.handle(req).is_some_and(|c| c.value),
                Focus::ContentInclude => self.content_include.handle(req).is_some_and(|c| c.value),
                Focus::FileExclude => self.file_exclude.handle(req).is_some_and(|c| c.value),
                Focus::ContentExclude => self.content_exclude.handle(req).is_some_and(|c| c.value),
                Focus::RootDir => {
                    let edited = self.root_dir.handle(req).is_some_and(|c| c.value);
                    if edited {
                        let expanded = expand_tilde(self.root_dir.value().trim());
                        if expanded.is_dir() {
                            self.active_root = expanded;
                            self.root_dir_invalid = false;
                            return Command::TriggerSearch;
                        } else {
                            self.root_dir_invalid = true;
                            return Command::None;
                        }
                    }
                    false
                }
                Focus::Results => false,
            };
            if changed {
                return Command::TriggerSearch;
            }
        }

        Command::None
    }

    fn cycle_focus(&mut self, forward: bool) {
        let order: &[Focus] = if self.options_open {
            &[
                Focus::FileInclude,
                Focus::ContentInclude,
                Focus::FileExclude,
                Focus::ContentExclude,
                Focus::RootDir,
                Focus::Results,
            ]
        } else {
            &[Focus::FileInclude, Focus::ContentInclude, Focus::Results]
        };
        let pos = order.iter().position(|f| *f == self.focus).unwrap_or(0);
        let next = if forward {
            (pos + 1) % order.len()
        } else {
            (pos + order.len() - 1) % order.len()
        };
        self.focus = order[next];
    }

    fn move_selection(&mut self, delta: isize) {
        if self.results.is_empty() {
            self.selected_idx = 0;
            return;
        }
        let max_idx = self.results.len() - 1;
        let next = (self.selected_idx as isize + delta).clamp(0, max_idx as isize) as usize;
        if next != self.selected_idx {
            self.selected_idx = next;
            self.preview_scroll = 0;
        }
    }

    fn toggle_current_mark(&mut self) {
        let Some(item) = self.results.get(self.selected_idx) else {
            return;
        };
        let key = (item.path.clone(), item.line);
        if let Some(pos) = self.marked.iter().position(|entry| entry == &key) {
            self.marked.remove(pos);
        } else {
            self.marked.push(key);
        }
    }
}

pub fn expand_tilde(raw: &str) -> PathBuf {
    if raw == "~"
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home);
    }
    if let Some(rest) = raw.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn key(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, modifiers)
    }

    fn make_item(root: &std::path::Path, rel: &str, line: Option<usize>) -> MatchItem {
        MatchItem {
            path: root.join(rel),
            rel_path: rel.to_owned(),
            line,
            line_text: line.map(|n| format!("line {n}")),
            spans: Vec::new(),
        }
    }

    #[test]
    fn shortcuts_cycle_focus_toggle_options_and_never_leak_to_inputs() {
        let dir = TempDir::new().unwrap();
        let mut app = App::new(dir.path().to_path_buf(), Locale::En, PathStyle::Relative);

        assert_eq!(app.focus, Focus::FileInclude);
        app.handle_key(key(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.focus, Focus::ContentInclude);
        app.handle_key(key(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.focus, Focus::Results);
        app.handle_key(key(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.focus, Focus::FileInclude);

        assert_eq!(
            app.handle_key(key(KeyCode::Char('e'), KeyModifiers::CONTROL)),
            Command::TriggerSearch
        );
        assert!(app.use_regex);
        assert!(app.file_include.value().is_empty());

        app.handle_key(key(KeyCode::Char('o'), KeyModifiers::CONTROL));
        assert!(app.options_open);
        app.handle_key(key(KeyCode::Tab, KeyModifiers::NONE));
        app.handle_key(key(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.focus, Focus::FileExclude);

        // Closing drawer while focused inside moves focus back to FileInclude.
        app.handle_key(key(KeyCode::Char('o'), KeyModifiers::CONTROL));
        assert!(!app.options_open);
        assert_eq!(app.focus, Focus::FileInclude);
    }

    #[test]
    fn space_types_in_input_but_marks_in_results_preserving_order() {
        let dir = TempDir::new().unwrap();
        let mut app = App::new(dir.path().to_path_buf(), Locale::En, PathStyle::Relative);
        app.apply_search_result(SearchResult {
            items: vec![
                make_item(dir.path(), "a.rs", Some(10)),
                make_item(dir.path(), "b.rs", Some(20)),
                make_item(dir.path(), "c.rs", Some(30)),
            ],
            truncated: false,
            error: None,
            elapsed_ms: 1,
        });

        // Space in FileInclude types into input.
        assert_eq!(
            app.handle_key(key(KeyCode::Char(' '), KeyModifiers::NONE)),
            Command::TriggerSearch
        );
        assert_eq!(app.file_include.value(), " ");

        // Ctrl-N moves selection from any focus, Ctrl-T marks from any focus.
        app.handle_key(key(KeyCode::Char('n'), KeyModifiers::CONTROL));
        assert_eq!(app.selected_idx, 1);
        app.handle_key(key(KeyCode::Char('t'), KeyModifiers::CONTROL));

        // Tab into Results, move up with k, mark with Space.
        app.focus = Focus::Results;
        app.handle_key(key(KeyCode::Char('k'), KeyModifiers::NONE));
        assert_eq!(app.selected_idx, 0);
        app.handle_key(key(KeyCode::Char(' '), KeyModifiers::NONE));

        // Re-query preserves mark order: b.rs:20 first, then a.rs:10.
        app.apply_search_result(SearchResult {
            items: vec![
                make_item(dir.path(), "a.rs", Some(10)),
                make_item(dir.path(), "b.rs", Some(20)),
            ],
            truncated: false,
            error: None,
            elapsed_ms: 1,
        });
        assert_eq!(app.copy_payload(CopyKind::Auto), "b.rs:20\na.rs:10");
    }

    #[test]
    fn root_dir_only_updates_active_root_for_existing_directories() {
        let dir = TempDir::new().unwrap();
        let sub = dir.path().join("sub");
        std::fs::create_dir(&sub).unwrap();

        let mut app = App::new(dir.path().to_path_buf(), Locale::En, PathStyle::Relative);
        app.options_open = true;
        app.focus = Focus::RootDir;
        app.root_dir = Input::new(sub.to_string_lossy().into_owned());

        // Type non-existent suffix 'x' -> invalid root, no search triggered.
        let cmd = app.handle_key(key(KeyCode::Char('x'), KeyModifiers::NONE));
        assert_eq!(cmd, Command::None);
        assert!(app.root_dir_invalid);
        assert_eq!(app.active_root, dir.path());

        // Backspace restores existing 'sub' -> active_root updates and search triggers.
        let cmd2 = app.handle_key(key(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(cmd2, Command::TriggerSearch);
        assert!(!app.root_dir_invalid);
        assert_eq!(app.active_root, sub);
    }

    #[test]
    fn copy_shortcuts_and_toggles_work() {
        let dir = TempDir::new().unwrap();
        let mut app = App::new(dir.path().to_path_buf(), Locale::Ko, PathStyle::Relative);

        assert_eq!(
            app.handle_key(key(KeyCode::Enter, KeyModifiers::NONE)),
            Command::Copy(CopyKind::Auto)
        );
        assert_eq!(
            app.handle_key(key(KeyCode::Char('f'), KeyModifiers::CONTROL)),
            Command::Copy(CopyKind::FilePath)
        );
        assert_eq!(
            app.handle_key(key(KeyCode::Char('d'), KeyModifiers::CONTROL)),
            Command::Copy(CopyKind::DirPath)
        );
        assert_eq!(
            app.handle_key(key(KeyCode::Char('g'), KeyModifiers::CONTROL)),
            Command::OpenYazi
        );
        assert_eq!(
            app.handle_key(key(KeyCode::Char('j'), KeyModifiers::CONTROL)),
            Command::OpenEditor
        );
        assert_eq!(
            app.handle_key(key(KeyCode::Char('l'), KeyModifiers::CONTROL)),
            Command::None
        );
        assert_eq!(app.locale, Locale::En);
        assert_eq!(
            app.handle_key(key(KeyCode::Char('v'), KeyModifiers::CONTROL)),
            Command::TriggerSearch
        );
        assert!(app.show_hidden);
        assert_eq!(
            app.handle_key(key(KeyCode::Char('x'), KeyModifiers::CONTROL)),
            Command::TriggerSearch
        );
        assert!(app.include_ignored);

        // Alt combinations are ignored so Alt remains reserved for Herdr.
        assert_eq!(
            app.handle_key(key(KeyCode::Char('h'), KeyModifiers::ALT)),
            Command::None
        );
        assert_eq!(
            app.handle_key(key(KeyCode::Char('i'), KeyModifiers::ALT)),
            Command::None
        );
        assert_eq!(
            app.handle_key(key(KeyCode::Char('l'), KeyModifiers::ALT)),
            Command::None
        );
        assert_eq!(app.locale, Locale::En);
        assert!(app.show_hidden);
        assert!(app.include_ignored);
        assert!(app.file_include.value().is_empty());

        assert_eq!(
            app.handle_key(key(KeyCode::Esc, KeyModifiers::NONE)),
            Command::None
        );
        assert_eq!(
            app.handle_key(key(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Command::Exit
        );
        assert_eq!(
            app.handle_key(key(KeyCode::Char('q'), KeyModifiers::CONTROL)),
            Command::Exit
        );
        assert_eq!(
            app.handle_key(key(KeyCode::Char('Q'), KeyModifiers::CONTROL)),
            Command::Exit
        );
    }

    #[test]
    fn preview_scroll_centers_on_match_and_resets_on_selection_change() {
        let dir = TempDir::new().unwrap();
        let mut app = App::new(dir.path().to_path_buf(), Locale::En, PathStyle::Relative);
        app.preview_height = 20;
        app.apply_search_result(SearchResult {
            items: vec![
                make_item(dir.path(), "a.rs", Some(80)),
                make_item(dir.path(), "b.rs", Some(10)),
            ],
            truncated: false,
            error: None,
            elapsed_ms: 1,
        });

        assert_eq!(app.preview_top(120, 20), 69);
        app.handle_key(key(KeyCode::PageDown, KeyModifiers::NONE));
        assert_eq!(app.preview_top(120, 20), 87);
        app.handle_key(key(KeyCode::PageUp, KeyModifiers::NONE));
        assert_eq!(app.preview_top(120, 20), 69);

        app.handle_key(key(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.selected_idx, 1);
        assert_eq!(app.preview_scroll, 0);

        app.handle_key(key(KeyCode::Char('r'), KeyModifiers::CONTROL));
        assert_eq!(app.path_style, PathStyle::Absolute);
    }

    #[test]
    fn help_overlay_opens_blocks_input_and_closes_without_exiting() {
        let dir = TempDir::new().unwrap();
        let mut app = App::new(dir.path().to_path_buf(), Locale::Ko, PathStyle::Relative);

        assert_eq!(
            app.handle_key(key(KeyCode::F(1), KeyModifiers::NONE)),
            Command::None
        );
        assert!(app.help_open);

        assert_eq!(
            app.handle_key(key(KeyCode::Char('a'), KeyModifiers::NONE)),
            Command::None
        );
        assert!(app.file_include.value().is_empty());

        assert_eq!(
            app.handle_key(key(KeyCode::Char('l'), KeyModifiers::CONTROL)),
            Command::None
        );
        assert_eq!(app.locale, Locale::En);
        assert!(app.help_open);

        assert_eq!(
            app.handle_key(key(KeyCode::Esc, KeyModifiers::NONE)),
            Command::None
        );
        assert!(!app.help_open);

        app.focus = Focus::Results;
        assert_eq!(
            app.handle_key(key(KeyCode::Char('?'), KeyModifiers::NONE)),
            Command::None
        );
        assert!(app.help_open);

        assert_eq!(
            app.handle_key(key(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Command::Exit
        );
        assert_eq!(
            app.handle_key(key(KeyCode::Char('q'), KeyModifiers::CONTROL)),
            Command::Exit
        );

        assert_eq!(
            app.handle_key(key(KeyCode::Char('q'), KeyModifiers::NONE)),
            Command::None
        );
        assert!(!app.help_open);

        app.handle_key(key(KeyCode::F(1), KeyModifiers::NONE));
        assert!(app.help_open);
        app.handle_key(key(KeyCode::F(1), KeyModifiers::NONE));
        assert!(!app.help_open);
    }

    #[test]
    fn status_message_clears_on_next_key_including_esc_without_exiting() {
        let dir = TempDir::new().unwrap();
        let mut app = App::new(dir.path().to_path_buf(), Locale::En, PathStyle::Relative);

        app.set_copied_status("justfile:2".to_owned());
        assert_eq!(
            app.status_message,
            Some(StatusMessage {
                kind: StatusKind::Copied,
                text: "justfile:2".to_owned(),
            })
        );

        // Alt keys are ignored and leave the toast visible.
        assert_eq!(
            app.handle_key(key(KeyCode::Char('h'), KeyModifiers::ALT)),
            Command::None
        );
        assert!(app.status_message.is_some());

        // Esc dismisses the status message without exiting.
        assert_eq!(
            app.handle_key(key(KeyCode::Esc, KeyModifiers::NONE)),
            Command::None
        );
        assert!(app.status_message.is_none());

        app.set_notice("Nothing to copy".to_owned());
        assert!(app.status_message.is_some());
        app.handle_key(key(KeyCode::Down, KeyModifiers::NONE));
        assert!(app.status_message.is_none());
    }

    #[test]
    fn editor_shortcut_works_globally_with_ctrl_j_and_in_results_with_e() {
        let dir = TempDir::new().unwrap();
        let mut app = App::new(dir.path().to_path_buf(), Locale::En, PathStyle::Relative);

        // In input focus, 'e' types into the input while Ctrl-J opens the editor.
        assert_eq!(
            app.handle_key(key(KeyCode::Char('e'), KeyModifiers::NONE)),
            Command::TriggerSearch
        );
        assert_eq!(app.file_include.value(), "e");
        assert_eq!(
            app.handle_key(key(KeyCode::Char('j'), KeyModifiers::CONTROL)),
            Command::OpenEditor
        );
        assert_eq!(app.file_include.value(), "e");

        // In results focus, both 'e' and Ctrl-J open the editor.
        app.focus = Focus::Results;
        assert_eq!(
            app.handle_key(key(KeyCode::Char('e'), KeyModifiers::NONE)),
            Command::OpenEditor
        );
        assert_eq!(
            app.handle_key(key(KeyCode::Char('j'), KeyModifiers::CONTROL)),
            Command::OpenEditor
        );
    }
}
