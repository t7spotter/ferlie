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
        terminal::enable_raw_mode()?;
        let mut session = Self {
            display,
            mouse: None,
            enhanced: false,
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
            if !event::poll(Duration::from_millis(120))? {
                // A resize can arrive before the terminal input source has registered its
                // signal handler. Poll the dimensions as well so an idle screen catches up.
                let size = self.display.size()?;
                redraw = usize::from(size.width) != app.geo.width
                    || usize::from(size.height) != app.geo.height;
                continue;
            }
            match event::read()? {
                Event::Key(mut key) if key.kind != KeyEventKind::Release => {
                    if key.modifiers.contains(event::KeyModifiers::CONTROL) {
                        if let event::KeyCode::Char(ch) = key.code {
                            key.code = event::KeyCode::Char(ch.to_ascii_lowercase());
                        }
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
