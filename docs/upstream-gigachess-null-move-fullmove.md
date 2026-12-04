# Upstream issue draft: `gigachess` `Board::null_transition()` increments `fullmove` on White null moves

> Standalone issue report for `gigachess` (`0.3.0`). `cbvault` already works around this locally in `cbvault-chess`'s `MainLine` decoder so `cbvault`'s release is not blocked.

## Summary

In `gigachess` `0.3.0`, `Board::null_transition()` (called by `Board::play_null_move()`) unconditionally increments `self.fullmove` regardless of which side played the null move.

According to FEN and PGN conventions (and `Board::play()` for normal moves), the fullmove counter starts at `1` and increments **only after Black's turn** — never after White's turn.

## Minimal reproduction

```rust
use gigachess::Board;

#[test]
fn white_null_move_preserves_fullmove_number() {
    let mut b = Board::startpos();
    assert_eq!(b.fullmove_number(), 1); // 1. (White to move)

    b.play_null_move();
    // After White's null move (1.--), it is Black's turn on move 1 (1...):
    // Actual in gigachess 0.3.0: 2
    // Expected:                  1
    assert_eq!(b.fullmove_number(), 1);

    b.play_null_move();
    // After Black's null move (1...--), it is White's turn on move 2 (2.):
    assert_eq!(b.fullmove_number(), 2);
}
```

## Proposed fix

In `Board::null_transition()`, guard the `fullmove` increment on `us == Color::Black` (matching normal move transitions):

```rust
if us == Color::Black {
    self.fullmove = self.fullmove.saturating_add(1);
}
```

## Impact

- Any consumer tracking FEN fullmove numbers across null moves (e.g., PGN export, move-window position search, variation replay) sees a +1 fullmove drift after every White null move (`1.--`).
- `cbvault` discovered this defect during whole-database validation on real ChessBase games containing White null moves and currently compensates in `cbvault-chess`'s `MainLine` decoder. Once fixed upstream in `gigachess`, `cbvault` can remove the local compensation.
