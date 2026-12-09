use crossterm::event::{self, Event, KeyEventKind};
use pathfinder_tui::{
    app::{App, Command, expand_tilde},
    copy::{self, PathStyle},
    i18n::Locale,
    preview::PreviewCache,
    search::{SearchQuery, SearchResult, run_search},
    terminal::{TerminalSession, resolve_editor_from_env},
    ui,
    worker::Worker,
};
use std::{
    ffi::OsString,
    io::{self, ErrorKind},
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};

const SEARCH_DEBOUNCE: Duration = Duration::from_millis(30);
const POLL_INTERVAL: Duration = Duration::from_millis(25);

#[derive(Debug, PartialEq, Eq)]
struct CliOptions {
    dir: Option<PathBuf>,
    locale: Option<Locale>,
    path_style: PathStyle,
    print_stdout: bool,
    quiet: bool,
    show_help: bool,
    show_version: bool,
}

fn parse_args<I>(args: I) -> Result<CliOptions, String>
where
    I: IntoIterator<Item = OsString>,
{
    let mut opts = CliOptions {
        dir: None,
        locale: None,
        path_style: PathStyle::Relative,
        print_stdout: false,
        quiet: false,
        show_help: false,
        show_version: false,
    };

    let mut iter = args.into_iter().skip(1);
    while let Some(arg) = iter.next() {
        let Some(s) = arg.to_str() else {
            if opts.dir.is_some() {
                return Err("Expected at most one directory argument".into());
            }
            opts.dir = Some(PathBuf::from(arg));
            continue;
        };
        match s {
            "-h" | "--help" => opts.show_help = true,
            "-V" | "--version" => opts.show_version = true,
            "--abs" => opts.path_style = PathStyle::Absolute,
            "--rel" => opts.path_style = PathStyle::Relative,
            "--print" => opts.print_stdout = true,
            "--quiet" => opts.quiet = true,
            "--lang" => {
                let Some(val) = iter.next() else {
                    return Err("--lang requires 'ko' or 'en'".into());
                };
                opts.locale = Some(parse_lang(&val)?);
            }
            _ if s.starts_with("--lang=") => {
                let val = &s["--lang=".len()..];
                opts.locale = Some(parse_lang_str(val)?);
            }
            _ if s.starts_with('-') => {
                return Err(format!("Unknown flag: {s} (see pafi --help)"));
            }
            _ => {
                if opts.dir.is_some() {
                    return Err(format!("Unexpected extra argument: {s}"));
                }
                opts.dir = Some(PathBuf::from(arg));
            }
        }
    }
    Ok(opts)
}

fn parse_lang(val: &OsString) -> Result<Locale, String> {
    let Some(s) = val.to_str() else {
        return Err("--lang requires 'ko' or 'en'".into());
    };
    parse_lang_str(s)
}

fn parse_lang_str(val: &str) -> Result<Locale, String> {
    match val.to_ascii_lowercase().as_str() {
        "ko" => Ok(Locale::Ko),
        "en" => Ok(Locale::En),
        _ => Err(format!("Invalid --lang '{val}'; expected 'ko' or 'en'")),
    }
}

fn print_help() {
    println!(
        "{}\n\n\
Usage: pafi [OPTIONS] [DIR]\n\n\
Options:\n  \
  --lang <ko|en>   Set UI language (default: auto from LC_ALL/LC_MESSAGES/LANG)\n  \
  --rel            Copy relative paths (default)\n  \
  --abs            Copy absolute paths\n  \
  --print          Print last copied reference(s) to stdout on exit\n  \
  --quiet          Suppress stderr copy confirmation on exit\n  \
  -V, --version    Print version\n  \
  -h, --help       Print help\n\n\
Keybindings:\n  \
  Tab / Shift-Tab  Cycle focus\n  \
  Up/Down Ctrl-N/P Move selection\n  \
  Space / Ctrl-T   Toggle multi-select mark\n  \
  PageUp/PageDown  Scroll preview\n  \
  Enter            Copy best reference (path:line or path) via OSC 52\n  \
  Ctrl-F / Ctrl-D  Copy file path / directory path via OSC 52\n  \
  Ctrl-J / e       Open selected item in $VISUAL/$EDITOR (e in results)\n  \
  Ctrl-O           Toggle excludes, folder, and option drawer\n  \
  Ctrl-E           Toggle Regex mode\n  \
  Ctrl-R           Toggle Relative / Absolute paths\n  \
  Ctrl-G           Pick folder with yazi\n  \
  Ctrl-V / Ctrl-X  Toggle hidden / gitignored files\n  \
  Ctrl-L           Toggle Korean / English UI\n  \
  F1 / ?           Toggle keyboard help (? in results)\n  \
  Ctrl-C / Ctrl-Q  Quit",
        pathfinder_tui::version_line()
    );
}

fn resolve_start_dir(dir: Option<PathBuf>) -> io::Result<PathBuf> {
    let raw = match dir {
        Some(path) => {
            let s = path.to_string_lossy();
            if s == "~" || s.starts_with("~/") {
                expand_tilde(&s)
            } else {
                path
            }
        }
        None => std::env::current_dir()?,
    };
    let abs = std::path::absolute(&raw)?;
    if !abs.is_dir() {
        return Err(io::Error::new(
            ErrorKind::NotFound,
            format!("Not a directory: {}", abs.display()),
        ));
    }
    Ok(abs)
}

fn run() -> io::Result<()> {
    let opts = parse_args(std::env::args_os())
        .map_err(|msg| io::Error::new(ErrorKind::InvalidInput, msg))?;

    if opts.show_help {
        print_help();
        return Ok(());
    }
    if opts.show_version {
        println!("{}", pathfinder_tui::version_line());
        return Ok(());
    }

    let start_dir = resolve_start_dir(opts.dir)?;
    let locale = opts.locale.unwrap_or_else(Locale::detect);
    let mut app = App::new(start_dir, locale, opts.path_style);
    let mut preview_cache = PreviewCache::new();
    let mut terminal = TerminalSession::open()?;

    let (tx, rx) = mpsc::sync_channel::<(u64, SearchResult)>(8);
    let worker: Worker<SearchQuery> = Worker::new("pafi-search", move |id, query, cancel| {
        let result = run_search(&query, &cancel);
        if !cancel.cancelled() {
            let _ = tx.send((id, result));
        }
    });

    let mut search_id: u64 = 1;
    worker.submit(search_id, app.search_query());
    let mut pending_search_at: Option<Instant> = None;

    let mut last_copied: Option<String> = None;

    loop {
        while let Ok((id, result)) = rx.try_recv() {
            if id == search_id {
                app.apply_search_result(result);
            }
        }

        if let Some(deadline) = pending_search_at
            && Instant::now() >= deadline
        {
            pending_search_at = None;
            search_id += 1;
            app.searching = true;
            worker.submit(search_id, app.search_query());
        }

        terminal.draw(|frame| ui::render(frame, &mut app, &mut preview_cache))?;

        let wait = pending_search_at
            .map(|d| d.saturating_duration_since(Instant::now()).min(POLL_INTERVAL))
            .unwrap_or(POLL_INTERVAL);

        if event::poll(wait)? {
            match event::read()? {
                Event::Key(key) if key.kind != KeyEventKind::Release => {
                    match app.handle_key(key) {
                        Command::None => {}
                        Command::TriggerSearch => {
                            let is_toggle = key
                                .modifiers
                                .contains(crossterm::event::KeyModifiers::CONTROL);
                            if is_toggle {
                                pending_search_at = None;
                                search_id += 1;
                                app.searching = true;
                                worker.submit(search_id, app.search_query());
                            } else {
                                pending_search_at = Some(Instant::now() + SEARCH_DEBOUNCE);
                            }
                        }
                        Command::OpenYazi => match terminal.run_yazi_picker(&app.active_root) {
                            Ok(Some(chosen)) => {
                                app.set_root_dir(chosen);
                                preview_cache.clear();
                                pending_search_at = None;
                                search_id += 1;
                                app.searching = true;
                                worker.submit(search_id, app.search_query());
                            }
                            Ok(None) => {}
                            Err(err) => {
                                let msg = if err.kind() == ErrorKind::NotFound {
                                    app.labels().yazi_missing.to_owned()
                                } else {
                                    format!("{}: {err}", app.labels().yazi_failed)
                                };
                                app.set_notice(msg);
                            }
                        },
                        Command::OpenEditor => {
                            if let Some((path, line)) = app
                                .selected_item()
                                .map(|item| (item.path.clone(), item.line))
                            {
                                let cmd = resolve_editor_from_env(&path, line);
                                match terminal.run_editor(&app.active_root, &cmd) {
                                    Ok(status) => {
                                        preview_cache.clear();
                                        pending_search_at = None;
                                        search_id += 1;
                                        app.searching = true;
                                        worker.submit(search_id, app.search_query());
                                        if !status.success() {
                                            let msg = format!(
                                                "{} ({}): {status}",
                                                app.labels().editor_failed,
                                                cmd.program
                                            );
                                            app.set_notice(msg);
                                        }
                                    }
                                    Err(err) => {
                                        let msg = if err.kind() == ErrorKind::NotFound {
                                            format!(
                                                "{} ({})",
                                                app.labels().editor_missing,
                                                cmd.program
                                            )
                                        } else {
                                            format!(
                                                "{} ({}): {err}",
                                                app.labels().editor_failed,
                                                cmd.program
                                            )
                                        };
                                        app.set_notice(msg);
                                    }
                                }
                            } else {
                                let msg = app.labels().nothing_to_open.to_owned();
                                app.set_notice(msg);
                            }
                        }
                        Command::Copy(kind) => {
                            let payload = app.copy_payload(kind);
                            if payload.is_empty() {
                                let msg = app.labels().nothing_to_copy.to_owned();
                                app.set_notice(msg);
                            } else {
                                terminal.write_osc52(&payload)?;
                                let summary = copy::summarize_payload(&payload);
                                app.set_copied_status(summary);
                                last_copied = Some(payload);
                            }
                        }
                        Command::Exit => {
                            break;
                        }
                    }
                }
                Event::Resize(_, _) => {
                    terminal.redraw()?;
                }
                _ => {}
            }
        }
    }

    drop(terminal);

    if let Some(payload) = last_copied {
        if opts.print_stdout {
            println!("{payload}");
        }
        if !opts.quiet {
            eprintln!(
                "{}: {}",
                app.labels().copied_prefix,
                copy::summarize_payload(&payload)
            );
        }
    }

    Ok(())
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pafi: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cli_flags_and_dir() {
        let opts = parse_args([
            OsString::from("pafi"),
            OsString::from("--lang"),
            OsString::from("ko"),
            OsString::from("--abs"),
            OsString::from("--print"),
            OsString::from("--quiet"),
            OsString::from("/tmp"),
        ])
        .unwrap();

        assert_eq!(
            opts,
            CliOptions {
                dir: Some(PathBuf::from("/tmp")),
                locale: Some(Locale::Ko),
                path_style: PathStyle::Absolute,
                print_stdout: true,
                quiet: true,
                show_help: false,
                show_version: false,
            }
        );
    }

    #[test]
    fn rejects_invalid_lang_and_unknown_flags() {
        assert!(parse_args([OsString::from("pafi"), OsString::from("--lang=fr")]).is_err());
        assert!(parse_args([OsString::from("pafi"), OsString::from("--bogus")]).is_err());
    }
}
