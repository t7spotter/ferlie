mod paint;

use crate::app::{App, Result};
use crossterm::{
    cursor::{Hide, Show},
    event::{
        self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, Event,
        KeyEventKind, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags,
        PushKeyboardEnhancementFlags,
    },
    execute,
    style::{Print, ResetColor},
    terminal::{self, DisableLineWrap, EnableLineWrap, EnterAlternateScreen, LeaveAlternateScreen},
};
use paint::Screen;
use ratatui::Terminal;
use signal_hook::{
    consts::signal::{SIGHUP, SIGINT, SIGQUIT, SIGTERM},
    flag,
};
use std::{
    io::{self, Stdout},
    panic::{self, AssertUnwindSafe},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};

struct Session {
    display: Terminal<Screen<Stdout>>,
    mouse: Option<bool>,
    enhanced: bool,
    /// The terminal's erase character is ^H, so Ctrl+H is the Backspace key.
    erase_is_ctrl_h: bool,
    _signals: Signals,
}

struct Signals {
    caught: Arc<AtomicUsize>,
    registered: Vec<signal_hook::SigId>,
}

impl Signals {
    fn new() -> io::Result<Self> {
        let mut signals = Self {
            caught: Arc::new(AtomicUsize::new(0)),
            registered: Vec::new(),
        };
        for number in [SIGHUP, SIGINT, SIGQUIT, SIGTERM] {
            signals.registered.push(flag::register_usize(
                number,
                Arc::clone(&signals.caught),
                number as usize,
            )?);
        }
        Ok(signals)
    }
}

impl Drop for Signals {
    fn drop(&mut self) {
        for id in self.registered.drain(..) {
            signal_hook::low_level::unregister(id);
        }
    }
}

impl Session {
    fn start() -> io::Result<Self> {
        let signals = Signals::new()?;
        // Obtain the initial terminal size before altering the terminal.
        let display = Terminal::new(Screen::new(io::stdout()))?;
        let erase_is_ctrl_h = erase_character() == Some(0x08);
        terminal::enable_raw_mode()?;
        let mut session = Self {
            display,
            mouse: None,
            enhanced: false,
            erase_is_ctrl_h,
            _signals: signals,
        };
        execute!(
            session.display.backend_mut(),
            EnterAlternateScreen,
            DisableLineWrap,
            EnableBracketedPaste,
            Hide
        )?;
        let term = std::env::var("TERM").unwrap_or_default();
        if [
            "xterm-kitty",
            "xterm-ghostty",
            "foot",
            "foot-extra",
            "wezterm",
        ]
        .contains(&term.as_str())
        {
            session.enhanced = true;
            execute!(
                session.display.backend_mut(),
                PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
            )?;
        }
        session.display.clear()?;
        Ok(session)
    }

    fn set_mouse(&mut self, enabled: bool) -> io::Result<()> {
        if self.mouse != Some(enabled) {
            if enabled {
                // Button motion mode sends drag reports without forwarding hover traffic over SSH.
                execute!(
                    self.display.backend_mut(),
                    Print("\x1b[?1000h\x1b[?1002h\x1b[?1006h")
                )?;
            } else {
                execute!(self.display.backend_mut(), DisableMouseCapture)?;
            }
            self.mouse = Some(enabled);
        }
        Ok(())
    }

    fn drive(&mut self, app: &mut App) -> Result<()> {
        let mut redraw = true;
        // Parsed events can remain inside the event reader after the terminal is drained.
        let mut pending = false;
        // After input, the first quiet tick looks for such events once more.
        let mut recheck = false;
        while !app.exiting {
            let signal = self._signals.caught.load(Ordering::Relaxed);
            if signal != 0 {
                return Err(format!("Interrupted by signal {signal}.").into());
            }
            if redraw {
                self.set_mouse(app.config.mouse)?;
                let rows = self.display.backend().rows();
                self.display.draw(|frame| {
                    crate::ui::render(frame, app);
                    rows.borrow_mut().prepare(frame.buffer_mut());
                })?;
                redraw = false;
            }
            if !pending {
                match wait_for_input(120) {
                    Input::Closed => return Err("The terminal closed.".into()),
                    Input::Ready => {}
                    Input::Quiet => {
                        // A resize can arrive before the terminal input source has registered
                        // its signal handler. Check the dimensions so an idle screen catches up.
                        let size = self.display.size()?;
                        redraw = usize::from(size.width) != app.geo.width
                            || usize::from(size.height) != app.geo.height;
                        if !std::mem::take(&mut recheck) {
                            continue;
                        }
                    }
                }
            }
            // Input is waiting or already parsed, so a short check suffices. The reader
            // busy-polls for sub-millisecond timeouts, so keep this short.
            pending = event::poll(Duration::from_micros(100))?;
            if !pending {
                continue;
            }
            recheck = true;
            match event::read()? {
                Event::Key(mut key) if key.kind != KeyEventKind::Release => {
                    if key.modifiers.contains(event::KeyModifiers::CONTROL) {
                        if let event::KeyCode::Char(ch) = key.code {
                            key.code = event::KeyCode::Char(ch.to_ascii_lowercase());
                        }
                    }
                    if self.erase_is_ctrl_h
                        && key.code == event::KeyCode::Char('h')
                        && key.modifiers == event::KeyModifiers::CONTROL
                    {
                        key = event::KeyEvent::new(
                            event::KeyCode::Backspace,
                            event::KeyModifiers::NONE,
                        );
                    }
                    app.key(key);
                }
                Event::Paste(value) => app.paste_event(&value),
                Event::Mouse(mouse)
                    if app.config.mouse && mouse.kind != event::MouseEventKind::Moved =>
                {
                    app.mouse(mouse)
                }
                Event::Resize(_, _) => {}
                _ => continue,
            }
            redraw = true;
        }
        Ok(())
    }
}

/// The erase character configured for the terminal, as `stty erase` shows it.
fn erase_character() -> Option<u8> {
    // SAFETY: tcgetattr fills the zeroed structure or reports an error.
    let mut settings: libc::termios = unsafe { std::mem::zeroed() };
    (unsafe { libc::tcgetattr(libc::STDIN_FILENO, &mut settings) } == 0)
        .then(|| settings.c_cc[libc::VERASE])
}

enum Input {
    Ready,
    Quiet,
    Closed,
}

/// Sleeps until the terminal has input, closes, or the timeout passes. A hang-up is
/// reported even when SIGHUP is blocked or sent to another process group. Signals such
/// as SIGWINCH end the wait early. select is used because macOS poll does not support
/// terminal devices.
fn wait_for_input(milliseconds: libc::suseconds_t) -> Input {
    let descriptor = libc::STDIN_FILENO;
    // SAFETY: the set and timeout are initialized locally and outlive the calls.
    unsafe {
        let mut readable: libc::fd_set = std::mem::zeroed();
        libc::FD_ZERO(&mut readable);
        libc::FD_SET(descriptor, &mut readable);
        let mut timeout = libc::timeval {
            tv_sec: 0,
            tv_usec: milliseconds * 1000,
        };
        let ready = libc::select(
            descriptor + 1,
            &mut readable,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut timeout,
        );
        if ready <= 0 {
            return Input::Quiet;
        }
        // In raw mode a live terminal is readable only with bytes waiting.
        let mut waiting: libc::c_int = 0;
        if libc::ioctl(descriptor, libc::FIONREAD, &mut waiting) != 0 || waiting == 0 {
            Input::Closed
        } else {
            Input::Ready
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let backend = self.display.backend_mut();
        if self.enhanced {
            let _ = execute!(backend, PopKeyboardEnhancementFlags);
        }
        let _ = execute!(
            backend,
            DisableMouseCapture,
            DisableBracketedPaste,
            ResetColor,
            Show,
            EnableLineWrap,
            LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}

pub fn run(mut app: App) -> Result<()> {
    let mut terminal = Session::start()?;
    let result = panic::catch_unwind(AssertUnwindSafe(|| terminal.drive(&mut app)));
    drop(terminal);
    match result {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(format!("{error}{}", app.recover()).into()),
        Err(payload) => {
            let message = payload
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| payload.downcast_ref::<&str>().copied())
                .unwrap_or("unknown panic");
            Err(format!("Unexpected editor failure · {message}{}", app.recover()).into())
        }
    }
}
