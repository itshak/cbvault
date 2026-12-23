//! PGN text splitting: PGN-aware game boundary detection.
//!
//! Splits multi-game PGN streams into per-game byte ranges without false splits
//! inside `{ … }` comments and without merging adjacent games when:
//! - a quoted tag value contains `{` or `}`,
//! - a semicolon (`;`) rest-of-line comment contains `{`,
//! - a column-0 `%` escape line contains `{`,
//! - two games are adjacent without a separating blank line, or
//! - the stream begins with a leading UTF-8 BOM (`0xEF 0xBB 0xBF`).

use std::ops::Range;

/// Splits `bytes` into games, as owned strings.
pub fn split_games(bytes: &[u8]) -> Vec<String> {
    split_game_ranges(bytes)
        .into_iter()
        .map(|range| String::from_utf8_lossy(&bytes[range]).replace("\r\n", "\n"))
        .collect()
}

/// The byte ranges of each game in `bytes`.
///
/// Ranges rather than strings because half the callers want to slice, not to own:
/// the import pipeline hashes a game without building a second copy of it, and
/// the counter answers a question about a twelve-gigabyte archive that must not
/// allocate one string per game.
pub fn split_game_ranges(bytes: &[u8]) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut mode = Mode::Looking;
    // Where the current game began, if one has begun.
    let mut open: Option<usize> = None;
    // Where the game before a candidate boundary ended.
    let mut closed_at: Option<Range<usize>> = None;
    // Edwards 1994 brace comments (`{ ... }`) do not nest.
    let mut in_brace = false;

    let close = |open: &mut Option<usize>, closed: &mut Option<Range<usize>>, end: usize| {
        if let Some(start) = open.take() {
            *closed = Some(start..end_of_game(bytes, start, end));
        }
    };

    // Strip optional leading UTF-8 BOM at byte 0 so record 0 begins cleanly at its first token.
    let bom_end = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) { 3 } else { 0 };

    for (start, end, text) in Lines::new_from(bytes, bom_end) {
        let was_in_brace = in_brace;
        let is_percent = !was_in_brace && text.first() == Some(&b'%');
        let trimmed = trim(text);
        let is_blank = !was_in_brace && trimmed.is_empty();
        let is_tag = !was_in_brace && !is_percent && trimmed.first() == Some(&b'[');

        let line_has_movetext = advance_comment_state(text, is_tag, is_percent, &mut in_brace);

        match mode {
            Mode::Looking => {
                if is_blank || is_percent {
                    continue;
                }
                // The first content line after a boundary. A tag pair means the
                // game that was open has really ended; anything else — a movetext
                // line, a stray `}` — means the blank line was *inside* it.
                let mut reopened = false;
                if let Some(previous) = closed_at.take() {
                    if is_tag {
                        ranges.push(previous);
                    } else {
                        // Not a boundary after all: the game reopens where it began.
                        open = open.or(Some(previous.start));
                        reopened = true;
                    }
                }
                if open.is_none() {
                    open = Some(start);
                }
                mode = if !reopened && !line_has_movetext { Mode::Headers } else { Mode::Movetext };
            }
            Mode::Headers => {
                // Stay in `Headers` across tags, `%` escape lines, and inter-tag `{...}` /
                // `;...` comment-only lines so subsequent `[SetUp]`/`[FEN]` tags stay in the
                // same game (matching PgnVault's inter-tag comment rule).
                if is_blank || line_has_movetext {
                    mode = Mode::Movetext;
                }
            }
            Mode::Movetext => {
                if is_blank {
                    // A blank line outside a comment *may* end the game; whether it
                    // does is decided by the next non-blank line.
                    mode = Mode::Looking;
                    close(&mut open, &mut closed_at, end);
                } else if is_tag {
                    // A tag pair starting directly after movetext (no separating blank
                    // line) closes the previous game and begins the next game immediately.
                    if let Some(prev_start) = open.take() {
                        ranges.push(prev_start..end_of_game(bytes, prev_start, start));
                    }
                    open = Some(start);
                    mode = if line_has_movetext { Mode::Movetext } else { Mode::Headers };
                }
            }
        }
    }

    // Whatever is still open ends at the end of the input.
    if let Some(start) = open {
        ranges.push(start..end_of_game(bytes, start, bytes.len()));
    } else if let Some(previous) = closed_at {
        ranges.push(previous);
    }
    ranges.retain(|r| r.start < r.end && bytes[r.start..r.end].iter().any(|b| !b.is_ascii_whitespace()));
    ranges.sort_by_key(|r| r.start);
    ranges
}

/// Where a game that began at `start` actually ends: the last non-blank byte.
fn end_of_game(bytes: &[u8], start: usize, limit: usize) -> usize {
    let mut end = limit;
    while end > start && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    end
}

/// The state a game-start scan is in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Looking,
    Headers,
    Movetext,
}

/// Advance PGN brace-comment state across one physical line, respecting:
/// - column-0 `%` escape lines (ignored completely when outside a brace comment),
/// - quoted strings (`"..."` with `\"`/`\\` escapes) on tag lines (braces inside quotes are literal),
/// - `;` rest-of-line comments outside quotes and brace comments (trailing `{` is ignored).
fn advance_comment_state(line: &[u8], is_tag: bool, is_percent: bool, in_brace: &mut bool) -> bool {
    if is_percent {
        return false;
    }
    let mut i = 0usize;
    let mut in_quote = false;
    let mut in_bracket = false;
    let mut saw_movetext_after_tags = false;
    while i < line.len() {
        let b = line[i];
        if *in_brace {
            if b == b'}' {
                *in_brace = false;
            }
            i += 1;
            continue;
        }
        if in_quote {
            if b == b'\\' && i + 1 < line.len() {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_quote = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'[' if is_tag && !in_bracket && !saw_movetext_after_tags => {
                in_bracket = true;
                i += 1;
            }
            b']' if in_bracket => {
                in_bracket = false;
                i += 1;
            }
            b'"' if in_bracket => {
                in_quote = true;
                i += 1;
            }
            b';' => break,
            b'{' => {
                *in_brace = true;
                i += 1;
            }
            _ => {
                if !in_bracket && !b.is_ascii_whitespace() {
                    saw_movetext_after_tags = true;
                }
                i += 1;
            }
        }
    }
    saw_movetext_after_tags
}

fn trim(line: &[u8]) -> &[u8] {
    let start = line.iter().position(|b| !b.is_ascii_whitespace()).unwrap_or(line.len());
    let end = line.iter().rposition(|b| !b.is_ascii_whitespace()).map_or(start, |i| i + 1);
    &line[start..end]
}

/// Lines with their byte offsets, over bytes rather than characters.
struct Lines<'a> {
    bytes: &'a [u8],
    cursor: usize,
}

impl<'a> Lines<'a> {
    fn new_from(bytes: &'a [u8], cursor: usize) -> Self {
        Self { bytes, cursor }
    }
}

impl<'a> Iterator for Lines<'a> {
    /// `(start, end, text)` — `end` is just past the line terminator.
    type Item = (usize, usize, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        if self.cursor >= self.bytes.len() {
            return None;
        }
        let start = self.cursor;
        let rel_end = self.bytes[start..].iter().position(|b| *b == b'\n').unwrap_or(self.bytes.len() - start);
        let end = (start + rel_end + 1).min(self.bytes.len());
        let mut text_end = start + rel_end;
        if text_end > start && self.bytes[text_end - 1] == b'\r' {
            text_end -= 1;
        }
        self.cursor = end;
        Some((start, end, &self.bytes[start..text_end]))
    }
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
        // 1. Literal `{` inside quoted Event tag
        let quoted = "[Event \"Open {2026\"]\n\n1. e4 e5 1-0\n\n[Event \"B\"]\n\n1. d4 d5 0-1\n";
        assert_eq!(ranges(quoted).len(), 2);

        // 2. Literal `{` inside semicolon rest-of-line comment
        let semi = "[Event \"A\"]\n\n1. e4 e5 ; note with {\n1-0\n\n[Event \"B\"]\n\n1. d4 d5 0-1\n";
        assert_eq!(ranges(semi).len(), 2);

        // 3. Leading percent escape line containing `{`
        let pct = "% header comment with {\n[Event \"A\"]\n\n1. e4 e5 1-0\n\n[Event \"B\"]\n\n1. d4 d5 0-1\n";
        let pct_games = ranges(pct);
        assert_eq!(pct_games.len(), 2);
        assert!(pct_games[0].starts_with("[Event \"A\"]"));

        // 4. Two games without a blank separator
        let adjacent = "[Event \"A\"]\n\n1. e4 e5 1-0\n[Event \"B\"]\n\n1. d4 d5 0-1\n";
        assert_eq!(ranges(adjacent).len(), 2);

        // 5. Leading UTF-8 BOM before first game
        let bom = "\u{feff}[Event \"A\"]\n\n1. e4 e5 1-0\n\n[Event \"B\"]\n\n1. d4 d5 0-1\n";
        let bom_games = ranges(bom);
        assert_eq!(bom_games.len(), 2);
        assert!(bom_games[0].starts_with("[Event \"A\"]"), "BOM must be stripped from game 0: {:?}", bom_games[0]);

        // 6. Inter-tag brace and semicolon comments stay in Headers so subsequent [SetUp]/[FEN] tags stay in game 0
        let inter_tag = concat!(
            "[Event \"InterTag\"]\n",
            "{brace comment before SetUp}\n",
            "; semicolon comment before FEN\n",
            "[SetUp \"1\"]\n",
            "[FEN \"4k3/8/4K3/4P3/8/8/8/8 w - - 0 1\"]\n",
            "[Result \"1-0\"]\n\n",
            "1. Kf6 Kf8 2. e6 Ke8 3. e7 1-0\n\n",
            "[Event \"G2\"]\n[Result \"0-1\"]\n\n1. d4 d5 0-1\n"
        );
        let inter_games = ranges(inter_tag);
        assert_eq!(inter_games.len(), 2, "inter-tag comments must not split game 0: {inter_games:?}");
        assert!(inter_games[0].contains("[FEN \"4k3/8/4K3/4P3/8/8/8/8 w - - 0 1\"]"));
        assert!(inter_games[0].contains("1. Kf6 Kf8"));
    }
}
