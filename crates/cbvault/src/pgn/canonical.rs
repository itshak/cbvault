//! Explicit PGN export profiles and direct zero-intermediate-text canonical export
//! powered by `pgnvault-driver` (opt-in `pgnvault` feature, MSRV 1.89; default build
//! preserves CBVault's Rust 1.88 MSRV and ChessBase-style default output).
//!
//! # Export Profiles
//!
//! - [`PgnExportProfile::ChessBase`] (default): preserves CBVault's existing
//!   ChessBase-style PGN output unchanged.
//! - [`PgnExportProfile::Canonical`] (opt-in, requires the `pgnvault` feature): formats
//!   decoded ForcePly [`crate::logical::NativeRecord`] values directly through
//!   [`pgnvault_driver::format_playable_record_canonical`] using Edwards 1994 canonical PGN
//!   conventions, without rendering or reparsing intermediate PGN text.
//!
//! # Original-Byte Passthrough Precondition
//!
//! Binary ChessBase databases (`.cbh` / `.2cbh`) do not contain original PGN text
//! bytes, so CBVault never labels binary database exports as byte-preserving
//! passthrough. Original-byte passthrough applies exclusively to retained PGN
//! sources managed by `pgnvault-driver`.

#[cfg(feature = "pgnvault")]
use chessdb::record::records::{PlayableRecord, RecordAttributes, RecordKind};
#[cfg(feature = "pgnvault")]
use chessdb::record::{Error as RecordError, Game, Line};
#[cfg(feature = "pgnvault")]
use pgnvault_core::writer::CanonicalWriterConfig;

#[cfg(feature = "pgnvault")]
use crate::logical::NativeRecord;

/// Explicit PGN export profile selector for CBVault library and CLI entry points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PgnExportProfile {
    /// Existing ChessBase-style PGN writer (default, unchanged).
    #[default]
    ChessBase,
    /// Opt-in canonical Edwards 1994 PGN writer powered directly by `pgnvault-driver`
    /// over decoded ForcePly games and annotations (zero intermediate PGN text; requires
    /// the opt-in `pgnvault` crate feature).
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

/// Explicit diagnostic counts for ChessBase-only non-PGN annotations or unresolved
/// attachments omitted during non-strict [`PgnExportProfile::Canonical`] export.
///
/// In strict canonical mode (`strict_canonical = true`), any game that would have a
/// non-zero loss count is rejected explicitly instead of being exported with omissions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CanonicalLossReport {
    /// Number of exported games that carried at least one omitted ChessBase-only
    /// annotation item or unresolved annotation attachment.
    pub affected_games: u64,
    /// Total ChessBase-only non-PGN annotation items omitted (e.g., coloured squares,
    /// arrows, medals, timing/evaluation extensions, or unknown annotation codes).
    pub unrepresented_items: u64,
    /// Total annotation items whose target move/variation attachment could not be resolved.
    pub unresolved_attachments: u64,
}

impl CanonicalLossReport {
    /// Returns `true` when zero non-PGN annotations or unresolved attachments were omitted.
    pub const fn is_lossless(self) -> bool {
        self.affected_games == 0 && self.unrepresented_items == 0 && self.unresolved_attachments == 0
    }

    /// Accumulate another [`CanonicalLossReport`] into `self`.
    pub fn merge(&mut self, other: Self) {
        self.affected_games = self.affected_games.saturating_add(other.affected_games);
        self.unrepresented_items = self.unrepresented_items.saturating_add(other.unrepresented_items);
        self.unresolved_attachments = self.unresolved_attachments.saturating_add(other.unresolved_attachments);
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
    /// unresolved annotation attachments instead of omitting them and reporting exact
    /// counts in [`CanonicalLossReport`] (`ExportStats::canonical_loss`).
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
#[cfg(feature = "pgnvault")]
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

#[cfg(feature = "pgnvault")]
fn sanitize_pgn_str_sentinel(opt: &mut Option<String>) {
    if matches!(opt.as_deref(), Some("" | "?")) {
        *opt = None;
    }
}

#[cfg(feature = "pgnvault")]
fn sanitize_optional_empty(opt: &mut Option<String>) {
    if matches!(opt.as_deref(), Some("")) {
        *opt = None;
    }
}

#[cfg(feature = "pgnvault")]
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

#[cfg(feature = "pgnvault")]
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
/// bytes via [`pgnvault_driver::format_playable_record_canonical`] without any intermediate PGN text
/// rendering or reparse, returning both the formatted bytes and an explicit
/// [`CanonicalLossReport`].
///
/// Unrepresentable content (null moves, `before`-move comments, `Score::BothLost`,
/// illegal moves, or in `strict` mode any unrepresented ChessBase-only annotation code
/// or unresolved annotation attachment) is rejected explicitly with a typed
/// [`chessdb::record::Error`]. When `strict` is `false`, omitted ChessBase-only
/// annotations and unresolved attachments are surfaced explicitly in the returned
/// [`CanonicalLossReport`] rather than silently discarded.
#[cfg(feature = "pgnvault")]
pub fn format_native_record_canonical_with_report(
    native: &NativeRecord,
    want_annotations: bool,
    strict: bool,
    writer_config: CanonicalWriterConfig,
) -> Result<(Vec<u8>, CanonicalLossReport), RecordError> {
    let loss = canonical_loss(native, want_annotations, strict)?;
    let bytes = format_game_owned(
        native.record.game.clone(),
        native.record.attributes.annotator.clone(),
        native.record.attributes.source.clone(),
        native.record.attributes.kind,
        want_annotations,
        writer_config,
    )?;
    Ok((bytes, loss))
}

/// Consume a decoded record in the export pipeline instead of cloning its full tree.
#[cfg(feature = "pgnvault")]
pub(crate) fn format_native_record_canonical_owned_with_report(
    native: NativeRecord,
    want_annotations: bool,
    strict: bool,
    writer_config: CanonicalWriterConfig,
) -> Result<(Vec<u8>, CanonicalLossReport), RecordError> {
    let loss = canonical_loss(&native, want_annotations, strict)?;
    let bytes = format_game_owned(
        native.record.game,
        native.record.attributes.annotator,
        native.record.attributes.source,
        native.record.attributes.kind,
        want_annotations,
        writer_config,
    )?;
    Ok((bytes, loss))
}

#[cfg(feature = "pgnvault")]
fn canonical_loss(
    native: &NativeRecord,
    want_annotations: bool,
    strict: bool,
) -> Result<CanonicalLossReport, RecordError> {
    let unrep = if want_annotations { native.coverage.unrepresented_items } else { 0 };
    let unres = if want_annotations { native.coverage.unresolved_attachments } else { 0 };
    if strict && (unrep > 0 || unres > 0) {
        return Err(RecordError::Unsupported(
            "strict canonical export rejected ChessBase-only non-PGN annotations or unresolved attachments",
        ));
    }
    Ok(CanonicalLossReport {
        affected_games: u64::from(unrep > 0 || unres > 0),
        unrepresented_items: unrep,
        unresolved_attachments: unres,
    })
}

#[cfg(feature = "pgnvault")]
fn format_game_owned(
    mut game: Game,
    mut annotator: Option<String>,
    mut source: Option<String>,
    kind: RecordKind,
    want_annotations: bool,
    writer_config: CanonicalWriterConfig,
) -> Result<Vec<u8>, RecordError> {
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

    // Edwards 1994 PGN Section 8.1.1.7 only permits "1-0", "0-1", "1/2-1/2", or "*" in
    // the STR `Result` tag (never "?"). ChessBase records with no stored result decode to
    // `Fact::Missing` in `NativeRecord`; emit `"*"` to match Edwards 1994 and movetext.
    if game.header.result == chessdb::metadata::Fact::Missing {
        game.header.result = chessdb::metadata::Fact::Value(chessdb::metadata::Score::Unfinished);
    }

    // Normalize CBH unknown/empty strings to `None` so PgnVault emits exact STR `"?"`
    // sentinels without rejecting CBH records that stored literal "?" or empty text.
    sanitize_pgn_str_sentinel(&mut game.header.event.name);
    sanitize_pgn_str_sentinel(&mut game.header.site.name);
    sanitize_pgn_str_sentinel(&mut game.header.round);
    sanitize_pgn_str_sentinel(&mut game.header.white.name);
    sanitize_pgn_str_sentinel(&mut game.header.black.name);
    sanitize_optional_empty(&mut game.header.eco);

    sanitize_optional_empty(&mut annotator);
    sanitize_optional_empty(&mut source);

    // Identical attribute construction to PgnVault's format_game_canonical,
    // but move the normalized game into the record instead of cloning it again.
    let mut attributes = RecordAttributes::authored(&game)?;
    attributes.kind = kind;
    attributes.annotator = annotator;
    attributes.source = source;
    let record = PlayableRecord { game, attributes };
    pgnvault_driver::format_playable_record_canonical(&record, writer_config)
}

/// Convenience wrapper around [`format_native_record_canonical_with_report`] returning only
/// the canonical PGN bytes. Callers that use non-strict mode (`strict = false`) and need
/// explicit omitted-annotation counts should call [`format_native_record_canonical_with_report`].
#[cfg(feature = "pgnvault")]
pub fn format_native_record_canonical(
    native: &NativeRecord,
    want_annotations: bool,
    strict: bool,
    writer_config: CanonicalWriterConfig,
) -> Result<Vec<u8>, RecordError> {
    format_native_record_canonical_with_report(native, want_annotations, strict, writer_config).map(|(bytes, _)| bytes)
}
