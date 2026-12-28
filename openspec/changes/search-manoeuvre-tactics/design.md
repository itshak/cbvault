# Design

- **Definitions, not imitation.** A theme is a pattern on the board, for most with the
  condition that the move wins a pawn or more as far as three plies show. Nothing was
  fitted to ChessBase's counts; where they differ the difference is documented.
- **Exchange values** are 1, 3, 3, 5, 9, so that an exchange sacrifice is exactly two
  pawns and bishop for knight is even. GigaChess's defaults (320 and 330) would blur both.
- **Cost.** The pattern is tested first; the three-ply test runs only when it is found, and
  once per move however many themes ask. Steps without a theme do not copy the board.
- **Zwischenzug** needs the square of the previous capture. The state of a line gains one
  cell for it, so variations restore it with the rest.
- **Any theme, every other suffix.** Two ticked themes mean either, as measured.
