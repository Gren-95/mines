//! mines: minesweeper for the terminal, played with the mouse or the keys.
//! Click a tile to open it and right-click to flag it, or move with the
//! arrows and use Space and F. The best time for each size is kept in
//! $XDG_STATE_HOME/mines/best.

mod board;
mod draw;
mod input;
mod term;

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use board::{Board, Level, State};
use draw::{Layout, Scene, Target};
use input::{Click, Input};
use term::Terminal;

/// How often the clock is redrawn when nothing happens.
const TICK: Duration = Duration::from_millis(250);
/// How often the terminal's size is checked.
const SIZE_CHECK: Duration = Duration::from_millis(500);

/// The best time for each size, in seconds.
type Best = [Option<u64>; 3];

fn best_file() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
    Some(state.join("mines").join("best"))
}

/// The best times, from lines like `easy 42`.
fn load_best() -> Best {
    let mut best = [None; 3];
    let text = best_file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .unwrap_or_default();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let level = parts.next().and_then(Level::from_name);
        let seconds = parts.next().and_then(|s| s.parse::<u64>().ok());
        if let (Some(level), Some(seconds)) = (level, seconds) {
            best[level as usize] = Some(seconds);
        }
    }
    best
}

fn save_best(best: &Best) {
    let text: String = Level::ALL
        .iter()
        .zip(best)
        .filter_map(|(level, seconds)| seconds.map(|s| format!("{} {s}\n", level.name())))
        .collect();
    if let Some(file) = best_file() {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(file, text);
    }
}

/// A game in progress: the board, the cursor and the clock.
struct Session {
    board: Board,
    level: Level,
    cursor: (usize, usize),
    started: Option<Instant>,
    took: Option<u64>,
    best: Best,
    new_best: bool,
    seed: u64,
}

impl Session {
    fn new(level: Level, best: Best, seed: u64) -> Session {
        let board = Board::new(level, seed);
        Session {
            cursor: (board.rows / 2, board.cols / 2),
            board,
            level,
            started: None,
            took: None,
            best,
            new_best: false,
            seed,
        }
    }

    fn restart(&mut self, level: Level) {
        let seed = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *self = Session::new(level, self.best, seed);
    }

    fn seconds(&self) -> u64 {
        self.took
            .unwrap_or_else(|| self.started.map_or(0, |s| s.elapsed().as_secs()))
    }

    fn open(&mut self, row: usize, col: usize) {
        self.board.open(row, col);
        if self.started.is_none() && self.board.state != State::Fresh {
            self.started = Some(Instant::now());
        }
        if self.board.is_over() && self.took.is_none() {
            let took = self.seconds();
            self.took = Some(took);
            let best = &mut self.best[self.level as usize];
            if self.board.state == State::Won && best.is_none_or(|b| took < b) {
                *best = Some(took);
                self.new_best = true;
                save_best(&self.best);
            }
        }
    }

    /// Act on one input; false to quit.
    fn handle(&mut self, input: Input, cols: usize, rows: usize) -> bool {
        let (row, col) = self.cursor;
        match input {
            Input::Quit => return false,
            Input::Move(down, right) => {
                self.cursor = (
                    row.saturating_add_signed(down).min(self.board.rows - 1),
                    col.saturating_add_signed(right).min(self.board.cols - 1),
                );
            }
            Input::Open => self.open(row, col),
            Input::Flag => self.board.toggle_flag(row, col),
            Input::New => self.restart(self.level),
            Input::Level(level) => self.restart(level),
            Input::Mouse { x, y, click } => match Layout::new(&self.board, cols, rows).and_then(|l| l.hit(x, y)) {
                Some(Target::Tile(row, col)) => {
                    self.cursor = (row, col);
                    match click {
                        Click::Open => self.open(row, col),
                        Click::Flag => self.board.toggle_flag(row, col),
                        Click::Hover => {}
                    }
                }
                Some(Target::Level(level)) if click == Click::Open => self.restart(level),
                _ => {}
            },
        }
        true
    }

    fn scene(&self) -> Scene<'_> {
        Scene {
            board: &self.board,
            level: self.level,
            cursor: self.cursor,
            seconds: self.seconds(),
            best: self.best[self.level as usize],
            new_best: self.new_best,
        }
    }
}

fn play(level: Level) -> io::Result<()> {
    let terminal = Terminal::enter()?;
    let inputs = term::input_reader();
    let (mut cols, mut rows) = Terminal::size();
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64);
    let mut session = Session::new(level, load_best(), seed);
    let mut sized = Instant::now();
    let mut out = io::stdout();
    'play: loop {
        write!(out, "{}", draw::frame(&session.scene(), cols, rows))?;
        out.flush()?;
        let first = match inputs.recv_timeout(TICK) {
            Ok(input) => Some(input),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        for input in first.into_iter().chain(inputs.try_iter()) {
            if !session.handle(input, cols, rows) {
                break 'play;
            }
        }
        if sized.elapsed() >= SIZE_CHECK {
            sized = Instant::now();
            let size = Terminal::size();
            if size != (cols, rows) {
                (cols, rows) = size;
                write!(out, "\x1b[2J")?;
            }
        }
    }
    drop(terminal);
    Ok(())
}

const HELP: &str = "mines: minesweeper for the terminal.

usage: mines [easy|medium|hard]

Click a tile to open it, right-click to flag it; click a size on top for a
new board. Or: arrows, HJKL or WASD move; Space or Enter opens; F flags;
R starts again; 1, 2 and 3 pick the size; Q, Esc or Ctrl+C quits.
Opening a number whose mines are all flagged opens the tiles around it.
The best times are kept in $XDG_STATE_HOME/mines/best.";

fn main() -> ExitCode {
    let mut level = Level::Easy;
    for arg in std::env::args().skip(1) {
        if arg == "-h" || arg == "--help" {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        let Some(chosen) = Level::from_name(&arg) else {
            eprintln!("mines: unknown size {arg:?}: use easy, medium or hard");
            return ExitCode::from(2);
        };
        level = chosen;
    }
    match play(level) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("mines: {e}");
            ExitCode::FAILURE
        }
    }
}
