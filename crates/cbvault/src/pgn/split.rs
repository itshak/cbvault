//! PGN text splitting delegated to `pgnvault-core`.
//!
//! Uses `pgnvault_core::scan::{split_game_ranges, split_games}` so CBVault
//! shares PgnVault's native Edwards 1994 lexical boundary scanner without
//! maintaining a duplicate production splitter.

use std::ops::Range;

/// Splits `bytes` into games, as owned strings (`\r\n` normalized to `\n`).
pub fn split_games(bytes: &[u8]) -> Vec<String> {
    pgnvault_core::scan::split_games(bytes)
}

/// The byte ranges of each game in `bytes`.
pub fn split_game_ranges(bytes: &[u8]) -> Vec<Range<usize>> {
    pgnvault_core::scan::split_game_ranges(bytes)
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
    fn convergence_preserves_exact_ranges_for_tagless_and_inter_tag_comments() {
        let source = b"1. e4 * 1. d4 *\n\n[Event \"C\"]\n\n{header note}\n[White \"W\"]\n\n1. Nf3 (1. c4 *) *";
        let ranges = split_game_ranges(source);
        assert_eq!(ranges, pgnvault_core::split_game_ranges(source));
        assert_eq!(ranges.len(), 3);
        let games = split_games(source);
        assert_eq!(games.len(), 3);
        assert_eq!(games[0].trim(), "1. e4 *");
        assert_eq!(games[1].trim(), "1. d4 *");
        assert!(games[2].contains("{header note}"));
        assert!(games[2].contains("(1. c4 *)"));
    }
}
