//! One frame: the sizes and counters on top, the board in a frame, a line of
//! help or the result below, all in the middle of the terminal. `Layout`
//! says where each part is, so a mouse click finds its tile or button.

use crate::board::{Board, Level, Shown, State};

/// The dots' colours: text, muted text, the orange accent and a red.
const TEXT: &str = "\x1b[38;2;250;250;249m";
const MUTED: &str = "\x1b[38;2;120;113;108m";
const DARK: &str = "\x1b[38;2;28;25;23m";
const ACCENT: &str = "\x1b[38;2;255;122;26m";
const BOOM: &str = "\x1b[38;2;248;113;113m";
const ACCENT_BG: &str = "\x1b[48;2;255;122;26m";
const BOOM_BG: &str = "\x1b[48;2;220;38;38m";
/// Shut tiles, in a checkerboard of two greys so each one shows.
const TILE_BG: [&str; 2] = ["\x1b[48;2;68;64;60m", "\x1b[48;2;82;78;73m"];
/// The numbers 1 to 8.
const NUMBERS: [&str; 8] = [
    "\x1b[38;2;96;165;250m",
    "\x1b[38;2;74;222;128m",
    "\x1b[38;2;248;113;113m",
    "\x1b[38;2;167;139;250m",
    "\x1b[38;2;251;191;36m",
    "\x1b[38;2;34;211;238m",
    "\x1b[38;2;244;114;182m",
    "\x1b[38;2;214;211;209m",
];
const RESET: &str = "\x1b[0m";

const HELP: &str = "click or space opens · right-click or f flags · arrows move · r new · q quits";
/// The narrowest the top line fits in.
const TOP_WIDTH: usize = 40;

/// A cell on screen: its character, foreground and background.
type Cell = (char, &'static str, &'static str);
const BLANK: Cell = (' ', "", "");

/// What the frame shows.
pub struct Scene<'a> {
    pub board: &'a Board,
    pub level: Level,
    pub cursor: (usize, usize),
    pub seconds: u64,
    pub best: Option<u64>,
    pub new_best: bool,
}

/// What a mouse click lands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Tile(usize, usize),
    Level(Level),
}

/// Where everything goes on a terminal of a given size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// The top line's row, and the left column and width of it all.
    top: usize,
    left: usize,
    width: usize,
    /// The frame's left column, and how many columns each tile takes.
    board_left: usize,
    tile_width: usize,
    rows: usize,
    cols: usize,
}

impl Layout {
    /// Columns and rows the board needs at least.
    pub fn needs(board: &Board) -> (usize, usize) {
        ((board.cols * 2 + 2).max(TOP_WIDTH), board.rows + 4)
    }

    /// The layout, or `None` when the terminal is too small.
    pub fn new(board: &Board, cols: usize, rows: usize) -> Option<Layout> {
        let (least, height) = Layout::needs(board);
        if least > cols || height > rows {
            return None;
        }
        // Three columns a tile looks square; two when three do not fit.
        let tile_width = if board.cols * 3 + 2 <= cols { 3 } else { 2 };
        let frame = board.cols * tile_width + 2;
        let width = frame.max(TOP_WIDTH);
        let left = (cols - width) / 2;
        Some(Layout {
            top: (rows - height) / 2,
            left,
            width,
            board_left: left + (width - frame) / 2,
            tile_width,
            rows: board.rows,
            cols: board.cols,
        })
    }

    /// The screen row and first column of a tile.
    fn tile_start(&self, row: usize, col: usize) -> (usize, usize) {
        (self.top + 2 + row, self.board_left + 1 + col * self.tile_width)
    }

    /// The size buttons on the top line: each one's size, column and label.
    fn buttons(&self) -> impl Iterator<Item = (Level, usize, String)> {
        let mut x = self.left;
        Level::ALL.into_iter().map(move |level| {
            let label = format!(" {} ", level.name());
            let start = x;
            x += label.len() + 1;
            (level, start, label)
        })
    }

    pub fn hit(&self, x: usize, y: usize) -> Option<Target> {
        if y == self.top {
            return self
                .buttons()
                .find(|(_, start, label)| (*start..start + label.len()).contains(&x))
                .map(|(level, ..)| Target::Level(level));
        }
        let (row0, col0) = self.tile_start(0, 0);
        if y < row0 || x < col0 {
            return None;
        }
        let (row, col) = (y - row0, (x - col0) / self.tile_width);
        (row < self.rows && col < self.cols).then_some(Target::Tile(row, col))
    }
}

/// The frame for a terminal `cols` × `rows`.
pub fn frame(scene: &Scene, cols: usize, rows: usize) -> String {
    let mut grid = vec![vec![BLANK; cols]; rows];
    match Layout::new(scene.board, cols, rows) {
        Some(layout) => draw_game(&mut grid, scene, &layout, cols),
        None => {
            let (w, h) = Layout::needs(scene.board);
            let text = format!("make the terminal at least {w}×{h}");
            put_text(
                &mut grid,
                rows / 2,
                cols.saturating_sub(text.chars().count()) / 2,
                &text,
                TEXT,
            );
        }
    }
    render(&grid)
}

fn draw_game(grid: &mut [Vec<Cell>], scene: &Scene, layout: &Layout, cols: usize) {
    let board = scene.board;
    // The top line: the sizes, the one played lit; mines left and the time.
    for (level, start, label) in layout.buttons() {
        let (fg, bg) = if level == scene.level {
            (DARK, ACCENT_BG)
        } else {
            (MUTED, "")
        };
        for (i, ch) in label.chars().enumerate() {
            put(grid, layout.top, start + i, (ch, fg, bg));
        }
    }
    let counters = format!("⚑ {:>3}   {}", board.mines_left(), clock(scene.seconds));
    let right = layout.left + layout.width - counters.chars().count();
    put_text(grid, layout.top, right, &counters, TEXT);

    // The frame.
    let inner = layout.cols * layout.tile_width;
    let (top, bottom) = (layout.top + 1, layout.top + 2 + layout.rows);
    let line = "─".repeat(inner);
    put_text(grid, top, layout.board_left, &format!("╭{line}╮"), MUTED);
    put_text(grid, bottom, layout.board_left, &format!("╰{line}╯"), MUTED);
    for row in top + 1..bottom {
        put_text(grid, row, layout.board_left, "│", MUTED);
        put_text(grid, row, layout.board_left + 1 + inner, "│", MUTED);
    }

    // The tiles; the cursor lights one while the game is on.
    for row in 0..layout.rows {
        for col in 0..layout.cols {
            let (glyph, mut fg, mut bg) = tile_look(board, row, col);
            if (row, col) == scene.cursor && !board.is_over() {
                (fg, bg) = (DARK, ACCENT_BG);
            }
            let (y, x) = layout.tile_start(row, col);
            for i in 0..layout.tile_width {
                let ch = if i == (layout.tile_width - 1) / 2 { glyph } else { ' ' };
                put(grid, y, x + i, (ch, fg, bg));
            }
        }
    }

    // Below: the help while playing, the result after.
    let took = clock(scene.seconds);
    let (text, colour) = match board.state {
        State::Won if scene.new_best => (format!("cleared in {took} · a new best · r for another"), ACCENT),
        State::Won => {
            let best = scene.best.map_or(took.clone(), clock);
            (format!("cleared in {took} · best {best} · r for another"), TEXT)
        }
        State::Lost(..) => ("boom · r or a size above for a new board".to_string(), BOOM),
        _ => (HELP.to_string(), MUTED),
    };
    put_text(
        grid,
        bottom + 1,
        cols.saturating_sub(text.chars().count()) / 2,
        &text,
        colour,
    );
}

/// How a tile looks: shut tiles are raised grey, opened ones show their
/// number, and after a loss the mines and the wrong flags show.
fn tile_look(board: &Board, row: usize, col: usize) -> Cell {
    let tile = board.tile(row, col);
    let raised = TILE_BG[(row + col) % 2];
    let lost = matches!(board.state, State::Lost(..));
    match tile.shown {
        _ if board.state == State::Lost(row, col) => ('✱', TEXT, BOOM_BG),
        Shown::Hidden if lost && tile.mine => ('✱', TEXT, raised),
        Shown::Flagged if lost && !tile.mine => ('✗', BOOM, raised),
        Shown::Flagged => ('⚑', ACCENT, raised),
        Shown::Hidden => (' ', TEXT, raised),
        Shown::Open if tile.near == 0 => BLANK,
        Shown::Open => (char::from(b'0' + tile.near), NUMBERS[usize::from(tile.near) - 1], ""),
    }
}

fn clock(seconds: u64) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

fn put(grid: &mut [Vec<Cell>], row: usize, col: usize, cell: Cell) {
    if let Some(slot) = grid.get_mut(row).and_then(|line| line.get_mut(col)) {
        *slot = cell;
    }
}

fn put_text(grid: &mut [Vec<Cell>], row: usize, col: usize, text: &str, fg: &'static str) {
    for (i, ch) in text.chars().enumerate() {
        put(grid, row, col + i, (ch, fg, ""));
    }
}

/// One string: move home, then each row, changing colours only where needed.
fn render(grid: &[Vec<Cell>]) -> String {
    let mut out = String::with_capacity(grid.len() * grid.first().map_or(0, Vec::len) * 4);
    out.push_str("\x1b[H");
    for (r, row) in grid.iter().enumerate() {
        let mut look = ("", "");
        out.push_str(RESET);
        for &(ch, fg, bg) in row {
            if (fg, bg) != look {
                out.push_str(RESET);
                out.push_str(fg);
                out.push_str(bg);
                look = (fg, bg);
            }
            out.push(ch);
        }
        out.push_str(RESET);
        if r + 1 < grid.len() {
            out.push_str("\r\n");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(frame: &str) -> Vec<String> {
        // Without the escape codes: one string per row.
        let mut text = String::new();
        let mut skip = false;
        for ch in frame.chars() {
            match (skip, ch) {
                (false, '\x1b') => skip = true,
                (true, c) if c.is_ascii_alphabetic() => skip = false,
                (true, _) => {}
                (false, c) => text.push(c),
            }
        }
        text.split("\r\n").map(str::to_string).collect()
    }

    fn scene(board: &Board) -> Scene<'_> {
        Scene {
            board,
            level: Level::Easy,
            cursor: (0, 0),
            seconds: 75,
            best: None,
            new_best: false,
        }
    }

    #[test]
    fn clicks_find_their_tile_or_size() {
        let board = Board::new(Level::Easy, 1);
        let layout = Layout::new(&board, 80, 24).unwrap();
        assert_eq!(layout.tile_width, 3);
        let (y, x) = layout.tile_start(2, 3);
        assert_eq!(layout.hit(x, y), Some(Target::Tile(2, 3)));
        assert_eq!(layout.hit(x + 2, y), Some(Target::Tile(2, 3)));
        assert_eq!(layout.hit(x + 3, y), Some(Target::Tile(2, 4)));
        assert_eq!(layout.hit(layout.board_left, y), None, "the frame");
        let (_, start, _) = layout.buttons().nth(1).unwrap();
        assert_eq!(layout.hit(start + 2, layout.top), Some(Target::Level(Level::Medium)));
    }

    #[test]
    fn a_narrow_terminal_gets_narrower_tiles_or_a_note() {
        let board = Board::new(Level::Hard, 1);
        assert_eq!(Layout::new(&board, 80, 24).unwrap().tile_width, 2);
        assert_eq!(Layout::new(&board, 100, 24).unwrap().tile_width, 3);
        let rows = plain(&frame(&scene(&board), 40, 10));
        assert!(rows.iter().any(|r| r.contains("make the terminal at least 62×20")));
    }

    #[test]
    fn draws_the_sizes_counters_frame_and_flags() {
        let mut board = Board::new(Level::Easy, 1);
        board.toggle_flag(4, 4);
        let rows = plain(&frame(&scene(&board), 80, 24));
        assert_eq!(rows.len(), 24);
        assert!(rows.iter().all(|r| r.chars().count() == 80));
        let top = rows.iter().position(|r| r.contains(" easy   medium   hard ")).unwrap();
        assert!(rows[top].contains("⚑   9   01:15"));
        assert!(rows[top + 1].contains("╭───"));
        assert!(rows[top + 2 + 4].contains('⚑'));
        assert!(rows[top + 11].contains("╰───"));
        assert!(rows[top + 12].contains("right-click or f flags"));
    }

    #[test]
    fn a_loss_shows_the_mines_and_says_boom() {
        let mut board = Board::with_mines(9, 9, &[(0, 0), (8, 8)]);
        board.toggle_flag(4, 4);
        board.open(0, 0);
        let rows = plain(&frame(&scene(&board), 80, 24));
        assert_eq!(rows.iter().map(|r| r.matches('✱').count()).sum::<usize>(), 2);
        assert!(rows.iter().any(|r| r.contains('✗')), "the wrong flag");
        assert!(rows.iter().any(|r| r.contains("boom")));
    }

    #[test]
    fn a_win_shows_the_time() {
        let mut board = Board::with_mines(9, 9, &[(0, 0)]);
        board.open(8, 8);
        assert_eq!(board.state, State::Won);
        let mut won = scene(&board);
        won.new_best = true;
        let rows = plain(&frame(&won, 80, 24));
        assert!(rows.iter().any(|r| r.contains("cleared in 01:15 · a new best")));
    }
}
