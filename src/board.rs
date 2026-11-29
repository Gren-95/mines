//! The rules, with no terminal in it. A grid of tiles, some hiding mines:
//! opening a tile shows how many mines touch it, and a tile with none around
//! opens its neighbours too. The mines are laid at the first open, away from
//! that tile and its neighbours, so the first open is always safe and always
//! clears a patch. Flags mark mines; opening a number whose mines are all
//! flagged opens the rest of its neighbours.

/// How big a board is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Easy,
    Medium,
    Hard,
}

impl Level {
    pub const ALL: [Level; 3] = [Level::Easy, Level::Medium, Level::Hard];

    /// Rows, columns and mines.
    pub fn size(self) -> (usize, usize, usize) {
        match self {
            Level::Easy => (9, 9, 10),
            Level::Medium => (16, 16, 40),
            Level::Hard => (16, 30, 99),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Level::Easy => "easy",
            Level::Medium => "medium",
            Level::Hard => "hard",
        }
    }

    pub fn from_name(name: &str) -> Option<Level> {
        Level::ALL.into_iter().find(|level| level.name() == name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    Hidden,
    Flagged,
    Open,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    pub mine: bool,
    /// Mines on the eight tiles around it.
    pub near: u8,
    pub shown: Shown,
}

const HIDDEN: Tile = Tile {
    mine: false,
    near: 0,
    shown: Shown::Hidden,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Nothing opened yet, so no mines laid.
    Fresh,
    Playing,
    Won,
    /// A mine was opened, at this row and column.
    Lost(usize, usize),
}

/// A small random generator (xorshift), so the game needs no crates.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.max(1))
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number from 0 up to `n`.
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
}

#[derive(Debug, Clone)]
pub struct Board {
    pub rows: usize,
    pub cols: usize,
    pub mines: usize,
    pub state: State,
    tiles: Vec<Tile>,
    opened: usize,
    flags: usize,
    rng: Rng,
}

impl Board {
    pub fn new(level: Level, seed: u64) -> Board {
        let (rows, cols, mines) = level.size();
        Board {
            rows,
            cols,
            mines,
            state: State::Fresh,
            tiles: vec![HIDDEN; rows * cols],
            opened: 0,
            flags: 0,
            rng: Rng::new(seed),
        }
    }

    pub fn tile(&self, row: usize, col: usize) -> Tile {
        self.tiles[row * self.cols + col]
    }

    /// Mines left to flag, going by the flags (below zero with too many).
    pub fn mines_left(&self) -> i64 {
        self.mines as i64 - self.flags as i64
    }

    pub fn is_over(&self) -> bool {
        matches!(self.state, State::Won | State::Lost(..))
    }

    fn neighbours(&self, row: usize, col: usize) -> Vec<(usize, usize)> {
        let mut out = Vec::with_capacity(8);
        for r in row.saturating_sub(1)..=(row + 1).min(self.rows - 1) {
            for c in col.saturating_sub(1)..=(col + 1).min(self.cols - 1) {
                if (r, c) != (row, col) {
                    out.push((r, c));
                }
            }
        }
        out
    }

    /// Lay the mines anywhere but on `row`, `col` and around it.
    fn lay_mines(&mut self, row: usize, col: usize) {
        let cols = self.cols;
        let mut spots: Vec<usize> = (0..self.tiles.len())
            .filter(|i| (i / cols).abs_diff(row) > 1 || (i % cols).abs_diff(col) > 1)
            .collect();
        for n in 0..self.mines {
            let pick = n + self.rng.below(spots.len() - n);
            spots.swap(n, pick);
            self.tiles[spots[n]].mine = true;
        }
        self.count_near();
    }

    fn count_near(&mut self) {
        for i in 0..self.tiles.len() {
            let near = self
                .neighbours(i / self.cols, i % self.cols)
                .into_iter()
                .filter(|&(r, c)| self.tile(r, c).mine)
                .count();
            self.tiles[i].near = near as u8;
        }
    }

    /// Open a tile. The first open lays the mines; opening a number whose
    /// flags are all placed opens its other neighbours; a flag stays shut.
    pub fn open(&mut self, row: usize, col: usize) {
        if self.is_over() {
            return;
        }
        if self.state == State::Fresh {
            self.lay_mines(row, col);
            self.state = State::Playing;
        }
        match self.tile(row, col).shown {
            Shown::Flagged => {}
            Shown::Hidden => self.uncover(row, col),
            Shown::Open => self.open_around(row, col),
        }
    }

    fn open_around(&mut self, row: usize, col: usize) {
        let around = self.neighbours(row, col);
        let flagged = around
            .iter()
            .filter(|&&(r, c)| self.tile(r, c).shown == Shown::Flagged)
            .count();
        if flagged != usize::from(self.tile(row, col).near) {
            return;
        }
        for (r, c) in around {
            if self.tile(r, c).shown == Shown::Hidden && !self.is_over() {
                self.uncover(r, c);
            }
        }
    }

    /// Open a hidden tile, spreading through the tiles with no mines around.
    fn uncover(&mut self, row: usize, col: usize) {
        if self.tile(row, col).mine {
            self.state = State::Lost(row, col);
            return;
        }
        let mut todo = vec![(row, col)];
        while let Some((r, c)) = todo.pop() {
            let i = r * self.cols + c;
            if self.tiles[i].shown != Shown::Hidden {
                continue;
            }
            self.tiles[i].shown = Shown::Open;
            self.opened += 1;
            if self.tiles[i].near == 0 {
                todo.extend(self.neighbours(r, c));
            }
        }
        if self.opened == self.tiles.len() - self.mines {
            self.state = State::Won;
            for tile in &mut self.tiles {
                if tile.mine {
                    tile.shown = Shown::Flagged;
                }
            }
            self.flags = self.mines;
        }
    }

    /// Flag a hidden tile, or take its flag away.
    pub fn toggle_flag(&mut self, row: usize, col: usize) {
        if self.is_over() {
            return;
        }
        let tile = &mut self.tiles[row * self.cols + col];
        match tile.shown {
            Shown::Hidden => {
                tile.shown = Shown::Flagged;
                self.flags += 1;
            }
            Shown::Flagged => {
                tile.shown = Shown::Hidden;
                self.flags -= 1;
            }
            Shown::Open => {}
        }
    }

    /// A board already being played, with mines where a test wants them.
    #[cfg(test)]
    pub fn with_mines(rows: usize, cols: usize, mines: &[(usize, usize)]) -> Board {
        let mut board = Board {
            rows,
            cols,
            mines: mines.len(),
            state: State::Playing,
            tiles: vec![HIDDEN; rows * cols],
            opened: 0,
            flags: 0,
            rng: Rng::new(1),
        };
        for &(r, c) in mines {
            board.tiles[r * cols + c].mine = true;
        }
        board.count_near();
        board
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_open_is_safe_and_clears_a_patch() {
        for level in Level::ALL {
            for seed in 1..100 {
                for (row, col) in [(0, 0), (4, 4), (8, 8)] {
                    let mut b = Board::new(level, seed);
                    b.open(row, col);
                    assert_eq!(b.state, State::Playing, "{level:?} seed {seed}");
                    assert_eq!(b.tile(row, col).near, 0);
                    assert!(b.opened >= 4);
                    assert_eq!(b.tiles.iter().filter(|t| t.mine).count(), level.size().2);
                }
            }
        }
    }

    #[test]
    fn numbers_count_the_mines_around() {
        let b = Board::with_mines(3, 3, &[(0, 0), (2, 2)]);
        assert_eq!(b.tile(1, 1).near, 2);
        assert_eq!(b.tile(0, 1).near, 1);
        assert_eq!(b.tile(0, 2).near, 0);
    }

    #[test]
    fn an_empty_tile_opens_its_whole_patch() {
        // A wall of mines down the middle column.
        let mut b = Board::with_mines(3, 5, &[(0, 2), (1, 2), (2, 2)]);
        b.open(0, 0);
        for row in 0..3 {
            assert_eq!(b.tile(row, 0).shown, Shown::Open);
            assert_eq!(b.tile(row, 1).shown, Shown::Open);
            assert_eq!(b.tile(row, 3).shown, Shown::Hidden);
        }
        assert_eq!(b.state, State::Playing);
    }

    #[test]
    fn opening_a_mine_loses_and_ends_the_game() {
        let mut b = Board::with_mines(3, 3, &[(1, 1)]);
        b.open(1, 1);
        assert_eq!(b.state, State::Lost(1, 1));
        b.open(0, 0);
        b.toggle_flag(0, 1);
        assert_eq!((b.tile(0, 0).shown, b.tile(0, 1).shown), (Shown::Hidden, Shown::Hidden));
    }

    #[test]
    fn a_flag_keeps_a_tile_shut_and_counts_down() {
        let mut b = Board::with_mines(3, 3, &[(1, 1)]);
        b.toggle_flag(1, 1);
        assert_eq!(b.mines_left(), 0);
        b.open(1, 1);
        assert_eq!((b.state, b.tile(1, 1).shown), (State::Playing, Shown::Flagged));
        b.toggle_flag(1, 1);
        b.toggle_flag(0, 0);
        b.toggle_flag(0, 1);
        assert_eq!(b.mines_left(), -1);
    }

    #[test]
    fn opening_a_number_with_its_flags_placed_opens_around_it() {
        let mut b = Board::with_mines(3, 5, &[(0, 2), (1, 2), (2, 2)]);
        b.open(0, 1);
        assert_eq!(b.tile(0, 0).shown, Shown::Hidden, "a number opens alone");
        b.toggle_flag(0, 2);
        b.toggle_flag(1, 2);
        b.open(0, 1);
        assert_eq!((b.tile(0, 0).shown, b.tile(1, 1).shown), (Shown::Open, Shown::Open));
        // With a flag on the wrong tile, the mine left unflagged goes off.
        let mut b = Board::with_mines(2, 3, &[(0, 2)]);
        b.open(1, 1);
        b.toggle_flag(1, 2);
        b.open(1, 1);
        assert_eq!(b.state, State::Lost(0, 2));
    }

    #[test]
    fn opening_every_safe_tile_wins_and_flags_the_mines() {
        let mut b = Board::with_mines(2, 2, &[(0, 0)]);
        b.open(0, 1);
        b.open(1, 0);
        assert_eq!(b.state, State::Playing);
        b.open(1, 1);
        assert_eq!(b.state, State::Won);
        assert_eq!((b.tile(0, 0).shown, b.mines_left()), (Shown::Flagged, 0));
    }

    #[test]
    fn levels_have_names() {
        assert_eq!(Level::from_name("medium"), Some(Level::Medium));
        assert_eq!(Level::from_name("huge"), None);
    }
}
