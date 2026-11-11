//! System clipboard access with an in-process fallback and OSC 52 for terminals/SSH.

use std::io::Write;

pub struct Clipboard {
    system: Option<arboard::Clipboard>,
    fallback: String,
    /// Emit OSC 52 so remote or sandboxed sessions can still reach the local clipboard.
    osc52: bool,
}

impl Clipboard {
    pub fn new() -> Clipboard {
        let remote =
            std::env::var_os("SSH_CONNECTION").is_some() || std::env::var_os("SSH_TTY").is_some();
        Clipboard {
            system: arboard::Clipboard::new().ok(),
            fallback: String::new(),
            osc52: remote,
        }
    }

    /// An in-memory clipboard only; used by tests so they never touch the user's clipboard.
    #[cfg(test)]
    pub fn memory_only() -> Clipboard {
        Clipboard {
            system: None,
            fallback: String::new(),
            osc52: false,
        }
    }

    pub fn set(&mut self, text: &str) {
        self.fallback = text.to_owned();
        let stored = self
            .system
            .as_mut()
            .is_some_and(|c| c.set_text(text.to_owned()).is_ok());
        if self.osc52 || (!stored && self.system.is_none()) {
            write_osc52(text);
        }
    }

    pub fn get(&mut self) -> String {
        match self.system.as_mut().and_then(|c| c.get_text().ok()) {
            Some(t) => {
                self.fallback = t.clone();
                t
            }
            None => self.fallback.clone(),
        }
    }
}

fn write_osc52(text: &str) {
    // Large payloads are rejected by many terminals.
    if text.len() > 100_000 {
        return;
    }
    let payload = base64(text.as_bytes());
    let mut out = std::io::stdout();
    // tmux needs a DCS wrapper or OSC 52 never reaches the outer terminal.
    if std::env::var_os("TMUX").is_some() {
        let _ = write!(out, "\x1bPtmux;\x1b\x1b]52;c;{payload}\x07\x1b\\");
    } else {
        let _ = write!(out, "\x1b]52;c;{payload}\x07");
    }
    let _ = out.flush();
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |a, (i, &b)| a | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_reference() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn memory_clipboard_roundtrips() {
        let mut c = Clipboard::memory_only();
        c.set("héllo\nwörld");
        assert_eq!(c.get(), "héllo\nwörld");
    }
}
