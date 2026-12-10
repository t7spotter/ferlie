use arboard::Clipboard as Native;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::io::{self, Write};

#[derive(Default)]
pub struct Clipboard {
    internal: Option<String>,
    native: Option<Native>,
    prefer_internal: bool,
}

impl Clipboard {
    fn native(&mut self) -> Option<&mut Native> {
        if std::env::var_os("SSH_CONNECTION").is_some() || std::env::var_os("SSH_TTY").is_some() {
            return None;
        }
        if self.native.is_none() {
            self.native = Native::new().ok();
        }
        self.native.as_mut()
    }

    pub fn copy(&mut self, value: String, osc52: bool) -> &'static str {
        let copied = self
            .native()
            .is_some_and(|native| native.set_text(value.clone()).is_ok());
        let transported = if !copied && osc52 && value.len() <= 74_994 {
            let encoded = STANDARD.encode(value.as_bytes());
            let mut out = io::stdout().lock();
            write!(out, "\x1b]52;c;{encoded}\x07")
                .and_then(|()| out.flush())
                .is_ok()
        } else {
            false
        };
        self.internal = Some(value);
        self.prefer_internal = !copied;
        if copied {
            "System clipboard"
        } else if transported {
            "Editor clipboard · terminal copy requested"
        } else if osc52 && self.internal.as_ref().is_some_and(|s| s.len() > 74_994) {
            "Editor clipboard · selection too large for terminal copy"
        } else {
            "Editor clipboard"
        }
    }

    pub fn paste(&mut self) -> Option<(String, &'static str)> {
        if !self.prefer_internal {
            if let Some(value) = self.native().and_then(|native| native.get_text().ok()) {
                return Some((value, "System clipboard"));
            }
        }
        self.internal
            .clone()
            .map(|value| (value, "Editor clipboard"))
    }
}
