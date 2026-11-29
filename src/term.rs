//! The terminal, with no crates: `stty` turns off line buffering and echo
//! (and Ctrl+C's signal, so it arrives as a key and the terminal is always
//! put back), escape codes switch to the alternate screen, hide the cursor
//! and turn on mouse reports, and a thread reads the input.

use std::io::{self, Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};

use crate::input::{self, Input};

/// Mouse reports for presses and every move (1003), in the SGR form (1006).
const MOUSE_ON: &str = "\x1b[?1000h\x1b[?1003h\x1b[?1006h";
const MOUSE_OFF: &str = "\x1b[?1006l\x1b[?1003l\x1b[?1000l";

/// The terminal in game mode; dropping it puts the terminal back, also when
/// the game panics.
pub struct Terminal {
    saved: String,
}

fn stty(args: &[&str]) -> io::Result<String> {
    let out = Command::new("stty")
        .args(args)
        .stdin(Stdio::inherit())
        .stderr(Stdio::null())
        .output()?;
    if !out.status.success() {
        return Err(io::Error::other("stty failed: is this a terminal?"));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

impl Terminal {
    pub fn enter() -> io::Result<Terminal> {
        let saved = stty(&["-g"])?;
        stty(&["-echo", "-icanon", "-isig", "min", "1", "time", "0"])?;
        // Alternate screen, cursor hidden, screen cleared, mouse on.
        print!("\x1b[?1049h\x1b[?25l\x1b[2J{MOUSE_ON}");
        io::stdout().flush()?;
        Ok(Terminal { saved })
    }

    /// Columns and rows, from `stty size` (80 × 24 when it cannot say).
    pub fn size() -> (usize, usize) {
        stty(&["size"])
            .ok()
            .and_then(|s| {
                let mut parts = s.split_whitespace().map(|p| p.parse::<usize>().ok());
                let rows = parts.next()??;
                let cols = parts.next()??;
                Some((cols, rows))
            })
            .unwrap_or((80, 24))
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        print!("{MOUSE_OFF}\x1b[0m\x1b[?25h\x1b[?1049l");
        let _ = io::stdout().flush();
        let _ = stty(&[&self.saved]);
    }
}

/// The input, read and parsed on its own thread.
pub fn input_reader() -> Receiver<Input> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = [0u8; 1024];
        let mut pending = Vec::new();
        let mut stdin = io::stdin();
        while let Ok(n) = stdin.read(&mut buf) {
            if n == 0 {
                break;
            }
            pending.extend_from_slice(&buf[..n]);
            for input in input::parse(&mut pending) {
                if tx.send(input).is_err() {
                    return;
                }
            }
        }
    });
    rx
}
