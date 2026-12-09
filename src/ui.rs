use crate::{
    app::{App, Focus, StatusKind},
    copy::{self, CopyKind, MatchItem, PathStyle},
    preview::PreviewCache,
};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Position, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph},
};
use tui_input::Input;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub fn render(frame: &mut Frame, app: &mut App, preview_cache: &mut PreviewCache) {
    let area = frame.area();
    let input_height = if app.options_open { 7 } else { 4 };

    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(input_height),
            Constraint::Min(4),
            Constraint::Length(2),
        ])
        .split(area);

    render_header(frame, outer[0], app);
    let cursor = render_inputs(frame, outer[1], app);

    let body_panes = if area.width >= 90 {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(46), Constraint::Percentage(54)])
            .split(outer[2])
    } else {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
            .split(outer[2])
    };

    render_results(frame, body_panes[0], app);
    render_preview(frame, body_panes[1], app, preview_cache);
    render_footer(frame, outer[3], app);

    if app.help_open {
        render_help_overlay(frame, area, app);
    } else if let Some(pos) = cursor {
        frame.set_cursor_position(pos);
    }
}

fn render_header(frame: &mut Frame, area: Rect, app: &App) {
    let labels = app.labels();
    let count_text = if app.searching {
        labels.searching.to_owned()
    } else if app.truncated {
        format!("{}+ {}", app.results.len(), labels.matches_unit)
    } else {
        format!("{} {}", app.results.len(), labels.matches_unit)
    };

    let mut spans = vec![
        Span::styled(
            format!(" {} ", labels.title),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" {} ", app.active_root.display()),
            Style::default().fg(Color::DarkGray),
        ),
        badge(
            if app.use_regex {
                labels.badge_regex
            } else {
                labels.badge_literal
            },
            app.use_regex,
        ),
        Span::raw(" "),
        badge(
            match app.path_style {
                PathStyle::Relative => labels.badge_rel,
                PathStyle::Absolute => labels.badge_abs,
            },
            app.path_style == PathStyle::Absolute,
        ),
        Span::raw(" "),
        badge(labels.badge_lang, false),
        Span::raw(" "),
        Span::styled(count_text, Style::default().fg(Color::Gray)),
    ];

    if !app.marked.is_empty() {
        spans.push(Span::styled(
            format!(" · {} {}", app.marked.len(), labels.selected_unit),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ));
    }

    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn badge(text: &str, active: bool) -> Span<'static> {
    let style = if active {
        Style::default()
            .fg(Color::Black)
            .bg(Color::Cyan)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::Gray).bg(Color::Rgb(40, 44, 52))
    };
    Span::styled(format!(" {text} "), style)
}

fn render_inputs(frame: &mut Frame, area: Rect, app: &App) -> Option<Position> {
    let labels = app.labels();
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::DarkGray));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height == 0 || inner.width == 0 {
        return None;
    }

    let mut cursor_pos = None;
    let mut row = 0u16;

    let toggle_label = if app.options_open {
        format!(" [Ctrl-O: {}]", labels.drawer_open)
    } else {
        format!(" [Ctrl-O: {}]", labels.drawer_closed)
    };
    let toggle_w = toggle_label.width() as u16;

    if row < inner.height {
        let r = Rect::new(inner.x, inner.y + row, inner.width, 1);
        cursor_pos = cursor_pos.or(render_input_row(
            frame,
            r,
            labels.file_include,
            &app.file_include,
            labels.file_include_hint,
            app.focus == Focus::FileInclude,
            false,
        ));
        row += 1;
    }

    if row < inner.height {
        let input_w = inner.width.saturating_sub(toggle_w + 1);
        let r = Rect::new(inner.x, inner.y + row, input_w, 1);
        cursor_pos = cursor_pos.or(render_input_row(
            frame,
            r,
            labels.content_include,
            &app.content_include,
            labels.content_include_hint,
            app.focus == Focus::ContentInclude,
            false,
        ));
        if inner.width > toggle_w {
            let t_rect = Rect::new(
                inner.x + inner.width - toggle_w,
                inner.y + row,
                toggle_w,
                1,
            );
            frame.render_widget(
                Paragraph::new(Span::styled(
                    toggle_label,
                    Style::default().fg(Color::DarkGray),
                )),
                t_rect,
            );
        }
        row += 1;
    }

    if app.options_open {
        if row < inner.height {
            let r = Rect::new(inner.x, inner.y + row, inner.width, 1);
            cursor_pos = cursor_pos.or(render_input_row(
                frame,
                r,
                labels.file_exclude,
                &app.file_exclude,
                labels.file_exclude_hint,
                app.focus == Focus::FileExclude,
                false,
            ));
            row += 1;
        }
        if row < inner.height {
            let r = Rect::new(inner.x, inner.y + row, inner.width, 1);
            cursor_pos = cursor_pos.or(render_input_row(
                frame,
                r,
                labels.content_exclude,
                &app.content_exclude,
                labels.content_exclude_hint,
                app.focus == Focus::ContentExclude,
                false,
            ));
            row += 1;
        }
        if row < inner.height {
            let options_str = format!(
                " [Ctrl-E:{}] [Ctrl-R:{}] [Ctrl-V:{}] [Ctrl-X:{}] [Ctrl-G:yazi]",
                if app.use_regex {
                    labels.badge_regex
                } else {
                    labels.badge_literal
                },
                match app.path_style {
                    PathStyle::Relative => labels.badge_rel,
                    PathStyle::Absolute => labels.badge_abs,
                },
                if app.show_hidden {
                    labels.badge_hidden_on
                } else {
                    labels.badge_hidden_off
                },
                if app.include_ignored {
                    labels.badge_ignored_on
                } else {
                    labels.badge_ignored_off
                }
            );
            let opt_w = (options_str.width() as u16).min(inner.width / 2);
            let dir_w = inner.width.saturating_sub(opt_w + 1);
            let r = Rect::new(inner.x, inner.y + row, dir_w, 1);
            cursor_pos = cursor_pos.or(render_input_row(
                frame,
                r,
                labels.root_dir,
                &app.root_dir,
                labels.root_dir_hint,
                app.focus == Focus::RootDir,
                app.root_dir_invalid,
            ));
            if opt_w > 0 {
                let opt_rect = Rect::new(inner.x + inner.width - opt_w, inner.y + row, opt_w, 1);
                frame.render_widget(
                    Paragraph::new(Span::styled(
                        options_str,
                        Style::default().fg(Color::DarkGray),
                    )),
                    opt_rect,
                );
            }
        }
    }

    cursor_pos
}

fn render_input_row(
    frame: &mut Frame,
    area: Rect,
    label: &str,
    input: &Input,
    hint: &str,
    focused: bool,
    invalid: bool,
) -> Option<Position> {
    if area.width == 0 || area.height == 0 {
        return None;
    }

    let prefix = if focused { "▶ " } else { "  " };
    let label_text = format!("{prefix}{label}: ");
    let label_width = label_text.width() as u16;
    let value_width = area.width.saturating_sub(label_width);

    let label_style = if invalid {
        Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)
    } else if focused {
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::Gray)
    };

    let (visible_text, cursor_x) = if input.value().is_empty() {
        (String::new(), area.x + label_width)
    } else {
        let (slice, col) = slice_visible_input(input, value_width as usize);
        (slice, area.x + label_width + col as u16)
    };

    let line = if visible_text.is_empty() {
        Line::from(vec![
            Span::styled(label_text, label_style),
            Span::styled(hint, Style::default().fg(Color::DarkGray)),
        ])
    } else {
        let text_style = if invalid {
            Style::default().fg(Color::Red)
        } else {
            Style::default().fg(Color::White)
        };
        Line::from(vec![
            Span::styled(label_text, label_style),
            Span::styled(visible_text, text_style),
        ])
    };

    frame.render_widget(Paragraph::new(line), area);

    if focused && value_width > 0 {
        Some(Position::new(
            cursor_x.min(area.x + area.width.saturating_sub(1)),
            area.y,
        ))
    } else {
        None
    }
}

pub fn cursor_prefix_width(input: &Input) -> usize {
    let value = input.value();
    let byte_idx = value
        .char_indices()
        .nth(input.cursor())
        .map_or(value.len(), |(idx, _)| idx);
    value[..byte_idx].width()
}

fn slice_visible_input(input: &Input, max_cols: usize) -> (String, usize) {
    if max_cols == 0 {
        return (String::new(), 0);
    }
    let prefix_w = cursor_prefix_width(input);
    let scroll_target = prefix_w.saturating_sub(max_cols.saturating_sub(1));

    let mut skipped = 0usize;
    let mut used = 0usize;
    let mut visible = String::new();

    for ch in input.value().chars() {
        let w = ch.width().unwrap_or(0);
        if skipped < scroll_target {
            skipped += w;
            continue;
        }
        if used + w > max_cols {
            break;
        }
        used += w;
        visible.push(ch);
    }

    let cursor_col = prefix_w.saturating_sub(skipped);
    (visible, cursor_col)
}

fn render_results(frame: &mut Frame, area: Rect, app: &App) {
    let labels = app.labels();
    let focused = app.focus == Focus::Results;
    let border_style = if focused {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(border_style)
        .title(format!(" {} ", labels.results_title));
    let inner = block.inner(area);

    if let Some(err) = &app.search_error {
        frame.render_widget(block, area);
        frame.render_widget(
            Paragraph::new(Span::styled(
                format!("{}: {err}", labels.error_prefix),
                Style::default().fg(Color::Red),
            )),
            inner,
        );
        return;
    }

    if app.results.is_empty() {
        frame.render_widget(block, area);
        let msg = if app.searching {
            labels.searching
        } else if app.file_include.value().is_empty() && app.content_include.value().is_empty() {
            labels.empty_type_hint
        } else {
            labels.empty_results
        };
        frame.render_widget(
            Paragraph::new(Span::styled(msg, Style::default().fg(Color::DarkGray))),
            inner,
        );
        return;
    }

    let list_items: Vec<ListItem> = app
        .results
        .iter()
        .map(|item| build_result_item(item, app.is_marked(item)))
        .collect();

    let list = List::new(list_items)
        .block(block)
        .highlight_style(
            Style::default()
                .bg(Color::Rgb(38, 49, 68))
                .add_modifier(Modifier::BOLD),
        );

    let mut state = ListState::default();
    state.select(Some(app.selected_idx.min(app.results.len() - 1)));
    frame.render_stateful_widget(list, area, &mut state);
}

fn build_result_item(item: &MatchItem, marked: bool) -> ListItem<'static> {
    let mark = if marked {
        Span::styled(
            "✓ ",
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Span::raw("  ")
    };

    let mut spans = vec![mark];

    if let (Some(line_no), Some(line_text)) = (item.line, item.line_text.as_deref()) {
        spans.push(Span::styled(
            item.rel_path.clone(),
            Style::default().fg(Color::Cyan),
        ));
        spans.push(Span::styled(
            format!(":{line_no} "),
            Style::default().fg(Color::Yellow),
        ));
        push_highlighted_spans(
            &mut spans,
            line_text.trim_start(),
            &shift_spans(&item.spans, line_text.len() - line_text.trim_start().len()),
            Style::default().fg(Color::White),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        );
    } else {
        push_highlighted_spans(
            &mut spans,
            &item.rel_path,
            &item.spans,
            Style::default().fg(Color::White),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        );
    }

    ListItem::new(Line::from(spans))
}

fn shift_spans(spans: &[(usize, usize)], trim_offset: usize) -> Vec<(usize, usize)> {
    spans
        .iter()
        .filter_map(|&(s, e)| {
            let s2 = s.saturating_sub(trim_offset);
            let e2 = e.saturating_sub(trim_offset);
            (s2 < e2).then_some((s2, e2))
        })
        .collect()
}

fn push_highlighted_spans(
    out: &mut Vec<Span<'static>>,
    text: &str,
    spans: &[(usize, usize)],
    base_style: Style,
    match_style: Style,
) {
    if spans.is_empty() {
        out.push(Span::styled(text.to_owned(), base_style));
        return;
    }
    let mut cursor = 0usize;
    for &(start, end) in spans {
        let start = start.min(text.len());
        let end = end.min(text.len());
        if !text.is_char_boundary(start) || !text.is_char_boundary(end) || start >= end {
            continue;
        }
        if start > cursor {
            out.push(Span::styled(text[cursor..start].to_owned(), base_style));
        }
        out.push(Span::styled(text[start..end].to_owned(), match_style));
        cursor = end;
    }
    if cursor < text.len() {
        out.push(Span::styled(text[cursor..].to_owned(), base_style));
    }
}

fn render_preview(
    frame: &mut Frame,
    area: Rect,
    app: &mut App,
    preview_cache: &mut PreviewCache,
) {
    let labels = app.labels();
    let selected = app
        .selected_item()
        .map(|item| (item.path.clone(), item.rel_path.clone(), item.line));

    let title = match &selected {
        Some((_, rel, Some(line))) => format!(" {} · {rel}:{line} ", labels.preview_title),
        Some((_, rel, None)) => format!(" {} · {rel} ", labels.preview_title),
        None => format!(" {} ", labels.preview_title),
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::DarkGray))
        .title(title);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    app.preview_height = inner.height.max(1) as usize;

    let Some((path, _, line)) = selected else {
        frame.render_widget(
            Paragraph::new(Span::styled(
                labels.no_preview_selected,
                Style::default().fg(Color::DarkGray),
            )),
            inner,
        );
        return;
    };

    let doc = preview_cache.get_or_load(&path, line);
    if let Some(status_msg) = doc.status.message(labels) {
        frame.render_widget(
            Paragraph::new(Span::styled(
                status_msg,
                Style::default().fg(Color::Yellow),
            )),
            inner,
        );
        return;
    }

    let top = app.preview_top(doc.total_lines, inner.height as usize);
    let visible: Vec<Line<'static>> = doc
        .lines
        .iter()
        .skip(top)
        .take(inner.height as usize)
        .cloned()
        .collect();
    frame.render_widget(Paragraph::new(visible), inner);
}

fn render_footer(frame: &mut Frame, area: Rect, app: &App) {
    let labels = app.labels();
    let payload = app.copy_payload(CopyKind::Auto);
    let mut line1_spans = Vec::new();

    if let Some(status) = &app.status_message {
        match status.kind {
            StatusKind::Copied => {
                line1_spans.push(Span::raw(" "));
                line1_spans.push(Span::styled(
                    format!(" ✓ {} ", labels.copied_to_clipboard),
                    Style::default()
                        .fg(Color::Black)
                        .bg(Color::Green)
                        .add_modifier(Modifier::BOLD),
                ));
                line1_spans.push(Span::styled(
                    format!(" {}", status.text),
                    Style::default()
                        .fg(Color::Green)
                        .add_modifier(Modifier::BOLD),
                ));
            }
            StatusKind::Notice => {
                line1_spans.push(Span::styled(
                    format!(" {}", status.text),
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ));
            }
        }
    } else if payload.is_empty() {
        line1_spans.push(Span::styled(
            format!(" {}: -", labels.will_copy),
            Style::default().fg(Color::DarkGray),
        ));
    } else {
        let summary = copy::summarize_payload(&payload);
        line1_spans.push(Span::styled(
            format!(" {} (Enter): ", labels.will_copy),
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        ));
        line1_spans.push(Span::styled(summary, Style::default().fg(Color::White)));
    }

    if app.truncated {
        line1_spans.push(Span::styled(
            format!("  [{}]", labels.truncated),
            Style::default().fg(Color::Yellow),
        ));
    }

    let line2 = Line::from(Span::styled(
        format!(" {}", labels.key_legend),
        Style::default().fg(Color::DarkGray),
    ));

    frame.render_widget(
        Paragraph::new(vec![Line::from(line1_spans), line2]),
        area,
    );
}

fn render_help_overlay(frame: &mut Frame, area: Rect, app: &App) {
    if area.width < 12 || area.height < 6 {
        return;
    }
    let labels = app.labels();
    let popup_w = area.width.saturating_sub(4).min(78).max(area.width.min(20));
    let desired_h = (labels.help_rows.len() as u16) + 4;
    let popup_h = area.height.saturating_sub(2).min(desired_h).max(area.height.min(6));
    let x = area.x + (area.width - popup_w) / 2;
    let y = area.y + (area.height - popup_h) / 2;
    let popup = Rect::new(x, y, popup_w, popup_h);

    frame.render_widget(Clear, popup);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan))
        .title(format!(" {} ", labels.help_title));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let key_col_w = 24usize;
    let mut lines: Vec<Line<'static>> = labels
        .help_rows
        .iter()
        .map(|(shortcut, desc)| {
            let w = shortcut.width();
            let pad = " ".repeat(key_col_w.saturating_sub(w));
            Line::from(vec![
                Span::styled(
                    format!(" {shortcut}{pad} "),
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled((*desc).to_owned(), Style::default().fg(Color::White)),
            ])
        })
        .collect();

    if inner.height as usize > lines.len() + 1 {
        lines.push(Line::default());
        lines.push(Line::from(Span::styled(
            format!(" {}", labels.help_close_hint),
            Style::default().fg(Color::DarkGray),
        )));
    } else if inner.height as usize > lines.len() {
        lines.push(Line::from(Span::styled(
            format!(" {}", labels.help_close_hint),
            Style::default().fg(Color::DarkGray),
        )));
    }

    frame.render_widget(Paragraph::new(lines), inner);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{i18n::Locale, search::SearchResult};
    use ratatui::{Terminal, backend::TestBackend};
    use std::fs;
    use tempfile::TempDir;

    fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
        let buf = terminal.backend().buffer();
        let mut out = String::new();
        for y in 0..buf.area.height {
            let mut x = 0;
            while x < buf.area.width {
                let sym = buf[(x, y)].symbol();
                out.push_str(sym);
                x += sym.width().max(1) as u16;
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn computes_cjk_korean_visual_cursor_width_not_char_index() {
        let mut input = Input::new("한글a".to_owned());
        // Cursor at end: 3 chars, but visual width is 2 + 2 + 1 = 5.
        assert_eq!(input.cursor(), 3);
        assert_eq!(cursor_prefix_width(&input), 5);
        assert_eq!(input.visual_cursor(), 5);

        // Move cursor left once (before 'a'): 2 chars, visual width = 4.
        input.handle(tui_input::InputRequest::GoToPrevChar);
        assert_eq!(input.cursor(), 2);
        assert_eq!(cursor_prefix_width(&input), 4);
        assert_eq!(input.visual_cursor(), 4);
    }

    #[test]
    fn renders_korean_and_english_uis_collapsed_and_expanded() {
        let dir = TempDir::new().unwrap();
        let sample = dir.path().join("justfile");
        fs::write(&sample, "default:\n\tcargo test\n").unwrap();

        let mut cache = PreviewCache::with_no_color(true);
        let mut app = App::new(dir.path().to_path_buf(), Locale::Ko, PathStyle::Relative);
        app.apply_search_result(SearchResult {
            items: vec![MatchItem {
                path: sample,
                rel_path: "justfile".into(),
                line: Some(2),
                line_text: Some("\tcargo test".into()),
                spans: vec![(7, 11)],
            }],
            truncated: false,
            error: None,
            elapsed_ms: 2,
        });

        let backend = TestBackend::new(110, 28);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| render(frame, &mut app, &mut cache))
            .unwrap();
        let ko_collapsed = buffer_text(&terminal);
        assert!(ko_collapsed.contains("무엇을 찾고 있나요?"));
        assert!(ko_collapsed.contains("경로·파일 포함"));
        assert!(ko_collapsed.contains("복사 예정 (Enter): justfile:2"));
        assert!(!ko_collapsed.contains("경로·파일 제외"));

        // Expand drawer and toggle to English at narrow width (< 90 cols).
        app.options_open = true;
        app.locale = Locale::En;
        let narrow = TestBackend::new(80, 28);
        let mut narrow_term = Terminal::new(narrow).unwrap();
        narrow_term
            .draw(|frame| render(frame, &mut app, &mut cache))
            .unwrap();
        let en_expanded = buffer_text(&narrow_term);
        assert!(en_expanded.contains("What are you looking for?"));
        assert!(en_expanded.contains("Path excludes"));
        assert!(en_expanded.contains("Search folder"));
        assert!(en_expanded.contains("Will copy (Enter): justfile:2"));
    }

    #[test]
    fn renders_help_overlay_in_korean_and_english() {
        let dir = TempDir::new().unwrap();
        let mut cache = PreviewCache::with_no_color(true);
        let mut app = App::new(dir.path().to_path_buf(), Locale::Ko, PathStyle::Relative);
        app.help_open = true;

        let backend = TestBackend::new(110, 28);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| render(frame, &mut app, &mut cache))
            .unwrap();
        let ko_help = buffer_text(&terminal);
        assert!(ko_help.contains("단축키 도움말"));
        assert!(ko_help.contains("Ctrl-V"));
        assert!(ko_help.contains("Ctrl-X"));
        assert!(ko_help.contains("Ctrl-L"));
        assert!(ko_help.contains("Ctrl-J / e"));
        assert!(ko_help.contains("Ctrl-C / Ctrl-Q"));
        assert!(ko_help.contains("F1 또는 Esc로 닫기"));

        app.locale = Locale::En;
        let narrow = TestBackend::new(60, 20);
        let mut narrow_term = Terminal::new(narrow).unwrap();
        narrow_term
            .draw(|frame| render(frame, &mut app, &mut cache))
            .unwrap();
        let en_help = buffer_text(&narrow_term);
        assert!(en_help.contains("Keyboard shortcuts"));
        assert!(en_help.contains("Ctrl-V"));
    }

    #[test]
    fn renders_copied_to_clipboard_status_and_ctrl_c_q_legend() {
        let dir = TempDir::new().unwrap();
        let mut cache = PreviewCache::with_no_color(true);
        let mut app = App::new(dir.path().to_path_buf(), Locale::Ko, PathStyle::Relative);
        app.set_copied_status("justfile:2".to_owned());

        let backend = TestBackend::new(120, 28);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| render(frame, &mut app, &mut cache))
            .unwrap();
        let ko_rendered = buffer_text(&terminal);
        assert!(ko_rendered.contains("클립보드에 복사됨"));
        assert!(ko_rendered.contains("justfile:2"));
        assert!(ko_rendered.contains("Ctrl-J 편집"));
        assert!(ko_rendered.contains("Ctrl-C/Q 종료"));

        app.locale = Locale::En;
        terminal
            .draw(|frame| render(frame, &mut app, &mut cache))
            .unwrap();
        let en_rendered = buffer_text(&terminal);
        assert!(en_rendered.contains("Copied to clipboard"));
        assert!(en_rendered.contains("justfile:2"));
        assert!(en_rendered.contains("Ctrl-J edit"));
        assert!(en_rendered.contains("Ctrl-C/Q quit"));

        app.set_notice("Nothing to copy".to_owned());
        terminal
            .draw(|frame| render(frame, &mut app, &mut cache))
            .unwrap();
        let notice_rendered = buffer_text(&terminal);
        assert!(notice_rendered.contains("Nothing to copy"));
        assert!(!notice_rendered.contains("Copied to clipboard"));
    }
}
