//! Explicit PGN export profiles and direct zero-intermediate-text canonical export
//! powered by `pgnvault-driver`.
//!
//! # Export Profiles
//!
//! - [`PgnExportProfile::ChessBase`] (default): preserves CBVault's existing
//!   ChessBase-style PGN output unchanged.
//! - [`PgnExportProfile::Canonical`] (opt-in): formats decoded ForcePly
//!   [`crate::logical::NativeRecord`] values directly through
//!   [`pgnvault_driver::format_game_canonical`] using Edwards 1994 canonical PGN
//!   conventions, without rendering or reparsing intermediate PGN text.
//!
//! # Original-Byte Passthrough Precondition
//!
//! Binary ChessBase databases (`.cbh` / `.2cbh`) do not contain original PGN text
//! bytes, so CBVault never labels binary database exports as byte-preserving
//! passthrough. Original-byte passthrough applies exclusively to retained PGN
//! sources managed by [`pgnvault_driver::PgnDatabase`].

use chessdb::record::{Error as RecordError, Game, Line};
use pgnvault_core::writer::CanonicalWriterConfig;

use crate::logical::NativeRecord;

/// Explicit PGN export profile selector for CBVault library and CLI entry points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PgnExportProfile {
    /// Existing ChessBase-style PGN writer (default, unchanged).
    #[default]
    ChessBase,
    /// Opt-in canonical Edwards 1994 PGN writer powered directly by `pgnvault-driver`
    /// over decoded ForcePly games and annotations (zero intermediate PGN text).
    Canonical,
}

impl PgnExportProfile {
    /// Parse a CLI profile selector (`"chessbase"` or `"canonical"`).
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "chessbase" | "default" => Ok(Self::ChessBase),
            "canonical" => Ok(Self::Canonical),
            other => Err(format!("unknown PGN export profile `{other}`; expected `chessbase` or `canonical`")),
        }
    }

    /// Canonical CLI name of this export profile.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ChessBase => "chessbase",
            Self::Canonical => "canonical",
        }
    }
}

/// Export configuration combining [`PgnExportProfile`] with profile-specific options.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PgnExportConfig {
    /// Selected output profile (defaults to [`PgnExportProfile::ChessBase`]).
    pub profile: PgnExportProfile,
    /// Emit ChessBase GUI extended tags (valid only for [`PgnExportProfile::ChessBase`]).
    pub gui_tags: bool,
    /// In [`PgnExportProfile::Canonical`], reject games that carry ChessBase-only
    /// non-PGN annotations (squares, arrows, medals, timing, or unknown codes) or
    /// unresolved annotation attachments instead of omitting them with a diagnostic count.
    pub strict_canonical: bool,
}

impl PgnExportConfig {
    /// Default ChessBase-style export configuration.
    pub const fn chessbase(gui_tags: bool) -> Self {
        Self { profile: PgnExportProfile::ChessBase, gui_tags, strict_canonical: false }
    }

    /// Opt-in PgnVault canonical export configuration.
    pub const fn canonical(strict: bool) -> Self {
        Self { profile: PgnExportProfile::Canonical, gui_tags: false, strict_canonical: strict }
    }

    /// Validate that option combinations are mutually compatible.
    pub fn validate(self) -> Result<(), String> {
        if self.profile == PgnExportProfile::Canonical && self.gui_tags {
            return Err(
                "`--gui-tags` is specific to the `chessbase` profile and cannot be combined with `--profile canonical`"
                    .into(),
            );
        }
        if self.profile == PgnExportProfile::ChessBase && self.strict_canonical {
            return Err("`--strict-canonical` is only valid with `--profile canonical`".into());
        }
        Ok(())
    }
}

/// Strip all comments and NAGs from a decoded [`Line`] when `want_annotations` is `false`.
pub(crate) fn strip_line_annotations(line: &mut Line) {
    line.initial_comments.clear();
    for node in &mut line.moves {
        node.annotation.before.clear();
        node.annotation.after.clear();
        node.annotation.nags.clear();
        for alt in &mut node.alternatives {
            strip_line_annotations(alt);
        }
    }
}

fn sanitize_pgn_str_sentinel(opt: &mut Option<String>) {
    if matches!(opt.as_deref(), Some("" | "?")) {
        *opt = None;
    }
}

fn sanitize_optional_empty(opt: &mut Option<String>) {
    if matches!(opt.as_deref(), Some("")) {
        *opt = None;
    }
}

fn sanitize_line_comments_for_canonical(line: &mut Line) {
    for c in &mut line.initial_comments {
        if c.contains("\r\n") {
            *c = c.replace("\r\n", "\n");
        }
    }
    for node in &mut line.moves {
        for c in &mut node.annotation.after {
            if c.contains("\r\n") {
                *c = c.replace("\r\n", "\n");
            }
        }
        for alt in &mut node.alternatives {
            sanitize_line_comments_for_canonical(alt);
        }
    }
}

fn find_null_move(line: &Line) -> bool {
    for node in &line.moves {
        if gigachess::Move::from_word(node.word).is_null() {
            return true;
        }
        if node.alternatives.iter().any(find_null_move) {
            return true;
        }
    }
    false
}

/// Format a decoded CBVault [`NativeRecord`] directly into canonical Edwards 1994 PGN
/// bytes via [`pgnvault_driver::format_game_canonical`] without any intermediate PGN text
/// rendering or reparse.
///
/// Unrepresentable content (null moves, `before`-move comments, `Score::BothLost`,
/// illegal moves, or in `strict` mode any unrepresented ChessBase-only annotation code
/// or unresolved annotation attachment) is rejected explicitly with a typed
/// [`chessdb::record::Error`].
pub fn format_native_record_canonical(
    native: &NativeRecord,
    want_annotations: bool,
    strict: bool,
    writer_config: CanonicalWriterConfig,
) -> Result<Vec<u8>, RecordError> {
    if strict
        && want_annotations
        && (native.coverage.unrepresented_items > 0 || native.coverage.unresolved_attachments > 0)
    {
        return Err(RecordError::Unsupported(
            "strict canonical export rejected ChessBase-only non-PGN annotations or unresolved attachments",
        ));
    }

    let mut game: Game = native.record.game.clone();
    if !want_annotations {
        strip_line_annotations(&mut game.line);
    } else {
        sanitize_line_comments_for_canonical(&mut game.line);
    }

    if find_null_move(&game.line) {
        return Err(RecordError::Unsupported(
            "ChessBase null move (`--`) cannot be represented in strict Edwards 1994 canonical PGN",
        ));
    }

    // Normalize CBH unknown/empty strings to `None` so PgnVault emits exact STR `"?"`
    // sentinels without rejecting CBH records that stored literal "?" or empty text.
    sanitize_pgn_str_sentinel(&mut game.header.event.name);
    sanitize_pgn_str_sentinel(&mut game.header.site.name);
    sanitize_pgn_str_sentinel(&mut game.header.round);
    sanitize_pgn_str_sentinel(&mut game.header.white.name);
    sanitize_pgn_str_sentinel(&mut game.header.black.name);
    sanitize_optional_empty(&mut game.header.eco);

    let mut annotator = native.record.attributes.annotator.clone();
    let mut source = native.record.attributes.source.clone();
    sanitize_optional_empty(&mut annotator);
    sanitize_optional_empty(&mut source);

    pgnvault_driver::format_game_canonical(&game, annotator, source, native.record.attributes.kind, writer_config)
}
