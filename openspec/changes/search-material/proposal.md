# The "Material" page of the search dialog

## Why

After "Game data" and "Position", the "Material" page is the next page of ChessBase's search dialog that can be answered from the moves alone: how many men of each kind each side has, and the shape of the pawns, at some point of the main line.

## What Changes

- `GameDataQuery::material` takes a `MaterialQuery`: per-side count ranges (Q, R, B, N, P, minor pieces, total), the pawn boxes and their negations, Ignore colours, Difference, Total, the bishop, symmetry and wing boxes, and `Length` / `Last`.
- The replay stage tests it on the main line in the same pass as the "Position" page; the window `Tracker` becomes generic over the page it follows.
- `cbvault search` gains the matching options; `parse_material_side` and `parse_pawn_flags` read their text.
- "Tablebases", "Blocked" and "Not blocked" are refused as unsupported.

## Evidence

The meaning of each box comes from ChessBase's public help; what it leaves open (what Total counts, the sign of Difference, Backward) was measured with ChessBase on Mega Database 2026. The counts are in `docs/search.md`.

## Non-goals

- Variations for the "Material" page (main line only, as ChessBase's default).
- The dialog's preset buttons ("Any pieces", "No pieces", "Examples"), which only fill the boxes.
