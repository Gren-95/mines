# mines

[![build](https://github.com/Gren-95/mines/actions/workflows/build.yml/badge.svg)](https://github.com/Gren-95/mines/actions/workflows/build.yml)
[![release](https://img.shields.io/github/v/release/Gren-95/mines)](https://github.com/Gren-95/mines/releases/latest)

Minesweeper for the terminal, played with the mouse or the keys. Plain Rust
with no crates; it draws with terminal escape codes, reads keys and mouse
reports through `stty`, and turns everything back on exit.

```
 easy   medium   hard                ⚑  39   00:01
╭────────────────────────────────────────────────╮
│ ⚑              1              1                │
│                1              1                │
│             1  1              1                │
│             1           1  1  1                │
│             1           2                      │
│             1  1        1  1  3                │
│                3  1           3                │
╰────────────────────────────────────────────────╯
```

Shut tiles are a grey checkerboard, the cursor is orange, and the numbers
have their own colours.

## Play

```bash
mines            # easy: 9 × 9, 10 mines
mines medium     # 16 × 16, 40 mines
mines hard       # 16 × 30, 99 mines
```

- Click a tile to open it, right-click to flag it, click a size on top for a
  new board. The cursor follows the mouse.
- Or with keys: arrows, HJKL or WASD move; Space or Enter opens; F flags;
  R starts again; 1, 2 and 3 pick the size; Q, Esc or Ctrl+C quits.
- The first tile opened is never a mine and always clears a patch.
- Opening a number whose mines are all flagged opens the tiles around it.

The best time for each size is kept in `$XDG_STATE_HOME/mines/best`
(`~/.local/state/mines/best`). Tiles are three columns wide, or two when the
terminal is too narrow for that.

## Install

Each [release](https://github.com/Gren-95/mines/releases/latest) has static
Linux builds for x86_64 and aarch64:

```bash
curl -fsSL https://github.com/Gren-95/mines/releases/latest/download/mines-x86_64-unknown-linux-musl.tar.gz | tar -xz
install -Dm755 mines-x86_64-unknown-linux-musl/mines ~/.local/bin/mines
```

Or build it:

```bash
cargo build --release
install -Dm755 target/release/mines ~/.local/bin/mines
```

## Code

- `src/board.rs`: the rules with no terminal in it: laying the mines after
  the first open, opening and spreading, flags, winning and losing
  (unit-tested).
- `src/input.rs`: keys and SGR mouse reports from the raw bytes, keeping a
  report split across reads (unit-tested).
- `src/draw.rs`: one frame and its layout, which also maps a click to its
  tile or size button (unit-tested).
- `src/term.rs`: raw mode via `stty`, the alternate screen, mouse tracking,
  putting it all back.
- `src/main.rs`: the loop, the clock and the best times.

```bash
cargo test
cargo clippy --all-targets
```
