//! The integrated terminal: a real shell in a pseudo-terminal (ConPTY on Windows),
//! started in the open folder, with the VT parser and screen grid of `alacritty_terminal`.
//!
//! The PTY is read on alacritty's own thread, which updates the grid and wakes the UI
//! only when output arrives: an idle terminal costs nothing.

pub mod keys;
pub mod view;

use crate::theme::pal;
use alacritty_terminal::event::{Event, EventListener, OnResize, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, Notifier};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::tty;
use alacritty_terminal::vte::ansi::Rgb;
use eframe::egui::{self, Color32};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

/// Forwards terminal events to the UI thread and wakes it.
#[derive(Clone)]
pub struct Listener {
    tx: Sender<Event>,
    ctx: egui::Context,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        let _ = self.tx.send(event);
        self.ctx.request_repaint();
    }
}

/// Grid size in cells.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GridSize {
    pub cols: usize,
    pub lines: usize,
}

impl Dimensions for GridSize {
    fn total_lines(&self) -> usize {
        self.lines
    }
    fn screen_lines(&self) -> usize {
        self.lines
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

pub struct Session {
    /// Unique for the app's lifetime: names the widget that holds the keyboard focus.
    pub id: u64,
    pub title: String,
    pub cwd: PathBuf,
    pub term: Arc<FairMutex<Term<Listener>>>,
    notifier: Notifier,
    events: Receiver<Event>,
    size: GridSize,
    cell: (u16, u16),
    pub exited: bool,
    /// Fraction of a line scrolled with the wheel, kept between frames.
    pub scroll_rest: f32,
}

impl Session {
    /// Start a shell in `cwd`: `shell` (program and arguments) or, if empty, the default.
    pub fn spawn(cwd: &Path, ctx: &egui::Context, id: u64, shell: &str) -> Result<Self, String> {
        let (program, args) = chosen_shell(shell);
        let mut options = tty::Options {
            shell: Some(tty::Shell::new(program.clone(), args)),
            working_directory: Some(cwd.to_path_buf()),
            ..Default::default()
        };
        #[cfg(windows)]
        {
            options.escape_args = true;
        }
        let size = GridSize {
            cols: 80,
            lines: 24,
        };
        let cell = (8, 18);
        let pty = tty::new(&options, window_size(size, cell), id).map_err(|e| e.to_string())?;
        let (tx, events) = mpsc::channel();
        let listener = Listener {
            tx,
            ctx: ctx.clone(),
        };
        let config = Config {
            scrolling_history: 10_000,
            ..Config::default()
        };
        let term = Arc::new(FairMutex::new(Term::new(config, &size, listener.clone())));
        let event_loop =
            EventLoop::new(term.clone(), listener, pty, false, false).map_err(|e| e.to_string())?;
        let notifier = Notifier(event_loop.channel());
        event_loop.spawn();
        Ok(Self {
            id,
            title: shell_name(&program),
            cwd: cwd.to_path_buf(),
            term,
            notifier,
            events,
            size,
            cell,
            exited: false,
            scroll_rest: 0.0,
        })
    }

    /// Send bytes to the shell, as if typed.
    pub fn write(&self, bytes: impl Into<std::borrow::Cow<'static, [u8]>>) {
        use alacritty_terminal::event::Notify;
        self.notifier.notify(bytes);
    }

    /// Follow the size of the panel. Cheap when nothing changed.
    pub fn resize(&mut self, size: GridSize, cell: (u16, u16)) {
        if size == self.size && cell == self.cell {
            return;
        }
        self.size = size;
        self.cell = cell;
        self.notifier.on_resize(window_size(size, cell));
        self.term.lock().resize(size);
    }

    /// Handle what the terminal asked for since the last frame.
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::PtyWrite(text) => self.write(text.into_bytes()),
                Event::ClipboardStore(_, text) => ctx.copy_text(text),
                Event::ColorRequest(index, reply) => {
                    let c = index_color(index);
                    let rgb = Rgb {
                        r: c.r(),
                        g: c.g(),
                        b: c.b(),
                    };
                    self.write(reply(rgb).into_bytes());
                }
                Event::TextAreaSizeRequest(reply) => {
                    self.write(reply(window_size(self.size, self.cell)).into_bytes());
                }
                Event::ChildExit(_) | Event::Exit => self.exited = true,
                _ => {}
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self
            .notifier
            .0
            .send(alacritty_terminal::event_loop::Msg::Shutdown);
    }
}

fn window_size(size: GridSize, (cell_width, cell_height): (u16, u16)) -> WindowSize {
    WindowSize {
        num_lines: size.lines as u16,
        num_cols: size.cols as u16,
        cell_width,
        cell_height,
    }
}

/// The terminals of the bottom panel.
#[derive(Default)]
pub struct Terminals {
    pub sessions: Vec<Session>,
    pub active: usize,
    pub visible: bool,
    next_id: u64,
}

impl Terminals {
    pub fn open(&mut self, cwd: &Path, ctx: &egui::Context, shell: &str) -> Result<(), String> {
        self.next_id += 1;
        let session = Session::spawn(cwd, ctx, self.next_id, shell)?;
        self.sessions.push(session);
        self.active = self.sessions.len() - 1;
        self.visible = true;
        Ok(())
    }

    pub fn close(&mut self, i: usize) {
        if i < self.sessions.len() {
            self.sessions.remove(i);
        }
        if self.active >= self.sessions.len() {
            self.active = self.sessions.len().saturating_sub(1);
        }
        if self.sessions.is_empty() {
            self.visible = false;
        }
    }

    pub fn active_mut(&mut self) -> Option<&mut Session> {
        self.sessions.get_mut(self.active)
    }

    /// Handle terminal events; a shell that exited closes its tab, as in VS Code.
    pub fn poll(&mut self, ctx: &egui::Context) {
        for s in &mut self.sessions {
            s.poll(ctx);
        }
        while let Some(i) = self.sessions.iter().position(|s| s.exited) {
            self.close(i);
        }
    }
}

/// The Terminal program setting: a program path (spaces allowed if it exists) or a
/// program followed by arguments; empty for the default shell.
fn chosen_shell(setting: &str) -> (String, Vec<String>) {
    let setting = setting.trim();
    if setting.is_empty() {
        return default_shell();
    }
    if Path::new(setting).is_file() {
        return (setting.to_owned(), Vec::new());
    }
    let mut parts = setting.split_whitespace().map(str::to_owned);
    let program = parts.next().unwrap_or_default();
    (program, parts.collect())
}

/// The shell to run: PowerShell 7 if installed, else Windows PowerShell; `$SHELL` elsewhere.
pub fn default_shell() -> (String, Vec<String>) {
    if cfg!(windows) {
        let program = if on_path("pwsh.exe") {
            "pwsh.exe"
        } else {
            "powershell.exe"
        };
        (program.into(), vec!["-NoLogo".into()])
    } else {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
        (shell, Vec::new())
    }
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
}

/// "pwsh.exe" → "pwsh", "/bin/zsh" → "zsh".
fn shell_name(program: &str) -> String {
    Path::new(program)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| program.to_owned())
}

// ── Colours ────────────────────────────────────────────────────────────────

/// Colour of an indexed terminal colour: the 16 ANSI colours from the Helix palette, the
/// xterm 6×6×6 cube and grey ramp, then foreground (256), background (257), cursor (258).
pub fn index_color(index: usize) -> Color32 {
    let p = pal();
    match index {
        0..=7 => p.ansi.normal[index],
        8..=15 => p.ansi.bright[index - 8],
        16..=231 => {
            let i = index - 16;
            let level = |v: usize| if v == 0 { 0 } else { (55 + v * 40) as u8 };
            Color32::from_rgb(level(i / 36), level(i / 6 % 6), level(i % 6))
        }
        232..=255 => {
            let v = (8 + (index - 232) * 10) as u8;
            Color32::from_gray(v)
        }
        257 => p.panel,
        258 => p.ansi.cursor,
        _ => p.ansi.foreground,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xterm_256_colours() {
        assert_eq!(index_color(16), Color32::from_rgb(0, 0, 0));
        assert_eq!(index_color(196), Color32::from_rgb(255, 0, 0));
        assert_eq!(index_color(231), Color32::from_rgb(255, 255, 255));
        assert_eq!(index_color(232), Color32::from_gray(8));
        assert_eq!(index_color(255), Color32::from_gray(238));
    }

    #[test]
    fn names_the_shell_from_its_program() {
        assert_eq!(shell_name("pwsh.exe"), "pwsh");
        assert_eq!(shell_name("/usr/bin/zsh"), "zsh");
    }

    #[test]
    fn starts_a_shell_in_the_given_folder() {
        let dir = std::env::temp_dir();
        let ctx = egui::Context::default();
        let session = Session::spawn(&dir, &ctx, 1, "").expect("spawn the default shell");
        assert_eq!(session.cwd, dir);
        assert!(!session.exited);
    }

    /// Visible text of the terminal, one string per screen line.
    fn screen_text(session: &Session) -> String {
        let term = session.term.lock();
        let mut text = String::new();
        let mut line = None;
        for cell in term.renderable_content().display_iter {
            if line != Some(cell.point.line) {
                text.push('\n');
                line = Some(cell.point.line);
            }
            text.push(cell.c);
        }
        text
    }

    #[test]
    fn typed_commands_reach_the_shell_and_output_reaches_the_grid() {
        let ctx = egui::Context::default();
        let mut session =
            Session::spawn(&std::env::temp_dir(), &ctx, 2, "").expect("spawn the default shell");
        session.resize(
            GridSize {
                cols: 100,
                lines: 30,
            },
            (8, 18),
        );
        // The command builds the marker from two halves, so only its output contains it whole.
        session.write(b"echo codix-$((20+22))ok\r".to_vec());
        if cfg!(windows) {
            session.write(b"echo ('codix-' + (20+22) + 'ok')\r".to_vec());
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while std::time::Instant::now() < deadline {
            session.poll(&ctx);
            if screen_text(&session).contains("codix-42ok") {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("no shell output in the grid:\n{}", screen_text(&session));
    }
}
