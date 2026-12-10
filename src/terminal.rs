use crate::copy;
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    execute, queue,
    terminal::{
        BeginSynchronizedUpdate, EndSynchronizedUpdate, EnterAlternateScreen, LeaveAlternateScreen,
        disable_raw_mode, enable_raw_mode,
    },
};
use ratatui::{
    Frame, Terminal,
    backend::{Backend, ClearType, CrosstermBackend, WindowSize},
    buffer::Cell,
    layout::{Position, Size},
};
use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    io::{self, Write},
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
};

struct TtyBackend {
    commands: Vec<u8>,
    tty: File,
    cursor_visible: bool,
}

impl TtyBackend {
    fn new(tty: File) -> Self {
        Self {
            commands: Vec::new(),
            tty,
            cursor_visible: false,
        }
    }

    fn begin(&mut self) -> io::Result<()> {
        queue!(self.commands, BeginSynchronizedUpdate, Hide)
    }

    fn finish(&mut self, success: bool) -> io::Result<()> {
        if success && self.cursor_visible {
            queue!(self.commands, Show)?;
        }
        queue!(self.commands, EndSynchronizedUpdate)?;
        let res = self
            .tty
            .write_all(&self.commands)
            .and_then(|()| self.tty.flush());
        self.commands.clear();
        if res.is_err() {
            let _ = execute!(self.tty, EndSynchronizedUpdate);
        }
        res
    }

    fn tty_size(&self) -> io::Result<Size> {
        let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
        // SAFETY: ws points to initialized zeroed winsize; tty fd is open.
        if unsafe { libc::ioctl(self.tty.as_raw_fd(), libc::TIOCGWINSZ, &mut ws) } == 0
            && ws.ws_col > 0
            && ws.ws_row > 0
        {
            return Ok(Size::new(ws.ws_col, ws.ws_row));
        }
        CrosstermBackend::new(io::sink()).size()
    }
}

impl Backend for TtyBackend {
    type Error = io::Error;

    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        CrosstermBackend::new(&mut self.commands).draw(content)
    }

    fn hide_cursor(&mut self) -> io::Result<()> {
        self.cursor_visible = false;
        queue!(self.commands, Hide)
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        self.cursor_visible = true;
        Ok(())
    }

    fn get_cursor_position(&mut self) -> io::Result<Position> {
        // Avoid crossterm's global cursor query, which writes DSR to stdout.
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "cursor query disabled on tty backend",
        ))
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> io::Result<()> {
        let Position { x, y } = position.into();
        queue!(self.commands, MoveTo(x, y))
    }

    fn clear(&mut self) -> io::Result<()> {
        CrosstermBackend::new(&mut self.commands).clear()
    }

    fn clear_region(&mut self, clear_type: ClearType) -> io::Result<()> {
        CrosstermBackend::new(&mut self.commands).clear_region(clear_type)
    }

    fn size(&self) -> io::Result<Size> {
        self.tty_size()
    }

    fn window_size(&mut self) -> io::Result<WindowSize> {
        let size = self.tty_size()?;
        Ok(WindowSize {
            columns_rows: size,
            pixels: Size::default(),
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorCommand {
    pub program: String,
    pub args: Vec<OsString>,
}

pub fn resolve_editor_from_env(path: &Path, line: Option<usize>) -> EditorCommand {
    let visual = std::env::var("VISUAL").ok();
    let editor = std::env::var("EDITOR").ok();
    resolve_editor_command(visual.as_deref(), editor.as_deref(), path, line)
}

pub fn resolve_editor_command(
    visual: Option<&str>,
    editor: Option<&str>,
    path: &Path,
    line: Option<usize>,
) -> EditorCommand {
    let mut words = [visual, editor]
        .into_iter()
        .flatten()
        .map(parse_command_words)
        .find(|parsed| !parsed.is_empty())
        .unwrap_or_else(|| vec!["vi".to_owned()]);

    let program = words.remove(0);
    let mut args: Vec<OsString> = words.into_iter().map(OsString::from).collect();

    let basename = Path::new(&program)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&program)
        .to_ascii_lowercase();

    match basename.as_str() {
        "vi" | "vim" | "nvim" | "view" | "gvim" | "vim.basic" | "vim.tiny" | "nano" | "emacs"
        | "emacsclient" | "joe" | "jed" | "kak" | "less" | "micro" => {
            if let Some(line) = line {
                args.push(OsString::from(format!("+{line}")));
            }
            args.push(path.as_os_str().to_os_string());
        }
        "hx" | "helix" | "zed" | "subl" | "sublime_text" => {
            args.push(path_with_line(path, line));
        }
        "code" | "code-insiders" | "codium" | "cursor" | "windsurf" => {
            if line.is_some() {
                args.push(OsString::from("--goto"));
            }
            args.push(path_with_line(path, line));
        }
        _ => {
            args.push(path.as_os_str().to_os_string());
        }
    }

    EditorCommand { program, args }
}

fn path_with_line(path: &Path, line: Option<usize>) -> OsString {
    let mut target = path.as_os_str().to_os_string();
    if let Some(line) = line {
        target.push(format!(":{line}"));
    }
    target
}

fn parse_command_words(raw: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for ch in raw.chars() {
        if escaped {
            current.push(ch);
            in_token = true;
            escaped = false;
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            } else {
                current.push(ch);
            }
            continue;
        }
        if in_double {
            match ch {
                '"' => in_double = false,
                '\\' => escaped = true,
                _ => current.push(ch),
            }
            continue;
        }
        match ch {
            '\'' => {
                in_single = true;
                in_token = true;
            }
            '"' => {
                in_double = true;
                in_token = true;
            }
            '\\' => {
                escaped = true;
                in_token = true;
            }
            c if c.is_whitespace() => {
                if in_token {
                    words.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            _ => {
                current.push(ch);
                in_token = true;
            }
        }
    }

    if escaped {
        current.push('\\');
        in_token = true;
    }
    if in_token {
        words.push(current);
    }
    words
}

pub struct TerminalSession {
    terminal: Terminal<TtyBackend>,
    cleanup: File,
    original_modes: libc::termios,
}

impl TerminalSession {
    pub fn open() -> io::Result<Self> {
        let writer = OpenOptions::new().read(true).write(true).open("/dev/tty")?;
        let cleanup = writer.try_clone()?;
        let mut original_modes = std::mem::MaybeUninit::uninit();
        // SAFETY: cleanup owns an open /dev/tty fd and original_modes points to valid MaybeUninit<termios>.
        if unsafe { libc::tcgetattr(cleanup.as_raw_fd(), original_modes.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: tcgetattr succeeded above, so original_modes is fully initialized.
        let original_modes = unsafe { original_modes.assume_init() };

        let mut session = Self {
            terminal: Terminal::new(TtyBackend::new(writer))?,
            cleanup,
            original_modes,
        };
        enable_raw_mode()?;
        execute!(session.cleanup, EnterAlternateScreen, Hide)?;
        session.redraw()?;
        Ok(session)
    }

    pub fn size(&self) -> io::Result<Size> {
        self.terminal.size()
    }

    pub fn draw(&mut self, render: impl FnOnce(&mut Frame)) -> io::Result<()> {
        self.terminal.backend_mut().begin()?;
        let draw_res = self.terminal.draw(render).map(|_| ());
        let finish_res = self.terminal.backend_mut().finish(draw_res.is_ok());
        draw_res.and(finish_res)
    }

    pub fn redraw(&mut self) -> io::Result<()> {
        let area = self.terminal.size()?.into();
        self.terminal.backend_mut().begin()?;
        let res = self
            .terminal
            .hide_cursor()
            .and_then(|()| self.terminal.resize(area));
        let finish_res = self.terminal.backend_mut().finish(res.is_ok());
        res.and(finish_res)
    }

    pub fn write_osc52(&mut self, payload: &str) -> io::Result<()> {
        copy::write_osc52(&mut self.cleanup, payload)
    }

    fn run_in_tty<T>(
        &mut self,
        label: &str,
        action: impl FnOnce(File, File, File) -> io::Result<T>,
    ) -> io::Result<T> {
        let suspend = (|| {
            self.cleanup.flush()?;
            execute!(self.cleanup, LeaveAlternateScreen, Show)?;
            disable_raw_mode()?;
            self.restore_modes()
        })();

        let child_res = suspend.and_then(|()| {
            let tty_in = OpenOptions::new().read(true).write(true).open("/dev/tty")?;
            let tty_out = tty_in.try_clone()?;
            let tty_err = tty_in.try_clone()?;
            action(tty_in, tty_out, tty_err)
        });

        let restore = (|| {
            self.restore_modes()?;
            enable_raw_mode()?;
            execute!(self.cleanup, EnterAlternateScreen, Hide)?;
            self.redraw()
        })();

        if let Err(restore_err) = restore {
            return Err(io::Error::other(format!(
                "Could not restore terminal after {label}: {restore_err}"
            )));
        }

        child_res
    }

    pub fn run_yazi_picker(&mut self, start_dir: &Path) -> io::Result<Option<PathBuf>> {
        let cwd_file = tempfile::NamedTempFile::new()?;
        let status = self.run_in_tty("yazi", |tty_in, tty_out, tty_err| {
            Command::new("yazi")
                .arg("--cwd-file")
                .arg(cwd_file.path())
                .arg(start_dir)
                .stdin(Stdio::from(tty_in))
                .stdout(Stdio::from(tty_out))
                .stderr(Stdio::from(tty_err))
                .status()
        })?;

        if !status.success() {
            return Ok(None);
        }

        let chosen = std::fs::read_to_string(cwd_file.path())?;
        let trimmed = chosen.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let path = PathBuf::from(trimmed);
        if path.is_dir() {
            Ok(Some(path))
        } else {
            Ok(None)
        }
    }

    pub fn run_editor(&mut self, work_dir: &Path, cmd: &EditorCommand) -> io::Result<ExitStatus> {
        self.run_in_tty(&cmd.program, |tty_in, tty_out, tty_err| {
            Command::new(&cmd.program)
                .args(&cmd.args)
                .current_dir(work_dir)
                .stdin(Stdio::from(tty_in))
                .stdout(Stdio::from(tty_out))
                .stderr(Stdio::from(tty_err))
                .status()
        })
    }

    fn restore_modes(&self) -> io::Result<()> {
        // SAFETY: cleanup owns an open /dev/tty fd and original_modes was captured via tcgetattr.
        if unsafe {
            libc::tcsetattr(
                self.cleanup.as_raw_fd(),
                libc::TCSANOW,
                &self.original_modes,
            )
        } == 0
        {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = self.restore_modes();
        let _ = execute!(
            self.cleanup,
            EndSynchronizedUpdate,
            LeaveAlternateScreen,
            Show
        );
        let _ = self.cleanup.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_editor_prefers_visual_then_editor_then_vi() {
        let file = Path::new("/tmp/foo.rs");

        assert_eq!(
            resolve_editor_command(Some("nvim"), Some("vim"), file, Some(12)),
            EditorCommand {
                program: "nvim".to_owned(),
                args: vec![OsString::from("+12"), OsString::from("/tmp/foo.rs")],
            }
        );

        assert_eq!(
            resolve_editor_command(Some("   "), Some("vim"), file, Some(12)),
            EditorCommand {
                program: "vim".to_owned(),
                args: vec![OsString::from("+12"), OsString::from("/tmp/foo.rs")],
            }
        );

        assert_eq!(
            resolve_editor_command(None, Some(""), file, None),
            EditorCommand {
                program: "vi".to_owned(),
                args: vec![OsString::from("/tmp/foo.rs")],
            }
        );
    }

    #[test]
    fn resolve_editor_formats_line_numbers_for_nvim_helix_code_and_unknown() {
        let file = Path::new("src/main.rs");

        assert_eq!(
            resolve_editor_command(None, Some("/usr/local/bin/NVIM"), file, Some(42)),
            EditorCommand {
                program: "/usr/local/bin/NVIM".to_owned(),
                args: vec![OsString::from("+42"), OsString::from("src/main.rs")],
            }
        );

        assert_eq!(
            resolve_editor_command(None, Some("hx"), file, Some(42)),
            EditorCommand {
                program: "hx".to_owned(),
                args: vec![OsString::from("src/main.rs:42")],
            }
        );

        assert_eq!(
            resolve_editor_command(None, Some("code"), file, Some(42)),
            EditorCommand {
                program: "code".to_owned(),
                args: vec![OsString::from("--goto"), OsString::from("src/main.rs:42")],
            }
        );

        assert_eq!(
            resolve_editor_command(None, Some("code"), file, None),
            EditorCommand {
                program: "code".to_owned(),
                args: vec![OsString::from("src/main.rs")],
            }
        );

        assert_eq!(
            resolve_editor_command(None, Some("custom-ed"), file, Some(42)),
            EditorCommand {
                program: "custom-ed".to_owned(),
                args: vec![OsString::from("src/main.rs")],
            }
        );
    }

    #[test]
    fn resolve_editor_parses_quoted_and_flagged_editor_commands() {
        let file = Path::new("README.md");

        assert_eq!(
            resolve_editor_command(Some("\"/opt/My Editor/nvim\" -u NONE"), None, file, Some(7)),
            EditorCommand {
                program: "/opt/My Editor/nvim".to_owned(),
                args: vec![
                    OsString::from("-u"),
                    OsString::from("NONE"),
                    OsString::from("+7"),
                    OsString::from("README.md"),
                ],
            }
        );

        assert_eq!(
            resolve_editor_command(None, Some("code --wait --reuse-window"), file, Some(3)),
            EditorCommand {
                program: "code".to_owned(),
                args: vec![
                    OsString::from("--wait"),
                    OsString::from("--reuse-window"),
                    OsString::from("--goto"),
                    OsString::from("README.md:3"),
                ],
            }
        );
    }
}
