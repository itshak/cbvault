//! Direct native logical record reading; no destination-engine or PGN dependency.
use crate::bridge::Database;
use chessdb::{query, record::*};
use std::path::Path;
/// Canonical metadata available from the same native record, without a second
/// open or header lookup. Format-specific result/eco codes are not preserved
/// by the mainline projection.
#[derive(Clone, Debug)]
struct NativeMetadata {
    pub date: PartialDate,
    pub white_elo: Fact<u32>,
    pub black_elo: Fact<u32>,
    pub result: Fact<Score>,
    pub eco: Option<String>,
    pub round: Option<String>,
}
fn metadata(h: crate::bridge::GameHeaderRef<'_>) -> NativeMetadata {
    let d = h.played_date();
    let scalar = crate::query::native::ScalarFacts(h);
    use chessdb::metadata::{MetadataView, PlayerSide, RatingKind};
    let (round, sub) = h.round();
    NativeMetadata {
        date: PartialDate {
            year: d.year(),
            month: (1..=12).contains(&d.month()).then_some(d.month()),
            day: (1..=31).contains(&d.day()).then_some(d.day()),
        },
        white_elo: scalar.rating(PlayerSide::White, RatingKind::ELO),
        black_elo: scalar.rating(PlayerSide::Black, RatingKind::ELO),
        result: chessdb::metadata::MetadataView::score(&crate::query::native::ScalarFacts(h)),
        eco: h.eco().pgn(),
        round: (round > 0).then(|| if sub > 0 { format!("{round}.{sub}") } else { round.to_string() }),
    }
}

/// Optional borrowed result projection. No move decoding, allocation, or
/// change to existing score-only query execution. Native codes remain
/// private evidence, and a forfeit does not establish that no play occurred.
pub fn score_facts(h: &crate::bridge::GameHeaderRef<'_>) -> chessdb::metadata::ScoreFacts {
    use chessdb::metadata::{MetadataView, ScoreFacts};
    let scalar = crate::query::native::ScalarFacts(*h);
    ScoreFacts { score: scalar.score(), award_method: scalar.award_method() }
}

/// Body kind is independent of deletion status. Unknown kinds are never
/// converted into live games.
pub fn record_kind(h: &crate::bridge::GameHeaderRef<'_>) -> records::RecordKind {
    use cbvault_format::game::RecordKind as Native;
    match h.kind() {
        Native::Game => records::RecordKind::Game,
        Native::Analysis => records::RecordKind::Analysis,
        Native::Text => records::RecordKind::GuidingText,
        Native::Unknown(_) => records::RecordKind::NonPlayable,
    }
}

/// Observable coverage of the current logical projection. Counts describe
/// native items, not a claim of lossless ChessBase round-trip.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NativeCoverage {
    /// Number of native annotation facts observed.
    pub source_items: u64,
    /// Native text facts represented in the logical game.
    pub text_items: u64,
    /// Native symbol facts represented as NAG values.
    pub symbol_items: u64,
    /// Native facts without a logical representation.
    pub unrepresented_items: u64,
    /// Counts of unrepresented native facts by code.
    pub unsupported_codes: std::collections::BTreeMap<u16, u64>,
    /// Facts whose stored move could not be resolved.
    pub unresolved_attachments: u64,
    /// Record-level text stored as initial comments.
    pub record_text_relocated: u64,
    /// Text facts whose language label was not retained.
    pub language_labels_not_stored: u64,
    /// Symbol facts whose distinct native roles were not retained.
    pub symbol_roles_not_stored: u64,
    /// Text facts decoded using a non-UTF-8 fallback.
    pub text_decoding_fallback: u64,
    /// This logical schema does not represent all native header/entity facts.
    pub metadata_coverage_incomplete: bool,
}
impl NativeCoverage {
    /// Combine coverage from disjoint delivered records.
    pub fn accumulate(&mut self, other: &Self) {
        self.source_items += other.source_items;
        self.text_items += other.text_items;
        self.symbol_items += other.symbol_items;
        self.unrepresented_items += other.unrepresented_items;
        self.unresolved_attachments += other.unresolved_attachments;
        self.record_text_relocated += other.record_text_relocated;
        self.language_labels_not_stored += other.language_labels_not_stored;
        self.symbol_roles_not_stored += other.symbol_roles_not_stored;
        self.text_decoding_fallback += other.text_decoding_fallback;
        self.metadata_coverage_incomplete |= other.metadata_coverage_incomplete;
        for (&code, &n) in &other.unsupported_codes {
            *self.unsupported_codes.entry(code).or_default() += n;
        }
    }
}
impl chessdb::read::ProjectionCoverage for NativeCoverage {
    fn summary(&self) -> chessdb::read::CoverageSummary {
        chessdb::read::CoverageSummary::NativeSource {
            observed: self.source_items,
            text: self.text_items,
            symbols: self.symbol_items,
            omitted: self.unrepresented_items,
            unresolved_attachments: self.unresolved_attachments,
            relocated_text: self.record_text_relocated,
            language_labels_omitted: self.language_labels_not_stored,
            symbol_roles_omitted: self.symbol_roles_not_stored,
            decoding_fallback: self.text_decoding_fallback,
            metadata_incomplete: self.metadata_coverage_incomplete,
        }
    }
}
/// A canonical playable projection with the full native coverage receipt.
pub type NativeRecord = chessdb::read::ReadRecord<NativeCoverage>;
fn format_error(e: cbvault_format::error::Error) -> Error {
    use cbvault_format::error::Error as F;
    match e {
        F::Io { .. } => Error::Io(e.to_string()),
        F::MissingFile { .. } => Error::Unavailable(e.to_string()),
        F::NoSuchGame { .. } => Error::NotFound,
        F::WrongPassword { .. } => Error::Invalid(e.to_string()),
        _ => Error::Corrupt(e.to_string()),
    }
}
fn native_error(e: crate::query::NativeQueryError) -> Error {
    use crate::query::NativeQueryError as N;
    match e {
        N::Contract(e) => e.into(),
        N::Database(e) => format_error(e),
        N::Logical(e) => e,
    }
}
impl From<crate::query::NativeQueryError> for Error {
    fn from(e: crate::query::NativeQueryError) -> Self {
        native_error(e)
    }
}
fn line_at_mut<'a>(mut line: &'a mut Line, path: &[u32]) -> Option<&'a mut Line> {
    if !path.len().is_multiple_of(2) {
        return None;
    }
    for pair in path.as_chunks::<2>().0 {
        line = line.moves.get_mut(pair[0] as usize)?.alternatives.get_mut(pair[1] as usize)?;
    }
    Some(line)
}
fn native_node(word: u16) -> Node {
    Node { word, annotation: Annotation { before: vec![], after: vec![], nags: vec![] }, alternatives: vec![] }
}
/// Reusable scratch independent of the source handle. A scratch value cannot
/// accidentally redirect an operation to a different database.
#[derive(Default)]
pub struct LogicalScratch {
    moves: crate::bridge::GameBuf,
    annotations: Vec<u8>,
}
/// Reusable per-record reader; all native traversal and annotation
/// attachment resolution occurs without PGN serialization or parsing.
pub struct NativeRecordReader<'db> {
    db: &'db Database,
    scratch: LogicalScratch,
}
impl<'db> NativeRecordReader<'db> {
    /// Create a reader with reusable per-record scratch buffers.
    pub fn new(db: &'db Database) -> Self {
        Self { db, scratch: LogicalScratch::default() }
    }
    /// Decode one playable record and its coverage using the existing scratch.
    pub fn read(&mut self, id: GameId, cancel: &Cancel) -> Result<NativeRecord> {
        self.scratch.read(self.db, id, cancel)
    }
}
impl LogicalScratch {
    pub(crate) fn read(&mut self, db: &Database, id: GameId, cancel: &Cancel) -> Result<NativeRecord> {
        cancel.check()?;
        let id = u32::try_from(id).map_err(|_| Error::NotFound)?;
        if id == 0 || id > db.records() {
            return Err(Error::NotFound);
        }
        use crate::bridge::AnnotationAttachment;
        use cbvault_format::game::{
            Player,
            annotations::{Annotation as A, language},
        };
        use records::*;
        use std::collections::BTreeMap;

        let h = db.header_ref(id).map_err(format_error)?;
        let kind = record_kind(&h);
        if h.is_deleted() || !matches!(kind, RecordKind::Game | RecordKind::Analysis) {
            return Err(Error::Invalid("native record is not playable".into()));
        }
        let mut meta = db.metadata_for_header(&h).map_err(format_error)?;
        let d = meta.played_date;
        let month = (d.month() != 0).then_some(d.month());
        let day = (d.day() != 0).then_some(d.day());
        if (d.year() == 0 && (month.is_some() || day.is_some()))
            || (d.year() != 0 && !(query::PartialDate { year: d.year(), month, day }).valid())
        {
            return Err(Error::Corrupt(format!("native record {id}: invalid calendar date")));
        }
        let cancelled = || cancel.check().is_err();
        let c = query::Cancellation(Some(&cancelled));
        let mut alternatives = BTreeMap::new();
        let mut words = 0usize;
        let mut path_bytes = 0usize;
        let mut mainline = None;
        let board = db
            .visit_record_lines_for_header(
                h,
                &mut self.moves,
                |path, line| {
                    let bad = |why| cbvault_format::error::Error::corrupt(db.base(), 0, why);
                    words = words.checked_add(line.len()).ok_or_else(|| bad("record move limit"))?;
                    path_bytes = path_bytes.checked_add(path.len() * 4 + 64).ok_or_else(|| bad("record path limit"))?;
                    if words > 1_000_000
                        || path_bytes > 16 * 1024 * 1024
                        || path.len() > 256
                        || !path.len().is_multiple_of(2)
                        || (!path.is_empty() && line.is_empty())
                    {
                        return Err(bad("record tree resource limit or empty variation"));
                    }
                    let owned = Line { initial_comments: vec![], moves: line.moves().map(native_node).collect() };
                    if path.is_empty() {
                        if mainline.replace(owned).is_some() {
                            return Err(bad("duplicate mainline"));
                        }
                    } else if alternatives.insert(path.to_vec(), owned).is_some() {
                        return Err(bad("duplicate variation path"));
                    }
                    Ok(())
                },
                c,
            )
            .map_err(native_error)?;
        let line = mainline.ok_or_else(|| Error::Corrupt("missing mainline".into()))?;
        let start_bytes = board.to_board96().map_err(|e| Error::Corrupt(e.to_string()))?;
        // Board96 equality is unchanged, including clocks and variant.
        // The standard bytes are immutable and need not be re-encoded
        // for every owned record.
        static STANDARD: std::sync::OnceLock<[u8; 96]> = std::sync::OnceLock::new();
        let standard = STANDARD
            .get_or_init(|| cbvault_chess::start::standard_board().to_board96().expect("canonical standard board"));
        let start = if &start_bytes == standard { Start::Standard } else { Start::Board96(start_bytes.to_vec()) };
        let named = |s: String| (!s.is_empty()).then_some(s);
        let entity = |name: Option<String>| Entity { id: None, name: name.and_then(named) };
        let player = |p: &Player| {
            if p.last.is_empty() { p.first.clone() } else { p.pgn() }
        };
        let source = meta.source.take().and_then(|s| named(s.title));
        let annotator = meta.annotator.take().and_then(named);
        let flags = if h.as_twocbh().is_some() { meta.tournament.as_ref().map(|t| t.event_type) } else { None };
        // Only logical exchange pays for these optional facts. Header-only
        // search and native game decoding keep their existing paths.
        use chessdb::metadata::{AdditionalMetadata, CountUnit};
        let event_date = meta.tournament.as_ref().map_or(Fact::Missing, |t| {
            let d = t.start;
            chessdb::metadata::date_fact(
                (d.year() != 0).then_some(d.year()),
                (d.month() != 0).then_some(d.month()),
                (d.day() != 0).then_some(d.day()),
            )
        });
        let reported = chessdb::metadata::MetadataView::reported_count(
            &crate::query::native::ScalarFacts(h),
            CountUnit::FullMoves,
        );
        let additional = Box::new(AdditionalMetadata {
            event_date,
            award_method: score_facts(&h).award_method,
            counts: [Fact::Unsupported, reported],
            ..Default::default()
        });
        let (event, site) = meta.tournament.take().map(|t| (named(t.title), named(t.place))).unwrap_or_default();
        let m = metadata(h);
        let mut tags = std::collections::BTreeMap::new();
        if let Some(title) = meta.analysis_title.take().filter(|t| !t.is_empty()) {
            tags.insert("AnalysisTitle".into(), title);
        }
        let header = Header {
            id: GameId(u64::from(id)),
            white: entity(meta.white.as_ref().map(player)),
            black: entity(meta.black.as_ref().map(player)),
            event: entity(event),
            site: entity(site),
            date: m.date,
            white_elo: m.white_elo,
            black_elo: m.black_elo,
            result: m.result,
            eco: m.eco,
            round: m.round,
            tags,
            mainline_plies: u32::try_from(line.moves.len()).map_err(|_| Error::Invalid("ply overflow".into()))?,
        };
        let mut game = Game { header, start, line };
        // Lexicographic path order ensures parents and earlier siblings precede children.
        for (path, line) in alternatives {
            cancel.check()?;
            let (anchor, ordinal) = path[path.len() - 2..].split_at(1);
            let parent = line_at_mut(&mut game.line, &path[..path.len() - 2])
                .ok_or_else(|| Error::Corrupt("missing variation parent".into()))?;
            let node = parent
                .moves
                .get_mut(anchor[0] as usize)
                .ok_or_else(|| Error::Corrupt("variation anchor outside line".into()))?;
            if node.alternatives.len() != ordinal[0] as usize {
                return Err(Error::Corrupt("noncontiguous alternative ordinal".into()));
            }
            node.alternatives.push(line);
        }
        let mut coverage = NativeCoverage { metadata_coverage_incomplete: true, ..Default::default() };
        let mut retained_bytes = 0usize;
        let observed = db
            .visit_resolved_annotation_facts_for_header(
                &h,
                &mut self.annotations,
                |fact, target| {
                    use query::QueryError as Q;
                    coverage.source_items += 1;
                    if coverage.source_items > 1_000_000 {
                        return Err(Q::ResourceLimit.into());
                    }
                    retained_bytes = retained_bytes.checked_add(64).ok_or(Q::ResourceLimit)?;
                    if retained_bytes > 64 * 1024 * 1024 {
                        return Err(Q::ResourceLimit.into());
                    }
                    let code = match fact.annotation {
                        A::Text { before, .. } => {
                            if before {
                                0x82
                            } else {
                                2
                            }
                        }
                        A::Symbols { .. } => 3,
                        A::Squares(_) => 4,
                        A::Arrows(_) => 5,
                        A::Other { code, .. } => code,
                    };
                    if matches!(fact.attachment, AnnotationAttachment::StoredMove(_)) && target.is_none() {
                        coverage.unresolved_attachments += 1;
                        coverage.unrepresented_items += 1;
                        *coverage.unsupported_codes.entry(code).or_default() += 1;
                        return Ok(());
                    }
                    let node = if let Some(m) = target {
                        let line = line_at_mut(&mut game.line, &m.variation)
                            .ok_or(Q::Undecodable("annotation variation path"))?;
                        let node = line
                            .moves
                            .get_mut(m.local_index as usize)
                            .ok_or(Q::Undecodable("annotation local index"))?;
                        if node.word != m.word {
                            return Err(Q::Undecodable("annotation move identity").into());
                        }
                        Some(node)
                    } else {
                        None
                    };
                    match (fact.annotation, node) {
                        (A::Text { before, language: lang, text }, node) => {
                            let text = cbvault_format::game::annotations::comment_bytes(text, db.legacy_codepage());
                            retained_bytes =
                                retained_bytes.checked_add(text.len().saturating_mul(3)).ok_or(Q::ResourceLimit)?;
                            if retained_bytes > 64 * 1024 * 1024 {
                                return Err(Q::ResourceLimit.into());
                            }
                            if lang != language::ANY {
                                coverage.language_labels_not_stored += 1;
                            }
                            if std::str::from_utf8(text).is_err() {
                                coverage.text_decoding_fallback += 1;
                            }
                            let text = db.legacy_codepage().utf8_or(text);
                            if let Some(n) = node {
                                if before {
                                    n.annotation.before.push(text);
                                } else {
                                    n.annotation.after.push(text);
                                }
                            } else {
                                game.line.initial_comments.push(text);
                                coverage.record_text_relocated += 1;
                            }
                            coverage.text_items += 1;
                        }
                        (A::Symbols { on_move, on_position, prefix }, Some(n)) => {
                            for nag in [prefix, on_move, on_position] {
                                if nag != 0 {
                                    n.annotation.nags.push(u16::from(nag));
                                }
                            }
                            coverage.symbol_roles_not_stored +=
                                u64::from(on_move != 0 || on_position != 0 || prefix != 0);
                            coverage.symbol_items += 1;
                        }
                        _ => {
                            coverage.unrepresented_items += 1;
                            *coverage.unsupported_codes.entry(code).or_default() += 1;
                        }
                    }
                    Ok(())
                },
                c,
            )
            .map_err(native_error)?;
        let expected = match observed {
            crate::bridge::AnnotationRead::Absent => 0,
            crate::bridge::AnnotationRead::Present(n) => u64::from(n),
        };
        if coverage.source_items != expected
            || coverage.text_items + coverage.symbol_items + coverage.unrepresented_items != expected
        {
            return Err(Error::Corrupt("annotation coverage accounting".into()));
        }
        let parts = |p: Player| NameParts { last: named(p.last), first: named(p.first) };
        let names =
            [meta.white.take().map(parts).unwrap_or_default(), meta.black.take().map(parts).unwrap_or_default()];
        use crate::query::native::{ScalarFacts, native_time_controls};
        use chessdb::metadata::{Fact, MetadataView, ProvenanceSchema, SourceProvenance};
        let scalar = ScalarFacts(h);
        // Schema record-facts revision 1: mask, native game ID (LE u64),
        // result byte, ECO (LE u16), event flags. Absent fields zero-filled.
        // The source slot is separately scoped in SourceProvenance.
        let mut evidence = [0u8; 13];
        evidence[0] = 0b0110;
        if let Some(id) = meta.game_id {
            evidence[0] |= 1;
            evidence[1..9].copy_from_slice(&id.to_le_bytes());
        }
        evidence[9] = meta.result.field();
        evidence[10..12].copy_from_slice(&meta.eco.field().to_le_bytes());
        if let Some(flags) = flags {
            evidence[0] |= 8;
            evidence[12] = flags;
        }
        static SCHEMA: ProvenanceSchema = ProvenanceSchema::new("io.github.itshak.cbvault", "record-facts", 1);
        let provenance = SourceProvenance::from_static(&SCHEMA, Some(GameId(u64::from(id))), &evidence)?;
        let positive = |x: i32| u32::try_from(x).ok().filter(|&n| n > 0);
        let attributes = RecordAttributes {
            kind,
            names,
            author: meta.author.take().map(parts),
            annotator,
            source,
            eco: scalar.eco_code(),
            chess960: board.is_chess960(),
            round: positive(meta.round.0),
            subround: positive(meta.round.1),
            time_controls: native_time_controls(flags.map_or(Fact::Missing, Fact::Value)),
            provenance: Some(provenance),
            additional: Some(additional),
        };
        attributes.validate_playable(&game)?;
        projection::validate_game(&game, cancel)?;
        Ok(NativeRecord {
            record: PlayableRecord { game, attributes },
            coverage,
            state: chessdb::lifecycle::RecordState::Active,
        })
    }
}

/// Read one native playable slot directly, with explicit coverage.
impl Database {
    /// Read a canonical owned playable record, with mandatory native projection coverage.
    pub fn playable_record(&self, id: GameId, cancel: &Cancel) -> Result<NativeRecord> {
        NativeRecordReader::new(self).read(id, cancel)
    }
}

/// Complete catalogue counts, shared with other native drivers.
pub use chessdb::read::RecordCatalogue as NativeCatalogue;
/// Visit eligible native slots without assigning dense IDs to holes, deleted
/// records or guiding texts. A caller that needs the full record catalogue
/// can separately use header_ref/record_kind for non-playable identities.
pub fn stream_playable_records(
    path: &Path,
    scope: records::Eligibility,
    cancel: &Cancel,
    visit: impl FnMut(NativeRecord) -> Result<()>,
) -> Result<NativeCatalogue> {
    if scope == records::Eligibility::GuidingTexts {
        return Err(Error::Unsupported("guiding text has no playable body"));
    }
    let db = Database::open(path).map_err(format_error)?;
    use chessdb::read::VisitError;
    stream_open_database(&db, scope, cancel, visit).map_err(|e| match e {
        VisitError::Request(e) | VisitError::Driver(e) | VisitError::Visitor(e) => e,
    })
}

pub(crate) fn stream_open_database<V>(
    db: &Database,
    scope: records::Eligibility,
    cancel: &Cancel,
    mut visit: impl FnMut(NativeRecord) -> std::result::Result<(), V>,
) -> std::result::Result<NativeCatalogue, chessdb::read::VisitError<Error, V>> {
    use chessdb::read::VisitError;
    if !matches!(
        scope,
        records::Eligibility::Games | records::Eligibility::Analysis | records::Eligibility::GamesAndAnalysis
    ) {
        return Err(VisitError::Request(Error::Unsupported("requested scope has no playable body stream")));
    }
    cancel.check().map_err(VisitError::Driver)?;
    let mut reader = NativeRecordReader::new(db);
    let mut catalogue = NativeCatalogue::default();
    for id in 1..=db.records() {
        cancel.check().map_err(VisitError::Driver)?;
        let h = db.header_ref(id).map_err(format_error).map_err(VisitError::Driver)?;
        let kind = record_kind(&h);
        let state = if h.is_deleted() {
            chessdb::lifecycle::RecordState::MarkedDeleted
        } else {
            chessdb::lifecycle::RecordState::Active
        };
        catalogue.observe_state(Some(kind), state).map_err(VisitError::Driver)?;
        if state == chessdb::lifecycle::RecordState::Active && scope.accepts(kind) {
            visit(reader.read(GameId::from(id), cancel).map_err(VisitError::Driver)?).map_err(VisitError::Visitor)?;
            catalogue.delivered().map_err(VisitError::Driver)?;
        }
    }
    cancel.check().map_err(VisitError::Driver)?;
    Ok(catalogue)
}
