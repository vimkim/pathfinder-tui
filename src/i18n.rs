#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locale {
    Ko,
    En,
}

impl Locale {
    pub fn detect() -> Self {
        let lc_all = std::env::var("LC_ALL").ok();
        let lc_messages = std::env::var("LC_MESSAGES").ok();
        let lang = std::env::var("LANG").ok();
        Self::detect_from(lc_all.as_deref(), lc_messages.as_deref(), lang.as_deref())
    }

    pub fn detect_from(
        lc_all: Option<&str>,
        lc_messages: Option<&str>,
        lang: Option<&str>,
    ) -> Self {
        let first = [lc_all, lc_messages, lang]
            .into_iter()
            .flatten()
            .find(|value| !value.trim().is_empty());
        match first {
            Some(value) if value.trim().to_ascii_lowercase().starts_with("ko") => Self::Ko,
            _ => Self::En,
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Ko => Self::En,
            Self::En => Self::Ko,
        }
    }
}

#[derive(Debug)]
pub struct Labels {
    pub title: &'static str,
    pub file_include: &'static str,
    pub content_include: &'static str,
    pub file_exclude: &'static str,
    pub content_exclude: &'static str,
    pub root_dir: &'static str,
    pub file_include_hint: &'static str,
    pub content_include_hint: &'static str,
    pub file_exclude_hint: &'static str,
    pub content_exclude_hint: &'static str,
    pub root_dir_hint: &'static str,
    pub drawer_open: &'static str,
    pub drawer_closed: &'static str,
    pub badge_regex: &'static str,
    pub badge_literal: &'static str,
    pub badge_rel: &'static str,
    pub badge_abs: &'static str,
    pub badge_hidden_on: &'static str,
    pub badge_hidden_off: &'static str,
    pub badge_ignored_on: &'static str,
    pub badge_ignored_off: &'static str,
    pub badge_lang: &'static str,
    pub results_title: &'static str,
    pub preview_title: &'static str,
    pub will_copy: &'static str,
    pub will_copy_file: &'static str,
    pub will_copy_dir: &'static str,
    pub searching: &'static str,
    pub empty_results: &'static str,
    pub empty_type_hint: &'static str,
    pub truncated: &'static str,
    pub error_prefix: &'static str,
    pub binary_preview: &'static str,
    pub invalid_utf8_preview: &'static str,
    pub too_large_preview: &'static str,
    pub cannot_read_preview: &'static str,
    pub no_preview_selected: &'static str,
    pub yazi_missing: &'static str,
    pub yazi_failed: &'static str,
    pub nothing_to_open: &'static str,
    pub editor_missing: &'static str,
    pub editor_failed: &'static str,
    pub invalid_root: &'static str,
    pub copied_prefix: &'static str,
    pub copied_to_clipboard: &'static str,
    pub nothing_to_copy: &'static str,
    pub selected_unit: &'static str,
    pub matches_unit: &'static str,
    pub key_legend: &'static str,
    pub help_title: &'static str,
    pub help_close_hint: &'static str,
    pub help_rows: &'static [(&'static str, &'static str)],
}

const KO_LABELS: Labels = Labels {
    title: "무엇을 찾고 있나요?",
    file_include: "경로·파일 포함",
    content_include: "문서 내용 포함",
    file_exclude: "경로·파일 제외",
    content_exclude: "문서 내용 제외",
    root_dir: "검색 폴더",
    file_include_hint: "예: just, .rs, src/app",
    content_include_hint: "예: test, fn main",
    file_exclude_hint: "예: target, .lock",
    content_exclude_hint: "예: TODO, deprecated",
    root_dir_hint: "폴더 경로 또는 Ctrl-G",
    drawer_open: "고급 필터 접기",
    drawer_closed: "제외·폴더·옵션 펼치기",
    badge_regex: "REGEX",
    badge_literal: "LITERAL",
    badge_rel: "REL",
    badge_abs: "ABS",
    badge_hidden_on: "숨김:ON",
    badge_hidden_off: "숨김:OFF",
    badge_ignored_on: "무시파일:ON",
    badge_ignored_off: "무시파일:OFF",
    badge_lang: "KO",
    results_title: "검색 결과",
    preview_title: "미리보기",
    will_copy: "복사 예정",
    will_copy_file: "파일 복사",
    will_copy_dir: "폴더 복사",
    searching: "검색 중...",
    empty_results: "일치하는 결과가 없습니다",
    empty_type_hint: "경로나 내용을 입력하면 바로 찾습니다",
    truncated: "결과가 많아 상위 2000건만 표시합니다",
    error_prefix: "오류",
    binary_preview: "바이너리 파일입니다 (경로는 복사 가능)",
    invalid_utf8_preview: "UTF-8 텍스트가 아닙니다 (경로는 복사 가능)",
    too_large_preview: "2 MiB를 초과하는 파일입니다",
    cannot_read_preview: "파일을 읽을 수 없습니다",
    no_preview_selected: "선택된 항목이 없습니다",
    yazi_missing: "yazi를 찾을 수 없습니다 (PATH 확인)",
    yazi_failed: "yazi 실행 실패",
    nothing_to_open: "열 항목이 없습니다",
    editor_missing: "에디터를 찾을 수 없습니다",
    editor_failed: "에디터 실행 실패",
    invalid_root: "존재하지 않는 폴더입니다",
    copied_prefix: "복사됨",
    copied_to_clipboard: "클립보드에 복사됨",
    nothing_to_copy: "복사할 항목이 없습니다",
    selected_unit: "선택",
    matches_unit: "건",
    key_legend: "Tab 이동 | ↑↓ 선택 | Enter 복사 | Ctrl-J 편집 | Ctrl-T 다중 | Ctrl-F/D 경로 | Ctrl-O 필터 | F1 도움말 | Ctrl-C/Q 종료",
    help_title: "단축키 도움말",
    help_close_hint: "F1 또는 Esc로 닫기 · Ctrl-L로 언어 전환",
    help_rows: &[
        ("Tab / Shift-Tab", "입력칸과 검색 결과 간 포커스 이동"),
        ("↑ / ↓ / Ctrl-N / Ctrl-P", "어디서나 결과 항목 위아래 선택"),
        ("j / k / /", "결과 포커스일 때 이동 및 첫 입력칸 복귀"),
        (
            "Space / Ctrl-T",
            "다중 선택 표시 토글 (Space는 결과 포커스)",
        ),
        ("PageUp / PageDown", "미리보기 위아래 스크롤"),
        (
            "Enter",
            "내용 검색이면 파일:줄, 아니면 파일 경로를 클립보드에 복사",
        ),
        ("Ctrl-F", "파일 경로만 클립보드에 복사"),
        ("Ctrl-D", "중복 제거된 부모 폴더 경로를 클립보드에 복사"),
        (
            "Ctrl-J / e",
            "선택 항목을 $VISUAL/$EDITOR로 열기 (e는 결과 포커스)",
        ),
        ("Ctrl-O", "제외 필터 · 폴더 · 옵션 서랍 펼치기/접기"),
        ("Ctrl-E", "리터럴(AND/OR) / 정규식 검색 전환"),
        ("Ctrl-R", "상대 경로 / 절대 경로 전환"),
        ("Ctrl-V", "숨김 파일 포함 토글"),
        ("Ctrl-X", "무시(.gitignore) 파일 포함 토글"),
        ("Ctrl-G", "yazi로 검색 폴더 선택"),
        ("Ctrl-L", "한국어 / 영어 UI 전환"),
        ("F1 / ?", "도움말 열기/닫기 (?는 결과 포커스)"),
        ("Ctrl-C / Ctrl-Q", "종료"),
    ],
};

const EN_LABELS: Labels = Labels {
    title: "What are you looking for?",
    file_include: "Path includes",
    content_include: "Content includes",
    file_exclude: "Path excludes",
    content_exclude: "Content excludes",
    root_dir: "Search folder",
    file_include_hint: "e.g. just, .rs, src/app",
    content_include_hint: "e.g. test, fn main",
    file_exclude_hint: "e.g. target, .lock",
    content_exclude_hint: "e.g. TODO, deprecated",
    root_dir_hint: "Folder path or Ctrl-G",
    drawer_open: "Hide filters",
    drawer_closed: "Excludes · Folder · Options",
    badge_regex: "REGEX",
    badge_literal: "LITERAL",
    badge_rel: "REL",
    badge_abs: "ABS",
    badge_hidden_on: "Hidden:ON",
    badge_hidden_off: "Hidden:OFF",
    badge_ignored_on: "Ignored:ON",
    badge_ignored_off: "Ignored:OFF",
    badge_lang: "EN",
    results_title: "Results",
    preview_title: "Preview",
    will_copy: "Will copy",
    will_copy_file: "Copy file",
    will_copy_dir: "Copy dir",
    searching: "Searching...",
    empty_results: "No matching results",
    empty_type_hint: "Type a path or content query to search",
    truncated: "Showing top 2000 matches",
    error_prefix: "Error",
    binary_preview: "Binary file (path remains copyable)",
    invalid_utf8_preview: "Non-UTF-8 file (path remains copyable)",
    too_large_preview: "File exceeds 2 MiB preview limit",
    cannot_read_preview: "Cannot read file",
    no_preview_selected: "Select a result to preview",
    yazi_missing: "yazi not found in PATH",
    yazi_failed: "yazi failed",
    nothing_to_open: "Nothing to open",
    editor_missing: "Editor not found in PATH",
    editor_failed: "Editor failed",
    invalid_root: "Directory does not exist",
    copied_prefix: "Copied",
    copied_to_clipboard: "Copied to clipboard",
    nothing_to_copy: "Nothing to copy",
    selected_unit: "marked",
    matches_unit: "matches",
    key_legend: "Tab focus | ↑↓ move | Enter copy | Ctrl-J edit | Ctrl-T mark | Ctrl-F/D path | Ctrl-O filter | F1 help | Ctrl-C/Q quit",
    help_title: "Keyboard shortcuts",
    help_close_hint: "Press F1 or Esc to close · Ctrl-L to switch language",
    help_rows: &[
        ("Tab / Shift-Tab", "Cycle focus across inputs and results"),
        (
            "↑ / ↓ / Ctrl-N / Ctrl-P",
            "Move selected result from any focus",
        ),
        (
            "j / k / /",
            "Move selection or jump to Path includes in results",
        ),
        (
            "Space / Ctrl-T",
            "Toggle multi-select mark (Space in results)",
        ),
        ("PageUp / PageDown", "Scroll preview pane"),
        ("Enter", "Copy path:line or path to clipboard via OSC 52"),
        ("Ctrl-F", "Copy file paths only to clipboard"),
        ("Ctrl-D", "Copy deduplicated parent folders to clipboard"),
        (
            "Ctrl-J / e",
            "Open selected item in $VISUAL/$EDITOR (e in results)",
        ),
        ("Ctrl-O", "Toggle excludes, folder, and options drawer"),
        ("Ctrl-E", "Toggle literal vs regex matching"),
        ("Ctrl-R", "Toggle relative vs absolute paths"),
        ("Ctrl-V", "Toggle hidden files"),
        ("Ctrl-X", "Toggle gitignored files"),
        ("Ctrl-G", "Pick search folder with yazi"),
        ("Ctrl-L", "Toggle Korean / English UI"),
        ("F1 / ?", "Toggle this help (? in results)"),
        ("Ctrl-C / Ctrl-Q", "Quit"),
    ],
};

impl Labels {
    pub const fn for_locale(locale: Locale) -> &'static Self {
        match locale {
            Locale::Ko => &KO_LABELS,
            Locale::En => &EN_LABELS,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_detects_korean_precedence() {
        assert_eq!(
            Locale::detect_from(Some("ko_KR.UTF-8"), None, Some("en_US.UTF-8")),
            Locale::Ko
        );
        assert_eq!(
            Locale::detect_from(Some(""), Some("KO_KR"), Some("C")),
            Locale::Ko
        );
        assert_eq!(Locale::detect_from(None, None, Some("ko")), Locale::Ko);
        assert_eq!(
            Locale::detect_from(Some("C.UTF-8"), Some("ko_KR.UTF-8"), None),
            Locale::En
        );
        assert_eq!(Locale::detect_from(None, None, None), Locale::En);
    }

    #[test]
    fn locale_toggles_between_ko_and_en() {
        assert_eq!(Locale::Ko.toggle(), Locale::En);
        assert_eq!(Locale::En.toggle(), Locale::Ko);
    }

    #[test]
    fn labels_exist_for_both_locales() {
        let ko = Labels::for_locale(Locale::Ko);
        let en = Labels::for_locale(Locale::En);
        assert_eq!(ko.title, "무엇을 찾고 있나요?");
        assert_eq!(en.title, "What are you looking for?");
        assert_eq!(ko.file_include, "경로·파일 포함");
        assert_eq!(en.file_include, "Path includes");
        assert_eq!(ko.will_copy, "복사 예정");
        assert_eq!(en.will_copy, "Will copy");
    }
}
