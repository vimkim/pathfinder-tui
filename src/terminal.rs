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
    fs::{File, OpenOptions},
    io::{self, Write},
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    process::{Command, Stdio},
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
        let res = self.terminal.hide_cursor().and_then(|()| self.terminal.resize(area));
        let finish_res = self.terminal.backend_mut().finish(res.is_ok());
        res.and(finish_res)
    }

    pub fn write_osc52(&mut self, payload: &str) -> io::Result<()> {
        copy::write_osc52(&mut self.cleanup, payload)
    }

    pub fn run_yazi_picker(&mut self, start_dir: &Path) -> io::Result<Option<PathBuf>> {
        let cwd_file = tempfile::NamedTempFile::new()?;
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
            Command::new("yazi")
                .arg("--cwd-file")
                .arg(cwd_file.path())
                .arg(start_dir)
                .stdin(Stdio::from(tty_in))
                .stdout(Stdio::from(tty_out))
                .stderr(Stdio::from(tty_err))
                .status()
        });

        let restore = (|| {
            self.restore_modes()?;
            enable_raw_mode()?;
            execute!(self.cleanup, EnterAlternateScreen, Hide)?;
            self.redraw()
        })();

        if let Err(restore_err) = restore {
            return Err(io::Error::other(format!(
                "Could not restore terminal after yazi: {restore_err}"
            )));
        }

        let status = child_res?;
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
