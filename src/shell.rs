use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use std::{
    collections::VecDeque,
    env,
    ffi::CStr,
    fs::File,
    io::{self, Read, Write},
    num::NonZeroU16,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, process::CommandExt},
    },
    path::Path,
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

pub const MAX_SESSIONS: usize = 4;
const MAX_INPUT: usize = 1024 * 1024;
const SCROLLBACK: usize = 2000;
const CHUNK: usize = 16 * 1024;

#[derive(Default)]
pub struct Shells {
    pub sessions: Vec<Shell>,
    pub selected: usize,
    next: usize,
}

impl Shells {
    pub fn active_mut(&mut self) -> Option<&mut Shell> {
        self.sessions.get_mut(self.selected)
    }

    pub fn start(&mut self, root: &Path, rows: u16, cols: u16) -> io::Result<()> {
        if self.sessions.len() >= MAX_SESSIONS {
            return Err(io::Error::other("End a session before starting another"));
        }
        let shell = Shell::start(self.next + 1, root, rows, cols)?;
        self.next += 1;
        self.selected = self.sessions.len();
        self.sessions.push(shell);
        Ok(())
    }

    pub fn remove(&mut self, index: usize) {
        self.sessions.remove(index);
        if index < self.selected {
            self.selected -= 1;
        }
        self.selected = self.selected.min(self.sessions.len().saturating_sub(1));
    }

    pub fn busy(&self) -> bool {
        self.sessions
            .iter()
            .any(|shell| shell.running() || shell.master.is_some())
    }

    pub fn live(&self) -> bool {
        self.sessions.iter().any(Shell::running)
    }
}

pub struct Shell {
    pub number: usize,
    pub status: Option<ExitStatus>,
    parser: vt100::Parser<Replies>,
    pub selection: Option<((u16, u16), (u16, u16))>,
    selecting: bool,
    master: Option<File>,
    child: Child,
}

impl Shell {
    fn start(number: usize, root: &Path, rows: u16, cols: u16) -> io::Result<Self> {
        let (master, slave) = open_pty()?;
        set_size(&master, rows, cols)?;
        let spawn = |program: &Path| -> io::Result<Child> {
            let mut command = Command::new(program);
            command
                .arg("-i")
                .current_dir(root)
                .env("TERM", "xterm-256color")
                .env_remove("LINES")
                .env_remove("COLUMNS")
                .env_remove("TMUX")
                .stdin(Stdio::from(slave.try_clone()?))
                .stdout(Stdio::from(slave.try_clone()?))
                .stderr(Stdio::from(slave.try_clone()?));
            // Only async-signal-safe libc calls run between fork and exec.
            unsafe {
                command.pre_exec(|| {
                    if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                        return Err(io::Error::last_os_error());
                    }
                    let mut mask: libc::sigset_t = std::mem::zeroed();
                    libc::sigemptyset(&mut mask);
                    if libc::sigprocmask(libc::SIG_SETMASK, &mask, std::ptr::null_mut()) < 0 {
                        return Err(io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
            command.spawn()
        };
        let default = Path::new("/bin/sh");
        let preferred = env::var_os("SHELL").filter(|shell| Path::new(shell).is_absolute());
        let child = match preferred
            .as_deref()
            .map(Path::new)
            .filter(|path| *path != default)
        {
            Some(path) => spawn(path).or_else(|_| spawn(default))?,
            None => spawn(default)?,
        };
        Ok(Self {
            number,
            status: None,
            parser: vt100::Parser::new_with_callbacks(
                nonzero(rows),
                nonzero(cols),
                SCROLLBACK,
                Replies::default(),
            ),
            selection: None,
            selecting: false,
            master: Some(master),
            child,
        })
    }

    pub fn screen(&self) -> &vt100::Screen {
        self.parser.screen()
    }

    pub fn running(&self) -> bool {
        self.status.is_none()
    }

    pub fn resize(&mut self, rows: u16, cols: u16) -> io::Result<()> {
        let size = (nonzero(rows), nonzero(cols));
        if self.screen().size() != size {
            if let Some(master) = &self.master {
                set_size(master, rows, cols)?;
            }
            self.parser.set_size(size.0, size.1);
            self.selection = None;
            self.selecting = false;
        }
        Ok(())
    }

    pub fn pump(&mut self) -> io::Result<bool> {
        let mut changed = false;
        let mut buffer = [0; CHUNK];
        if let Some(master) = &mut self.master {
            match master.read(&mut buffer) {
                Ok(0) => self.master = None,
                Ok(count) => {
                    self.parser.process(&buffer[..count]);
                    if self.parser.screen().scrollback() == 0 && !self.selecting {
                        self.selection = None;
                    }
                    changed = true;
                }
                Err(error)
                    if error.kind() == io::ErrorKind::WouldBlock
                        || error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) if error.raw_os_error() == Some(libc::EIO) => self.master = None,
                Err(error) => return Err(error),
            }
        }
        if self.status.is_none() {
            self.status = self.child.try_wait()?;
            changed |= self.status.is_some();
        }
        self.flush_input()?;
        Ok(changed)
    }

    fn flush_input(&mut self) -> io::Result<()> {
        let running = self.running();
        let input = &mut self.parser.callbacks_mut().input;
        let pending = running && !input.is_empty();
        if let Some(master) = self.master.as_mut().filter(|_| pending) {
            match master.write(input.as_slices().0) {
                Ok(count) => {
                    input.drain(..count);
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) || error.raw_os_error() == Some(libc::EIO) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn send(&mut self, fragments: &[&[u8]]) -> io::Result<()> {
        if !self.running() || self.master.is_none() {
            return Ok(());
        }
        let size: usize = fragments.iter().map(|bytes| bytes.len()).sum();
        let input = &mut self.parser.callbacks_mut().input;
        if size > MAX_INPUT - input.len() {
            return Err(io::Error::other("Terminal input queue is full"));
        }
        for bytes in fragments {
            input.extend(*bytes);
        }
        self.flush_input()
    }

    pub fn key(&mut self, event: KeyEvent) -> io::Result<()> {
        let input = key_bytes(event, self.parser.screen().application_cursor());
        if input.is_empty() {
            return Ok(());
        }
        self.parser.screen_mut().set_scrollback(0);
        self.selection = None;
        self.send(&[&input])
    }

    pub fn paste(&mut self, value: &str) -> io::Result<()> {
        self.parser.screen_mut().set_scrollback(0);
        self.selection = None;
        if self.parser.screen().bracketed_paste() {
            self.send(&[b"\x1b[200~", value.as_bytes(), b"\x1b[201~"])
        } else {
            self.send(&[value.as_bytes()])
        }
    }

    pub fn scroll_history(&mut self, offset: usize) {
        self.parser.screen_mut().set_scrollback(offset);
        self.selection = None;
        self.selecting = false;
    }

    pub fn mouse(&mut self, event: MouseEvent, x: u16, y: u16) -> io::Result<()> {
        let screen = self.parser.screen();
        let mode = screen.mouse_protocol_mode();
        if mode != vt100::MouseProtocolMode::None && self.running() && screen.scrollback() == 0 {
            if let Some(report) =
                mouse_bytes(event, x + 1, y + 1, mode, screen.mouse_protocol_encoding())
            {
                return self.send(&[&report]);
            }
        } else {
            let pos = (y, x);
            match event.kind {
                MouseEventKind::Down(MouseButton::Left) => {
                    self.selection = Some((pos, pos));
                    self.selecting = true;
                }
                MouseEventKind::Drag(MouseButton::Left) if self.selecting => {
                    if let Some((_, end)) = &mut self.selection {
                        *end = pos;
                    }
                }
                MouseEventKind::Up(MouseButton::Left) => self.selecting = false,
                MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                    let delta = if event.kind == MouseEventKind::ScrollUp {
                        3
                    } else {
                        -3
                    };
                    let offset = screen.scrollback().saturating_add_signed(delta);
                    self.scroll_history(offset);
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub fn selected_text(&self) -> Option<String> {
        let (start, end) = self.selection?;
        let ((start_y, start_x), (end_y, end_x)) = (start.min(end), start.max(end));
        if start == end {
            return None;
        }
        Some(
            self.parser
                .screen()
                .contents_between(start_y, start_x, end_y, end_x + 1),
        )
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        // Closing the master also hangs up the controlling terminal. Signal the
        // foreground process group explicitly while its identity is still available.
        let foreground = self
            .master
            .as_ref()
            .map_or(-1, |master| unsafe { libc::tcgetpgrp(master.as_raw_fd()) });
        let leader = self.child.id() as libc::pid_t;
        let signal = |number, leader_alive| {
            // A live direct child owns its PID until it has been reaped.
            if leader_alive {
                unsafe {
                    libc::kill(-leader, number);
                }
            }
            if foreground > 0 && foreground != leader {
                unsafe {
                    libc::kill(-foreground, number);
                }
            }
        };
        signal(libc::SIGHUP, self.status.is_none());
        self.master = None;
        if self.status.is_none() || foreground > 0 {
            signal(libc::SIGCONT, self.status.is_none());
            signal(libc::SIGTERM, self.status.is_none());
            let start = Instant::now();
            let mut forced = false;
            while start.elapsed() < Duration::from_millis(60) {
                if self.status.is_none() {
                    self.status = self.child.try_wait().ok().flatten();
                }
                let foreground_alive = foreground > 0
                    && foreground != leader
                    && unsafe { libc::kill(-foreground, 0) == 0 };
                if self.status.is_some() && !foreground_alive {
                    return;
                }
                if !forced && start.elapsed() >= Duration::from_millis(40) {
                    signal(libc::SIGKILL, self.status.is_none());
                    forced = true;
                }
                thread::sleep(Duration::from_millis(2));
            }
            if !forced {
                signal(libc::SIGKILL, self.status.is_none());
            }
        }
        if self.status.is_none() {
            // Reap asynchronously if the OS takes longer than the UI cleanup budget.
            let pid = leader;
            let _ = thread::Builder::new()
                .name("ferlie-shell-reap".into())
                .spawn(move || loop {
                    let result = unsafe { libc::waitpid(pid, std::ptr::null_mut(), 0) };
                    if result >= 0
                        || io::Error::last_os_error().kind() != io::ErrorKind::Interrupted
                    {
                        break;
                    }
                });
        }
    }
}

fn open_pty() -> io::Result<(File, File)> {
    let mut descriptor =
        unsafe { libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC) };
    // Some BSD-derived libcs, including macOS, accept only O_RDWR and O_NOCTTY.
    // There the flag is set afterwards. A process spawned by another thread in
    // between can briefly inherit the master, which only delays its hangup.
    if descriptor < 0 && io::Error::last_os_error().raw_os_error() == Some(libc::EINVAL) {
        descriptor = unsafe { libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY) };
        if descriptor >= 0
            && unsafe { libc::fcntl(descriptor, libc::F_SETFD, libc::FD_CLOEXEC) } < 0
        {
            let error = io::Error::last_os_error();
            unsafe { libc::close(descriptor) };
            return Err(error);
        }
    }
    if descriptor < 0 {
        return Err(io::Error::last_os_error());
    }
    let master = unsafe { File::from_raw_fd(descriptor) };
    if unsafe { libc::grantpt(descriptor) < 0 || libc::unlockpt(descriptor) < 0 } {
        return Err(io::Error::last_os_error());
    }
    // Only the UI thread opens guest PTYs. Copy ptsname's static buffer before reuse.
    let name = unsafe { libc::ptsname(descriptor) };
    if name.is_null() {
        return Err(io::Error::last_os_error());
    }
    let name = unsafe { CStr::from_ptr(name) }.to_owned();
    use std::{ffi::OsStr, fs::OpenOptions, os::unix::fs::OpenOptionsExt};
    let slave = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOCTTY)
        .open(OsStr::from_bytes(name.to_bytes()))?;
    let flags = unsafe { libc::fcntl(descriptor, libc::F_GETFL) };
    if flags < 0 || unsafe { libc::fcntl(descriptor, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok((master, slave))
}

fn set_size(master: &File, rows: u16, columns: u16) -> io::Result<()> {
    let size = libc::winsize {
        ws_row: rows,
        ws_col: columns,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    if unsafe { libc::ioctl(master.as_raw_fd(), libc::TIOCSWINSZ, &size) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn nonzero(value: u16) -> NonZeroU16 {
    NonZeroU16::new(value).unwrap_or(NonZeroU16::MIN)
}

#[derive(Default)]
struct Replies {
    input: VecDeque<u8>,
}

impl vt100::Callbacks for Replies {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        prefix: Option<u8>,
        intermediate: Option<u8>,
        params: &[&[u16]],
        action: char,
    ) {
        if intermediate.is_some() || self.input.len() > MAX_INPUT - 32 {
            return;
        }
        let value = params
            .first()
            .and_then(|param| param.first())
            .copied()
            .unwrap_or(0);
        match (action, prefix, value) {
            ('c', None, 0) => self.input.extend(b"\x1b[?1;2c"),
            ('c', Some(b'>'), 0) => self.input.extend(b"\x1b[>0;0;0c"),
            ('n', None, 5) => self.input.extend(b"\x1b[0n"),
            ('n', None | Some(b'?'), 6) => {
                let (row, column) = screen.cursor_position();
                let prefix = if prefix.is_some() { "?" } else { "" };
                self.input
                    .extend(format!("\x1b[{prefix}{};{}R", row + 1, column + 1).bytes());
            }
            _ => {}
        }
    }
}

fn key_bytes(event: KeyEvent, application: bool) -> Vec<u8> {
    let ctrl = event.modifiers.contains(KeyModifiers::CONTROL);
    let shift = event.modifiers.contains(KeyModifiers::SHIFT);
    let alt = event.modifiers.contains(KeyModifiers::ALT);
    let modifier = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(ctrl);
    let arrow = match event.code {
        KeyCode::Up => Some('A'),
        KeyCode::Down => Some('B'),
        KeyCode::Right => Some('C'),
        KeyCode::Left => Some('D'),
        KeyCode::Home => Some('H'),
        KeyCode::End => Some('F'),
        KeyCode::F(number @ 1..=4) => Some(char::from(b'P' + number - 1)),
        _ => None,
    };
    if let Some(code) = arrow {
        if modifier > 1 {
            return format!("\x1b[1;{modifier}{code}").into_bytes();
        }
        let prefix = if application || matches!(event.code, KeyCode::F(_)) {
            'O'
        } else {
            '['
        };
        return format!("\x1b{prefix}{code}").into_bytes();
    }
    let tilde = match event.code {
        KeyCode::Insert => Some(2),
        KeyCode::Delete => Some(3),
        KeyCode::PageUp => Some(5),
        KeyCode::PageDown => Some(6),
        KeyCode::F(number @ 5..=12) => {
            Some([15, 17, 18, 19, 20, 21, 23, 24][usize::from(number - 5)])
        }
        _ => None,
    };
    if let Some(number) = tilde {
        return if modifier > 1 {
            format!("\x1b[{number};{modifier}~").into_bytes()
        } else {
            format!("\x1b[{number}~").into_bytes()
        };
    }
    let mut bytes = Vec::new();
    if alt {
        bytes.push(27);
    }
    match event.code {
        KeyCode::Char(ch) if ctrl && ch.is_ascii() => match ch.to_ascii_uppercase() {
            ch @ '@'..='_' => bytes.push(ch as u8 & 31),
            ' ' | '2' => bytes.push(0),
            '?' | '8' => bytes.push(127),
            _ => {}
        },
        KeyCode::Char(ch) => bytes.extend(ch.encode_utf8(&mut [0; 4]).as_bytes()),
        KeyCode::Enter => bytes.push(b'\r'),
        KeyCode::Tab if !shift => bytes.push(b'\t'),
        KeyCode::Tab | KeyCode::BackTab => bytes.extend(b"\x1b[Z"),
        KeyCode::Backspace => bytes.push(if ctrl { 8 } else { 127 }),
        KeyCode::Esc => bytes.push(27),
        _ => return Vec::new(),
    }
    bytes
}

fn mouse_bytes(
    event: MouseEvent,
    x: u16,
    y: u16,
    mode: vt100::MouseProtocolMode,
    encoding: vt100::MouseProtocolEncoding,
) -> Option<Vec<u8>> {
    use vt100::{MouseProtocolEncoding as Encoding, MouseProtocolMode as Mode};
    let button = |button| match button {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
    };
    let release = matches!(event.kind, MouseEventKind::Up(_));
    let code = match event.kind {
        MouseEventKind::Down(which) => button(which),
        _ if mode == Mode::Press => return None,
        MouseEventKind::Up(which) if encoding == Encoding::Sgr => button(which),
        MouseEventKind::Up(_) => 3,
        MouseEventKind::Drag(which) if matches!(mode, Mode::ButtonMotion | Mode::AnyMotion) => {
            32 + button(which)
        }
        MouseEventKind::Moved if mode == Mode::AnyMotion => 35,
        MouseEventKind::ScrollUp => 64,
        MouseEventKind::ScrollDown => 65,
        MouseEventKind::ScrollLeft => 66,
        MouseEventKind::ScrollRight => 67,
        _ => return None,
    } + 4 * u8::from(event.modifiers.contains(KeyModifiers::SHIFT))
        + 8 * u8::from(event.modifiers.contains(KeyModifiers::ALT))
        + 16 * u8::from(event.modifiers.contains(KeyModifiers::CONTROL));
    match encoding {
        Encoding::Sgr => {
            let end = if release { 'm' } else { 'M' };
            Some(format!("\x1b[<{code};{x};{y}{end}").into_bytes())
        }
        Encoding::Default if x > 223 || y > 223 => None,
        Encoding::Default => Some(vec![27, b'[', b'M', code + 32, x as u8 + 32, y as u8 + 32]),
        Encoding::Utf8 => {
            let x = char::from_u32(u32::from(x) + 32)?;
            let y = char::from_u32(u32::from(y) + 32)?;
            Some(format!("\x1b[M{}{x}{y}", char::from(code + 32)).into_bytes())
        }
    }
}
