//! What the bytes from the terminal mean: keys, and mouse reports in the
//! SGR form (`ESC [ < button ; x ; y M`), which the terminal sends once
//! `term` turns mouse tracking on.

use crate::board::Level;

/// What a mouse report does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    /// The left or middle button.
    Open,
    /// The right button.
    Flag,
    /// The pointer moved.
    Hover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// Move the cursor by rows and columns.
    Move(isize, isize),
    Open,
    Flag,
    New,
    Level(Level),
    Quit,
    /// The mouse, at a cell counted from 0.
    Mouse {
        x: usize,
        y: usize,
        click: Click,
    },
}

const ESC: u8 = 0x1b;
/// A mouse report longer than this is garbage, not one still arriving.
const LONGEST_REPORT: usize = 32;

/// The inputs in `pending`, which keeps an unfinished escape sequence for
/// the next read.
pub fn parse(pending: &mut Vec<u8>) -> Vec<Input> {
    let bytes = pending.as_slice();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != ESC {
            out.extend(key(bytes[i]));
            i += 1;
            continue;
        }
        match escape(&bytes[i..]) {
            Some((len, input)) => {
                out.extend(input);
                i += len;
            }
            None => break,
        }
    }
    pending.drain(..i);
    out
}

/// Space, Enter or O opens; F, X or M flags; arrows, HJKL or WASD move;
/// R or N starts a new board; 1, 2 and 3 pick the size; Q or Ctrl+C quits.
fn key(byte: u8) -> Option<Input> {
    Some(match byte {
        b'q' | b'Q' | 3 => Input::Quit,
        b'h' | b'a' => Input::Move(0, -1),
        b'l' | b'd' => Input::Move(0, 1),
        b'k' | b'w' => Input::Move(-1, 0),
        b'j' | b's' => Input::Move(1, 0),
        b' ' | b'\r' | b'\n' | b'o' => Input::Open,
        b'f' | b'x' | b'm' => Input::Flag,
        b'r' | b'n' => Input::New,
        b'1' => Input::Level(Level::Easy),
        b'2' => Input::Level(Level::Medium),
        b'3' => Input::Level(Level::Hard),
        _ => return None,
    })
}

/// An escape sequence at the start of `seq`: its length and meaning, or
/// `None` while it has not all arrived.
fn escape(seq: &[u8]) -> Option<(usize, Option<Input>)> {
    match seq.get(1) {
        // Esc on its own quits; Esc before another key is Alt, ignored.
        None => return Some((1, Some(Input::Quit))),
        Some(b'[') => {}
        Some(_) => return Some((1, None)),
    }
    let &kind = seq.get(2)?;
    if kind == b'<' {
        let Some(end) = seq.iter().position(|&b| b == b'M' || b == b'm') else {
            return (seq.len() > LONGEST_REPORT).then_some((seq.len(), None));
        };
        return Some((end + 1, mouse(&seq[3..end], seq[end] == b'M')));
    }
    // Arrows (also with Shift or Ctrl); any other sequence is skipped whole.
    let end = 2 + seq[2..].iter().position(|b| (0x40..=0x7e).contains(b))?;
    let input = match seq[end] {
        b'A' => Some(Input::Move(-1, 0)),
        b'B' => Some(Input::Move(1, 0)),
        b'C' => Some(Input::Move(0, 1)),
        b'D' => Some(Input::Move(0, -1)),
        _ => None,
    };
    Some((end + 1, input))
}

/// A mouse report's `button;x;y`: presses and moves count, releases and
/// the wheel do not.
fn mouse(params: &[u8], press: bool) -> Option<Input> {
    let text = std::str::from_utf8(params).ok()?;
    let mut parts = text.split(';').map(|p| p.parse::<usize>().ok());
    let (code, x, y) = (parts.next()??, parts.next()??, parts.next()??);
    if !press || code & 64 != 0 || x == 0 || y == 0 {
        return None;
    }
    let click = if code & 32 != 0 {
        Click::Hover
    } else {
        match code & 3 {
            0 | 1 => Click::Open,
            2 => Click::Flag,
            _ => return None,
        }
    };
    Some(Input::Mouse {
        x: x - 1,
        y: y - 1,
        click,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(bytes: &[u8]) -> Vec<Input> {
        parse(&mut bytes.to_vec())
    }

    #[test]
    fn reads_keys() {
        assert_eq!(
            read(b" fr2q"),
            [
                Input::Open,
                Input::Flag,
                Input::New,
                Input::Level(Level::Medium),
                Input::Quit
            ]
        );
        assert_eq!(
            read(b"\x1b[A\x1b[D\x1b[1;5C"),
            [Input::Move(-1, 0), Input::Move(0, -1), Input::Move(0, 1)]
        );
        assert_eq!(read(&[3]), [Input::Quit]);
        assert_eq!(read(b"\x1b"), [Input::Quit]);
        assert_eq!(read(b"\x1bx"), [Input::Flag], "Alt+X is just X");
        assert_eq!(read(b"\x1b[3~z"), []);
    }

    #[test]
    fn reads_mouse_clicks_and_moves() {
        let at = |x, y, click| Input::Mouse { x, y, click };
        assert_eq!(read(b"\x1b[<0;10;5M"), [at(9, 4, Click::Open)]);
        assert_eq!(read(b"\x1b[<2;1;1M"), [at(0, 0, Click::Flag)]);
        assert_eq!(read(b"\x1b[<35;3;4M"), [at(2, 3, Click::Hover)]);
        assert_eq!(read(b"\x1b[<0;10;5m\x1b[<64;1;1M"), [], "releases and the wheel");
    }

    #[test]
    fn keeps_a_report_split_across_reads() {
        let mut pending = b"f\x1b[<0;12".to_vec();
        assert_eq!(parse(&mut pending), [Input::Flag]);
        assert_eq!(pending, b"\x1b[<0;12");
        pending.extend(b";3M");
        assert_eq!(
            parse(&mut pending),
            [Input::Mouse {
                x: 11,
                y: 2,
                click: Click::Open
            }]
        );
        assert!(pending.is_empty());
    }
}
