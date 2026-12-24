//! Token-aware PGN record boundary splitter.
//!
//! Splits multi-game PGN byte streams into exact per-game byte ranges in a single
//! zero-allocation pass while respecting Edwards 1994 PGN lexical grammar:
//! - leading UTF-8 BOM (`0xEF 0xBB 0xBF`) at byte 0 is stripped before record 0;
//! - column-0 `%` escape lines outside `{ ... }` comments are skipped cleanly;
//! - quoted strings (`"..."` with `\"` / `\\` escapes) inside `[Tag "Value"]` pairs
//!   never trigger false brace-comment or record-boundary transitions;
//! - `{ ... }` brace comments (non-nesting) and `; ... \n` rest-of-line comments
//!   between tags — even across blank lines — keep the record in header/pre-movetext
//!   state so subsequent tags remain attached to the same record;
//! - top-level (RAV depth 0) game termination markers (`1-0`, `0-1`, `1/2-1/2`, `*`)
//!   close the current record immediately, splitting adjacent tagless games and
//!   same-line records without tag misattribution;
//! - termination markers inside recursive annotation variations `( ... )` never
//!   terminate the enclosing game;
//! - an incomplete game (no termination marker) closes immediately before a
//!   following top-level `[Tag ...]` pair, even on the same physical line.

use std::ops::Range;

/// Splits `bytes` into games, as owned strings (with `\r\n` normalized to `\n`).
pub fn split_games(bytes: &[u8]) -> Vec<String> {
    split_game_ranges(bytes)
        .into_iter()
        .map(|range| String::from_utf8_lossy(&bytes[range]).replace("\r\n", "\n"))
        .collect()
}

#[inline]
fn is_pgn_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x0B | 0x0C)
}

#[inline]
fn is_token_delim(b: u8) -> bool {
    is_pgn_ws(b) || matches!(b, b'[' | b']' | b'{' | b'}' | b';' | b'(' | b')' | b'*')
}

/// Match a top-level Edwards 1994 game termination marker (`1-0`, `0-1`, `1/2-1/2`, `*`)
/// starting at `pos`, requiring a valid delimiter (or EOF) immediately after the marker.
#[inline]
fn match_termination_at(bytes: &[u8], pos: usize) -> Option<usize> {
    let rem = &bytes[pos..];
    let len = if rem.starts_with(b"*") {
        1
    } else if rem.starts_with(b"1-0") || rem.starts_with(b"0-1") {
        3
    } else if rem.starts_with(b"1/2-1/2") {
        7
    } else {
        return None;
    };
    if pos + len == bytes.len() || is_token_delim(bytes[pos + len]) { Some(len) } else { None }
}

/// The byte ranges of each game in `bytes`.
///
/// Ranges rather than strings because callers often slice without allocating one
/// owned string per game.
pub fn split_game_ranges(bytes: &[u8]) -> Vec<Range<usize>> {
    let len = bytes.len();
    let mut ranges = Vec::new();
    let mut pos = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) { 3 } else { 0 };
    let mut at_line_start = true;

    let mut in_record = false;
    let mut in_movetext = false;
    let mut rec_start = 0usize;
    let mut rec_last_non_ws_end = 0usize;
    let mut rav_depth = 0usize;

    while pos < len {
        let b = bytes[pos];

        // 1. Whitespace
        if is_pgn_ws(b) {
            at_line_start = b == b'\n';
            pos += 1;
            continue;
        }

        // 2. Column-0 `%` escape line (ignored outside brace comments)
        if b == b'%' && at_line_start {
            pos += 1;
            while pos < len && bytes[pos] != b'\n' {
                pos += 1;
            }
            if pos < len && bytes[pos] == b'\n' {
                pos += 1;
                at_line_start = true;
            } else {
                at_line_start = false;
            }
            continue;
        }

        // 3. Brace comment `{ ... }` (non-nesting; does NOT transition into movetext)
        if b == b'{' {
            if !in_record {
                in_record = true;
                in_movetext = false;
                rec_start = pos;
                rav_depth = 0;
            }
            pos += 1;
            at_line_start = false;
            while pos < len {
                let c = bytes[pos];
                pos += 1;
                if c == b'}' {
                    at_line_start = false;
                    break;
                }
                if c == b'\n' {
                    at_line_start = true;
                }
            }
            rec_last_non_ws_end = pos;
            continue;
        }

        // 4. Semicolon rest-of-line comment `; ... \n` (does NOT transition into movetext)
        if b == b';' {
            if !in_record {
                in_record = true;
                in_movetext = false;
                rec_start = pos;
                rav_depth = 0;
            }
            pos += 1;
            while pos < len && bytes[pos] != b'\n' {
                pos += 1;
            }
            let content_end = if pos > rec_start && bytes[pos - 1] == b'\r' { pos - 1 } else { pos };
            rec_last_non_ws_end = content_end;
            if pos < len && bytes[pos] == b'\n' {
                pos += 1;
                at_line_start = true;
            } else {
                at_line_start = false;
            }
            continue;
        }

        // 5. Tag pair `[Name "Value"]`
        if b == b'[' {
            if in_record && in_movetext && rav_depth == 0 {
                if rec_start < rec_last_non_ws_end {
                    ranges.push(rec_start..rec_last_non_ws_end);
                }
                in_record = false;
                in_movetext = false;
            }
            if !in_record {
                in_record = true;
                in_movetext = false;
                rec_start = pos;
                rav_depth = 0;
            }
            pos += 1;
            let mut in_quote = false;
            while pos < len {
                let c = bytes[pos];
                if in_quote {
                    if c == b'\\' && pos + 1 < len {
                        pos += 2;
                        continue;
                    }
                    if c == b'"' {
                        in_quote = false;
                    }
                    pos += 1;
                    continue;
                }
                if c == b'"' {
                    in_quote = true;
                    pos += 1;
                    continue;
                }
                pos += 1;
                if c == b']' {
                    break;
                }
            }
            rec_last_non_ws_end = pos;
            at_line_start = false;
            continue;
        }

        // 6. RAV delimiters `(` and `)`
        if b == b'(' {
            if !in_record {
                in_record = true;
                rec_start = pos;
                rav_depth = 0;
            }
            in_movetext = true;
            rav_depth += 1;
            pos += 1;
            rec_last_non_ws_end = pos;
            at_line_start = false;
            continue;
        }
        if b == b')' {
            if !in_record {
                in_record = true;
                rec_start = pos;
                rav_depth = 0;
            }
            in_movetext = true;
            rav_depth = rav_depth.saturating_sub(1);
            pos += 1;
            rec_last_non_ws_end = pos;
            at_line_start = false;
            continue;
        }

        // 7. Top-level game termination marker (`1-0`, `0-1`, `1/2-1/2`, `*`)
        if rav_depth == 0
            && let Some(term_len) = match_termination_at(bytes, pos)
        {
            if !in_record {
                rec_start = pos;
            }
            pos += term_len;
            rec_last_non_ws_end = pos;
            if rec_start < rec_last_non_ws_end {
                ranges.push(rec_start..rec_last_non_ws_end);
            }
            in_record = false;
            in_movetext = false;
            rav_depth = 0;
            at_line_start = false;
            continue;
        }

        // 8. General movetext token (move number, SAN, NAG, etc.)
        if !in_record {
            in_record = true;
            rec_start = pos;
            rav_depth = 0;
        }
        in_movetext = true;
        pos += 1;
        while pos < len && !is_token_delim(bytes[pos]) {
            pos += 1;
        }
        rec_last_non_ws_end = pos;
        at_line_start = false;
    }

    if in_record && rec_start < rec_last_non_ws_end {
        ranges.push(rec_start..rec_last_non_ws_end);
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranges(text: &str) -> Vec<String> {
        split_games(text.as_bytes())
    }

    #[test]
    fn two_games_split_at_the_blank_line_between_them() {
        let text = "[Event \"A\"]\n[White \"W\"]\n\n1. e4 e5 1-0\n\n[Event \"B\"]\n[White \"X\"]\n\n1. d4 d5 0-1\n";
        let games = ranges(text);
        assert_eq!(games.len(), 2);
        assert!(games[0].contains("1. e4 e5"));
        assert!(games[1].contains("1. d4 d5"));
    }

    #[test]
    fn a_blank_line_and_a_bracket_inside_a_comment_are_not_a_boundary() {
        let text = concat!(
            "[Event \"A\"]\n[White \"W\"]\n\n",
            "1. e4 {a long note,\n\n",
            "[Not a tag]\n",
            "\ncontinuing here} e5 1-0\n",
            "\n[Event \"B\"]\n[White \"X\"]\n\n",
            "1. d4 d5 0-1\n"
        );
        let games = ranges(text);
        assert_eq!(games.len(), 2, "a comment spanning blank lines is still one game: {games:?}");
        assert!(games[0].contains("continuing here"), "and it is not truncated");
        assert!(games[1].contains("1. d4 d5"));
    }

    #[test]
    fn a_rav_line_does_not_start_a_new_game() {
        let text = concat!("[Event \"A\"]\n\n", "1. e4 (1. d4 d5) e5\n", "\n[Event \"B\"]\n\n1. c4 e5\n");
        let games = ranges(text);
        assert_eq!(games.len(), 2, "{games:?}");
    }

    #[test]
    fn a_game_boundary_past_the_one_mebibyte_chunk_parses_identically() {
        let filler = "x".repeat(1024 * 1024 + 4096);
        let text = format!("[Event \"A\"]\n[Note \"{filler}\"]\n\n1. e4 e5 1-0\n\n[Event \"B\"]\n\n1. d4 d5 0-1\n");
        let games = ranges(&text);
        assert_eq!(games.len(), 2, "a boundary across a chunk edge is still one");
        assert!(games[1].contains("1. d4 d5"));
    }

    #[test]
    fn crlf_and_a_missing_final_newline_are_handled() {
        let text = "[Event \"A\"]\r\n\r\n1. e4 e5 1-0\r\n\r\n[Event \"B\"]\r\n\r\n1. d4 d5 0-1";
        let games = ranges(text);
        assert_eq!(games.len(), 2, "{games:?}");
        assert!(!games[1].contains('\r'), "and the line endings are normalized for the parser");
    }

    #[test]
    fn an_empty_or_untagged_document_is_one_game_or_none() {
        assert!(ranges("").is_empty());
        let untagged = "1. e4 e5 1-0";
        assert_eq!(ranges(untagged).len(), 1);
    }

    #[test]
    fn counting_and_splitting_agree() {
        let text = "[Event \"A\"]\n\n1. e4 e5 1-0\n\n[Event \"B\"]\n\n1. d4 d5 0-1\n\n[Event \"C\"]\n\n1. c4 e5 1-0\n";
        assert_eq!(split_game_ranges(text.as_bytes()).len(), 3);
    }

    #[test]
    fn quoted_braces_semicolon_percent_adjacent_games_and_utf8_bom_do_not_drop_games() {
        let quoted = "[Event \"Open {2026\"]\n\n1. e4 e5 1-0\n\n[Event \"B\"]\n\n1. d4 d5 0-1\n";
        assert_eq!(ranges(quoted).len(), 2);

        let semi = "[Event \"A\"]\n\n1. e4 e5 ; note with {\n1-0\n\n[Event \"B\"]\n\n1. d4 d5 0-1\n";
        assert_eq!(ranges(semi).len(), 2);

        let pct = "% header comment with {\n[Event \"A\"]\n\n1. e4 e5 1-0\n\n[Event \"B\"]\n\n1. d4 d5 0-1\n";
        let pct_games = ranges(pct);
        assert_eq!(pct_games.len(), 2);
        assert!(pct_games[0].starts_with("[Event \"A\"]"));

        let adjacent = "[Event \"A\"]\n\n1. e4 e5 1-0\n[Event \"B\"]\n\n1. d4 d5 0-1\n";
        assert_eq!(ranges(adjacent).len(), 2);

        let bom = "\u{feff}[Event \"A\"]\n\n1. e4 e5 1-0\n\n[Event \"B\"]\n\n1. d4 d5 0-1\n";
        let bom_games = ranges(bom);
        assert_eq!(bom_games.len(), 2);
        assert!(bom_games[0].starts_with("[Event \"A\"]"), "BOM must be stripped from game 0: {:?}", bom_games[0]);
    }

    #[test]
    fn token_aware_tagless_same_line_and_inter_tag_after_blank_line_boundaries() {
        // 1. Two tagless games separated by blank lines OR spaces on the same line
        let tagless_blank = "1. e4 e5 1-0\n\n1. d4 d5 0-1\n";
        let g1 = ranges(tagless_blank);
        assert_eq!(g1, vec!["1. e4 e5 1-0", "1. d4 d5 0-1"]);

        let tagless_sameline = "1. e4 e5 1-0 1. d4 d5 0-1";
        let g2 = ranges(tagless_sameline);
        assert_eq!(g2, vec!["1. e4 e5 1-0", "1. d4 d5 0-1"]);

        // 2. Two tagged records sharing a single physical line (terminated and unterminated)
        let shared_line = "[Event \"A\"] [Result \"1-0\"] 1. e4 e5 1-0 [Event \"B\"] [Result \"0-1\"] 1. d4 d5 0-1";
        let g3 = ranges(shared_line);
        assert_eq!(g3.len(), 2, "{g3:?}");
        assert_eq!(g3[0], "[Event \"A\"] [Result \"1-0\"] 1. e4 e5 1-0");
        assert_eq!(g3[1], "[Event \"B\"] [Result \"0-1\"] 1. d4 d5 0-1");

        let shared_unterminated = "[Event \"A\"] 1. e4 e5 [Event \"B\"] 1. d4 d5 0-1";
        let g4 = ranges(shared_unterminated);
        assert_eq!(g4.len(), 2, "{g4:?}");
        assert_eq!(g4[0], "[Event \"A\"] 1. e4 e5");
        assert_eq!(g4[1], "[Event \"B\"] 1. d4 d5 0-1");

        // 3. Inter-tag brace and semicolon comments AFTER a blank line stay in ONE record
        let inter_tag_blank = concat!(
            "[Event \"A\"]\n\n",
            "{inter-tag note after blank line}\n\n",
            "; semicolon note after blank line\n\n",
            "[White \"Alice\"]\n",
            "[Result \"*\"]\n\n",
            "1. e4 e5 *\n"
        );
        let g5 = ranges(inter_tag_blank);
        assert_eq!(g5.len(), 1, "inter-tag comments after blank lines must stay one record: {g5:?}");
        assert!(g5[0].contains("[Event \"A\"]") && g5[0].contains("[White \"Alice\"]"));

        // 4. Termination marker inside RAV must NOT split the enclosing game
        let rav_term = "1. e4 (1. d4 1-0) e5 0-1 1. c4 *";
        let g6 = ranges(rav_term);
        assert_eq!(g6, vec!["1. e4 (1. d4 1-0) e5 0-1", "1. c4 *"]);
    }
}
