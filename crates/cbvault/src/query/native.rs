//! Native ChessDB query execution over classic CBH and 2CBH databases.
//! Header-first execution, selective native replay and borrowed annotation facts.
use super::manoeuvre::{Compiled as Manoeuvres, Tactical};
use super::names::{self, EntityPart, EntityTruthMap, FoldedTable, Table};
use crate::bridge::{
    Database, GameHeaderRef,
    search::{HeaderPredicate, ranges_sized, visit_query_records_with_scratch},
};
use cbvault_format::{
    error::Error,
    game::{Eco, Head, ROUND_TEXT_BYTES, RecordKind, round_text},
};
use chessdb::query as q;
use std::{
    collections::hash_map::RandomState,
    hash::BuildHasher,
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

/// Preserve underlying native read errors, alongside portable query errors.
#[derive(Debug)]
#[non_exhaustive]
pub enum NativeQueryError {
    /// Portable validation, capability, cancellation or cursor error.
    Contract(q::QueryError),
    /// Underlying native reader failure, preserving native details.
    Database(Error),
    /// Canonical owned-record or scoped read error.
    Logical(chessdb::record::Error),
}
impl From<q::QueryError> for NativeQueryError {
    fn from(e: q::QueryError) -> Self {
        Self::Contract(e)
    }
}
impl From<Error> for NativeQueryError {
    fn from(e: Error) -> Self {
        Self::Database(e)
    }
}
impl From<chessdb::record::Error> for NativeQueryError {
    fn from(e: chessdb::record::Error) -> Self {
        Self::Logical(e)
    }
}
impl chessdb::read::ClassifiedError for NativeQueryError {
    fn kind(&self) -> chessdb::read::ErrorKind {
        use chessdb::read::{ClassifiedError, ErrorKind as K};
        match self {
            Self::Contract(e) => ClassifiedError::kind(e),
            Self::Logical(e) => ClassifiedError::kind(e),
            Self::Database(e) => match e {
                Error::Io { .. } => K::Io,
                Error::MissingFile { .. } => K::Unavailable,
                Error::Corrupt { .. } | Error::Truncated { .. } | Error::Move { .. } => K::Corrupt,
                Error::WrongPassword { .. } => K::Invalid,
                Error::NoSuchGame { .. } => K::Missing,
            },
        }
    }
}
impl std::fmt::Display for NativeQueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Contract(e) => write!(f, "{e}"),
            Self::Database(e) => write!(f, "{e}"),
            Self::Logical(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for NativeQueryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Contract(e) => Some(e),
            Self::Database(e) => Some(e),
            Self::Logical(e) => Some(e),
        }
    }
}
pub(super) type Result<T> = std::result::Result<T, NativeQueryError>;

fn new_diagnostics(header_only: bool) -> chessdb_exec::query::ExecutionDiagnostics {
    let mut d = chessdb_exec::query::ExecutionDiagnostics::default();
    d.header_only = header_only;
    d.annotation_payload_records = Some(0);
    d.annotation_topology_records = Some(0);
    d
}
/// Supported metadata fields, scope and sorts for this execution slice.
pub struct NativeCapabilities {
    twocbh: bool,
    witnesses: bool,
}
// New attack and combined lane only. The published manoeuvre coordinator
// and replay function stay verbatim after measured x64 regressions when
// sharing these paths. Keep range/cancellation/error/retention semantics
// identical; differential tests cover both lanes.
macro_rules! replay_selected_records {
    ($db:expr, $ids:expr, $retain:expr, $cancel:expr, $header:ident => $test:expr) => {{
        let mut header_bytes = Vec::new();
        let mut found = Vec::new();
        let mut count = 0u64;
        let mut rest = $ids;
        while let (Some(&lo), Some(&end)) = (rest.first(), rest.last()) {
            $cancel.check()?;
            let hi = lo.saturating_add(4095).min(end);
            let (now, later) = rest.split_at(rest.partition_point(|&id| id <= hi));
            rest = later;
            let mut error = None;
            let (_, complete) = visit_query_records_with_scratch(
                $db,
                lo,
                hi,
                &mut header_bytes,
                &Selected(now),
                || $cancel.check().is_err(),
                |$header| match $test {
                    Ok(matched) => {
                        if matched {
                            count += 1;
                            if $retain.is_none_or(|n| found.len() < n) {
                                found.push($header.id());
                            }
                        }
                        true
                    }
                    Err(e) => {
                        error = Some(e);
                        false
                    }
                },
            )?;
            if let Some(e) = error {
                return Err(e);
            }
            $cancel.check()?;
            if !complete {
                return Err(q::QueryError::Backend("native query execution").into());
            }
        }
        Ok((found, count))
    }};
}

impl q::Capabilities for NativeCapabilities {
    fn eco_scheme(&self, scheme: q::EcoScheme) -> bool {
        scheme == q::EcoScheme::ChessBase
    }
    fn record_atom(&self, atom: &q::RecordAtom) -> bool {
        matches!(
            atom,
            q::RecordAtom::Metadata(_)
                | q::RecordAtom::Annotation(_)
                | q::RecordAtom::Exists(_)
                | q::RecordAtom::Terminal(_)
        )
    }
    fn board_atom(&self, atom: &q::BoardAtom) -> bool {
        matches!(
            atom,
            q::BoardAtom::Exact(_)
                | q::BoardAtom::Material(_)
                | q::BoardAtom::Fragment(_)
                | q::BoardAtom::RoleCount { .. }
                | q::BoardAtom::PawnMask { .. }
        )
    }
    fn variation_scope(&self, scope: q::VariationScope) -> bool {
        matches!(scope, q::VariationScope::Mainline | q::VariationScope::AllVariations)
    }
    fn projection(&self, projection: q::Projection) -> bool {
        if self.witnesses {
            matches!(projection, q::Projection::FirstWitnessPerClause | q::Projection::AllWitnesses)
        } else {
            projection == q::Projection::Ids
        }
    }
    fn annotation_inventory(&self) -> q::annotation::Inventory {
        q::annotation::Inventory::NativeSource
    }

    fn annotation(&self, p: &q::annotation::Predicate) -> bool {
        use q::annotation::{Criterion, Kind, Scope};
        matches!(p.scope, Scope::Any | Scope::Record | Scope::MainlineMove | Scope::VariationMove)
            && match &p.criterion {
                Criterion::Any | Criterion::Text { .. } | Criterion::WholeWord(_) | Criterion::Symbol(_) => true,
                Criterion::Kind(k) => matches!(
                    k,
                    Kind::Text
                        | Kind::Symbol
                        | Kind::ColoredSquare
                        | Kind::ColoredArrow
                        | Kind::Training
                        | Kind::Multimedia
                        | Kind::PawnStructure
                        | Kind::PiecePath
                        | Kind::CriticalPosition
                        | Kind::Medal
                        | Kind::Clock
                        | Kind::Evaluation
                ),
                _ => false,
            }
    }

    fn field(&self, f: q::Field) -> bool {
        if let q::Field::Rating(_, kind) = f {
            return kind == q::RatingKind::ELO;
        }
        // A classic header stores a capped move count, not exact plies.
        // Do not label that value as shared MainlinePlies.
        (self.twocbh
            && matches!(
                f,
                q::Field::TimeControl | q::Field::Text(q::TextField::AnalysisTitle | q::TextField::AnalysisAuthor)
            ))
            || matches!(
                f,
                q::Field::Text(
                    q::TextField::White
                        | q::TextField::Black
                        | q::TextField::WhiteLastName
                        | q::TextField::WhiteFirstName
                        | q::TextField::BlackLastName
                        | q::TextField::BlackFirstName
                        | q::TextField::Event
                        | q::TextField::Site
                        | q::TextField::Eco
                        | q::TextField::Round
                        | q::TextField::Annotator
                        | q::TextField::Source
                ) | q::Field::Number(q::NumberField::Year)
                    | q::Field::EcoCode
                    | q::Field::Date
                    | q::Field::Score
                    | q::Field::AwardMethod
                    | q::Field::ReportedCount(q::CountUnit::FullMoves)
            )
    }
    fn eligibility(&self, s: q::Eligibility) -> bool {
        matches!(
            s,
            q::Eligibility::Games
                | q::Eligibility::Analysis
                | q::Eligibility::GamesAndAnalysis
                | q::Eligibility::GuidingTexts
        )
    }
    fn sort(&self, s: q::Sort) -> bool {
        matches!(
            s,
            q::Sort::Id
                | q::Sort::YearAscending
                | q::Sort::YearDescending
                | q::Sort::WhiteEloDescending
                | q::Sort::BlackEloDescending
                | q::Sort::StrongestDescending
                | q::Sort::DateAscending
                | q::Sort::DateDescending
        )
    }
}
#[derive(Clone, Copy)]
enum EntitySlot {
    White,
    Black,
    Tournament,
    Annotator,
    Source,
    AnalysisAuthor,
}
impl EntitySlot {
    #[inline]
    fn id<H: Head>(self, h: H) -> i64 {
        match self {
            Self::White => {
                if h.kind() == RecordKind::Game {
                    h.white()
                } else {
                    -1
                }
            }
            Self::Black => {
                if h.kind() == RecordKind::Game {
                    h.black()
                } else {
                    -1
                }
            }
            Self::Tournament => h.tournament(),
            Self::Annotator => h.annotator(),
            Self::Source => h.source(),
            Self::AnalysisAuthor => {
                if h.kind() == RecordKind::Analysis && !h.classic_move_count() {
                    h.other().map_or(-1, |(_, author)| author)
                } else {
                    -1
                }
            }
        }
    }
}

enum NativeMetaOp<'db> {
    Entity { slot: EntitySlot, map: EntityTruthMap<'db> },
    EcoText(chessdb::text::Needle),
    EcoTextPresence(bool),
    RoundText(chessdb::text::Needle),
    RoundTextPresence(bool),
    Date(chessdb::metadata::CompiledDateRange),
    Year(Option<u32>, Option<u32>),
    Rating(q::PlayerSide, Option<u32>, Option<u32>),
    RatingPair(q::RatingRelation, q::Range),
    EcoRange(q::EcoRange),
    Score(q::Score),
    AwardMethod(q::AwardMethod),
    ReportedCount(Option<u32>, Option<u32>),
    TimeControl(&'db std::collections::BTreeMap<i64, u8>, q::TimeControl),
    TimeControlPresence(&'db std::collections::BTreeMap<i64, u8>, bool),
    ScalarPresence(q::Field, bool),
}

impl<'db> NativeMetaOp<'db> {
    fn entity_target(field: q::TextField) -> Option<(Table, EntitySlot, EntityPart)> {
        Some(match field {
            q::TextField::White => (Table::Player, EntitySlot::White, EntityPart::Combined),
            q::TextField::Black => (Table::Player, EntitySlot::Black, EntityPart::Combined),
            q::TextField::WhiteLastName => (Table::Player, EntitySlot::White, EntityPart::First),
            q::TextField::WhiteFirstName => (Table::Player, EntitySlot::White, EntityPart::Second),
            q::TextField::BlackLastName => (Table::Player, EntitySlot::Black, EntityPart::First),
            q::TextField::BlackFirstName => (Table::Player, EntitySlot::Black, EntityPart::Second),
            q::TextField::AnalysisAuthor => (Table::Player, EntitySlot::AnalysisAuthor, EntityPart::Combined),
            q::TextField::Event => (Table::Tournament, EntitySlot::Tournament, EntityPart::First),
            q::TextField::Site => (Table::Tournament, EntitySlot::Tournament, EntityPart::Second),
            q::TextField::Annotator => (Table::Annotator, EntitySlot::Annotator, EntityPart::Combined),
            q::TextField::Source => (Table::Source, EntitySlot::Source, EntityPart::First),
            _ => return None,
        })
    }

    fn compile(
        db: &'db Database,
        m: &q::MetadataAtom,
        caps: &NativeCapabilities,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Self> {
        use q::Capabilities;
        if !m.fields().all(|f| caps.field(f)) {
            return Err(q::QueryError::Unsupported("metadata field").into());
        }
        let twocbh = db.entity_source().as_twocbh().is_some();
        Ok(match m {
            q::MetadataAtom::Text { field, mode, value } => {
                let needle =
                    chessdb::text::Needle::new(value, *mode).ok_or(q::QueryError::Invalid("empty text needle"))?;
                if let Some((table, slot, part)) = Self::entity_target(*field) {
                    let cached = names::cached(db, table, cancelled)?;
                    Self::Entity { slot, map: cached.compile_text(part, needle, twocbh) }
                } else {
                    match field {
                        q::TextField::Eco => Self::EcoText(needle),
                        q::TextField::Round => Self::RoundText(needle),
                        _ => return Err(q::QueryError::Unsupported("native header text field").into()),
                    }
                }
            }
            q::MetadataAtom::Number { field: q::NumberField::Year, min, max } => Self::Year(*min, *max),
            q::MetadataAtom::Number { .. } => return Err(q::QueryError::Unsupported("metadata field").into()),
            q::MetadataAtom::Date(r) => Self::Date(chessdb::metadata::CompiledDateRange::new(*r)?),
            q::MetadataAtom::Rating { side, kind: q::RatingKind::ELO, min, max } => Self::Rating(*side, *min, *max),
            q::MetadataAtom::Rating { .. } => return Err(q::QueryError::Unsupported("metadata field").into()),
            q::MetadataAtom::RatingPair { relation, range } => Self::RatingPair(*relation, *range),
            q::MetadataAtom::EcoRange(r) => Self::EcoRange(*r),
            q::MetadataAtom::Score(s) => Self::Score(*s),
            q::MetadataAtom::AwardMethod(a) => Self::AwardMethod(*a),
            q::MetadataAtom::ReportedCount { unit: q::CountUnit::FullMoves, min, max } => {
                Self::ReportedCount(*min, *max)
            }
            q::MetadataAtom::ReportedCount { .. } => return Err(q::QueryError::Unsupported("metadata field").into()),
            q::MetadataAtom::TimeControl(tc) => Self::TimeControl(names::tournament_flags(db, cancelled)?, *tc),
            q::MetadataAtom::Missing(f) | q::MetadataAtom::Present(f) => {
                let want = matches!(m, q::MetadataAtom::Present(_));
                match *f {
                    q::Field::Text(tf) => {
                        if let Some((table, slot, part)) = Self::entity_target(tf) {
                            let cached = names::cached(db, table, cancelled)?;
                            Self::Entity { slot, map: cached.compile_presence(part, want, twocbh) }
                        } else {
                            match tf {
                                q::TextField::Eco => Self::EcoTextPresence(want),
                                q::TextField::Round => Self::RoundTextPresence(want),
                                _ => return Err(q::QueryError::Unsupported("native header presence").into()),
                            }
                        }
                    }
                    q::Field::TimeControl => Self::TimeControlPresence(names::tournament_flags(db, cancelled)?, want),
                    other => Self::ScalarPresence(other, want),
                }
            }
            _ => return Err(q::QueryError::Unsupported("metadata atom").into()),
        })
    }

    #[inline]
    fn evaluate<H: Head>(&self, h: H) -> q::Result<q::Truth> {
        fn presence<T>(f: q::Fact<T>, want: bool) -> q::Result<q::Truth> {
            match f {
                q::Fact::Value(_) => Ok(q::Truth::known(want)),
                q::Fact::Missing => Ok(q::Truth::known(!want)),
                q::Fact::Undecodable => Err(q::QueryError::Undecodable("metadata presence")),
                q::Fact::Unsupported => Err(q::QueryError::Unsupported("metadata presence")),
            }
        }
        match self {
            Self::Entity { slot, map } => map.evaluate(slot.id(h)),
            Self::EcoText(needle) => match h.eco() {
                Eco::Code { code, .. } => {
                    let bytes = [b'a' + (code / 100) as u8, b'0' + (code / 10 % 10) as u8, b'0' + (code % 10) as u8];
                    let s = std::str::from_utf8(&bytes).unwrap_or("");
                    Ok(q::Truth::known(needle.matches_folded(s)))
                }
                Eco::None | Eco::Chess960(_) => Ok(q::Truth::Unknown),
                Eco::Invalid(_) => Err(q::QueryError::Undecodable("metadata field")),
            },
            Self::EcoTextPresence(want) => match h.eco() {
                Eco::Code { .. } => Ok(q::Truth::known(*want)),
                Eco::None | Eco::Chess960(_) => Ok(q::Truth::known(!*want)),
                Eco::Invalid(_) => Err(q::QueryError::Undecodable("metadata presence")),
            },
            Self::RoundText(needle) => {
                let mut buf = [0u8; ROUND_TEXT_BYTES];
                let (r, s) = h.round();
                let t = round_text(r, s, &mut buf);
                if t.is_empty() { Ok(q::Truth::Unknown) } else { Ok(q::Truth::known(needle.matches_folded(t))) }
            }
            Self::RoundTextPresence(want) => {
                let (r, _) = h.round();
                Ok(q::Truth::known(if r > 0 { *want } else { !*want }))
            }
            Self::Date(r) => {
                let d = h.played_date();
                r.evaluate_ymd(d.year(), d.month(), d.day())
            }
            Self::Year(min, max) => match q::MetadataView::number(&ScalarFacts(h), q::NumberField::Year) {
                q::Fact::Value(v) => Ok(q::Truth::known(min.is_none_or(|lo| v >= lo) && max.is_none_or(|hi| v <= hi))),
                q::Fact::Missing => Ok(q::Truth::Unknown),
                q::Fact::Undecodable => Err(q::QueryError::Undecodable("metadata field")),
                q::Fact::Unsupported => Err(q::QueryError::Unsupported("metadata field")),
            },
            Self::Rating(side, min, max) => {
                if h.kind() != RecordKind::Game {
                    return Ok(q::Truth::Unknown);
                }
                let (w, b) = h.elo();
                let n = match side {
                    q::PlayerSide::White => w,
                    q::PlayerSide::Black => b,
                };
                if n <= 0 {
                    Ok(q::Truth::Unknown)
                } else {
                    let v = n as u32;
                    Ok(q::Truth::known(min.is_none_or(|lo| v >= lo) && max.is_none_or(|hi| v <= hi)))
                }
            }
            Self::RatingPair(rel, range) => q::rating_pair(&ScalarFacts(h), *rel, *range),
            Self::EcoRange(range) => match q::MetadataView::eco_code(&ScalarFacts(h)) {
                q::Fact::Value(code) => q::eco_matches(code, *range),
                q::Fact::Missing => Ok(q::Truth::Unknown),
                q::Fact::Undecodable => Err(q::QueryError::Undecodable("ECO")),
                q::Fact::Unsupported => Err(q::QueryError::Unsupported("ECO")),
            },
            Self::Score(score) => match q::MetadataView::score(&ScalarFacts(h)) {
                q::Fact::Value(s) => Ok(q::Truth::known(s == *score)),
                q::Fact::Missing => Ok(q::Truth::Unknown),
                q::Fact::Undecodable => Err(q::QueryError::Undecodable("metadata field")),
                q::Fact::Unsupported => Err(q::QueryError::Unsupported("metadata field")),
            },
            Self::AwardMethod(method) => match q::MetadataView::award_method(&ScalarFacts(h)) {
                q::Fact::Value(a) => Ok(q::Truth::known(a == *method)),
                q::Fact::Missing => Ok(q::Truth::Unknown),
                q::Fact::Undecodable => Err(q::QueryError::Undecodable("metadata field")),
                q::Fact::Unsupported => Err(q::QueryError::Unsupported("metadata field")),
            },
            Self::ReportedCount(min, max) => {
                match q::MetadataView::reported_count(&ScalarFacts(h), q::CountUnit::FullMoves) {
                    q::Fact::Value(c) => c.matches(*min, *max),
                    q::Fact::Missing => Ok(q::Truth::Unknown),
                    q::Fact::Undecodable => Err(q::QueryError::Undecodable("reported count")),
                    q::Fact::Unsupported => Err(q::QueryError::Unsupported("reported count")),
                }
            }
            Self::TimeControl(map, tc) => {
                let tid = h.tournament();
                let flags = match map.get(&tid).copied() {
                    Some(v) => q::Fact::Value(v),
                    None if tid < 0 => q::Fact::Missing,
                    None => q::Fact::Undecodable,
                };
                match native_time_controls(flags) {
                    q::Fact::Value(set) => Ok(q::Truth::known(set.contains(*tc))),
                    q::Fact::Missing => Ok(q::Truth::Unknown),
                    q::Fact::Undecodable => Err(q::QueryError::Undecodable("metadata field")),
                    q::Fact::Unsupported => Err(q::QueryError::Unsupported("metadata field")),
                }
            }
            Self::TimeControlPresence(map, want) => {
                let tid = h.tournament();
                match map.get(&tid).copied() {
                    Some(_) => Ok(q::Truth::known(*want)),
                    None if tid < 0 => Ok(q::Truth::known(!*want)),
                    None => Err(q::QueryError::Undecodable("metadata presence")),
                }
            }
            Self::ScalarPresence(field, want) => {
                let view = ScalarFacts(h);
                match *field {
                    q::Field::EcoCode => match q::MetadataView::eco_code(&view) {
                        q::Fact::Value(c) if !q::eco_valid(c) => Err(q::QueryError::Undecodable("ECO")),
                        f => presence(f, *want),
                    },
                    q::Field::Date => presence(q::MetadataView::date(&view), *want),
                    q::Field::Rating(side, kind) => presence(q::MetadataView::rating(&view, side, kind), *want),
                    q::Field::ReportedCount(unit) => presence(q::MetadataView::reported_count(&view, unit), *want),
                    q::Field::Score => presence(q::MetadataView::score(&view), *want),
                    q::Field::AwardMethod => presence(q::MetadataView::award_method(&view), *want),
                    q::Field::Number(nf) => presence(q::MetadataView::number(&view, nf), *want),
                    _ => Err(q::QueryError::Unsupported("metadata field")),
                }
            }
        }
    }
}

fn expr_any_atom(e: &q::Expr<q::RecordAtom>, f: &mut impl FnMut(&q::RecordAtom) -> bool) -> bool {
    match e {
        q::Expr::Atom(a) => f(a),
        q::Expr::All(v) | q::Expr::Any(v) => v.iter().any(|x| expr_any_atom(x, f)),
        q::Expr::Not(x) => expr_any_atom(x, f),
        _ => false,
    }
}

enum NativeHeaderExpr<'db> {
    BothElo { w_min: u32, w_max: u32, b_min: u32, b_max: u32 },
    AnyElo { w_min: u32, w_max: u32, b_min: u32, b_max: u32 },
    General(q::Expr<NativeMetaOp<'db>>),
}
impl<'db> NativeHeaderExpr<'db> {
    fn from_compiled(expr: q::Expr<NativeMetaOp<'db>>) -> Self {
        match &expr {
            q::Expr::All(v) if v.len() == 2 => {
                if let (
                    q::Expr::Atom(NativeMetaOp::Rating(s1, lo1, hi1)),
                    q::Expr::Atom(NativeMetaOp::Rating(s2, lo2, hi2)),
                ) = (&v[0], &v[1])
                {
                    if *s1 == q::PlayerSide::White && *s2 == q::PlayerSide::Black {
                        return Self::BothElo {
                            w_min: lo1.unwrap_or(0),
                            w_max: hi1.unwrap_or(u32::MAX),
                            b_min: lo2.unwrap_or(0),
                            b_max: hi2.unwrap_or(u32::MAX),
                        };
                    }
                    if *s1 == q::PlayerSide::Black && *s2 == q::PlayerSide::White {
                        return Self::BothElo {
                            w_min: lo2.unwrap_or(0),
                            w_max: hi2.unwrap_or(u32::MAX),
                            b_min: lo1.unwrap_or(0),
                            b_max: hi1.unwrap_or(u32::MAX),
                        };
                    }
                }
            }
            q::Expr::Any(v) if v.len() == 2 => {
                if let (
                    q::Expr::Atom(NativeMetaOp::Rating(s1, lo1, hi1)),
                    q::Expr::Atom(NativeMetaOp::Rating(s2, lo2, hi2)),
                ) = (&v[0], &v[1])
                {
                    if *s1 == q::PlayerSide::White && *s2 == q::PlayerSide::Black {
                        return Self::AnyElo {
                            w_min: lo1.unwrap_or(0),
                            w_max: hi1.unwrap_or(u32::MAX),
                            b_min: lo2.unwrap_or(0),
                            b_max: hi2.unwrap_or(u32::MAX),
                        };
                    }
                    if *s1 == q::PlayerSide::Black && *s2 == q::PlayerSide::White {
                        return Self::AnyElo {
                            w_min: lo2.unwrap_or(0),
                            w_max: hi2.unwrap_or(u32::MAX),
                            b_min: lo1.unwrap_or(0),
                            b_max: hi1.unwrap_or(u32::MAX),
                        };
                    }
                }
            }
            _ => {}
        }
        Self::General(expr)
    }

    fn eligible_expr(e: &q::Expr<q::RecordAtom>) -> bool {
        match e {
            q::Expr::True | q::Expr::False => true,
            q::Expr::Atom(q::RecordAtom::Metadata(m)) => {
                !m.fields().any(|f| matches!(f, q::Field::Text(q::TextField::AnalysisTitle)))
            }
            q::Expr::All(v) | q::Expr::Any(v) => v.iter().all(Self::eligible_expr),
            q::Expr::Not(x) => Self::eligible_expr(x),
            _ => false,
        }
    }

    fn compile_expr(
        db: &'db Database,
        expr: &q::Expr<q::RecordAtom>,
        caps: &NativeCapabilities,
        cancelled: &impl Fn() -> bool,
    ) -> Result<q::Expr<NativeMetaOp<'db>>> {
        match expr {
            q::Expr::True => Ok(q::Expr::True),
            q::Expr::False => Ok(q::Expr::False),
            q::Expr::Not(x) => Ok(q::Expr::Not(Box::new(Self::compile_expr(db, x, caps, cancelled)?))),
            q::Expr::All(v) => {
                let mut out = Vec::with_capacity(v.len());
                for x in v {
                    out.push(Self::compile_expr(db, x, caps, cancelled)?);
                }
                Ok(q::Expr::All(out))
            }
            q::Expr::Any(v) => {
                let mut out = Vec::with_capacity(v.len());
                for x in v {
                    out.push(Self::compile_expr(db, x, caps, cancelled)?);
                }
                Ok(q::Expr::Any(out))
            }
            q::Expr::Atom(q::RecordAtom::Metadata(m)) => {
                Ok(q::Expr::Atom(NativeMetaOp::compile(db, m, caps, cancelled)?))
            }
            _ => Err(q::QueryError::Unsupported("non-header predicate").into()),
        }
    }

    fn try_new(
        db: &'db Database,
        query: &q::Query,
        caps: &NativeCapabilities,
        cancel: q::Cancellation<'_>,
    ) -> Result<Option<Self>> {
        if query.projection() != q::Projection::Ids || !Self::eligible_expr(query.expression()) {
            return Ok(None);
        }
        NativeQuerySession::validate_scope(query)?;
        q::validate_capabilities(query, caps)?;
        let cancelled = || cancel.check().is_err();
        Ok(Some(Self::from_compiled(Self::compile_expr(db, query.expression(), caps, &cancelled)?)))
    }

    /// Compile the pure-metadata prefix of a top-level `Expr::All` when
    /// paired with [`chessdb_exec::query::ReplayPlan::residual_mainline_kernel`].
    fn try_prefix(
        db: &'db Database,
        query: &q::Query,
        caps: &NativeCapabilities,
        cancel: q::Cancellation<'_>,
    ) -> Result<Option<Self>> {
        let q::Expr::All(children) = query.expression() else {
            return Ok(None);
        };
        let mut prefix_exprs = Vec::new();
        for child in children {
            if Self::eligible_expr(child) {
                prefix_exprs.push(child);
            } else if expr_any_atom(child, &mut |a| {
                matches!(a, q::RecordAtom::Metadata(_) | q::RecordAtom::Annotation(_))
            }) {
                return Ok(None);
            }
        }
        if prefix_exprs.is_empty() {
            return Ok(None);
        }
        let cancelled = || cancel.check().is_err();
        let mut compiled = Vec::with_capacity(prefix_exprs.len());
        for child in prefix_exprs {
            compiled.push(Self::compile_expr(db, child, caps, &cancelled)?);
        }
        Ok(Some(Self::from_compiled(q::Expr::All(compiled))))
    }

    #[inline]
    fn evaluate<H: Head>(&self, h: H) -> q::Result<q::Truth> {
        match self {
            Self::BothElo { w_min, w_max, b_min, b_max } => {
                if h.kind() != RecordKind::Game {
                    return Ok(q::Truth::Unknown);
                }
                let (w, b) = h.elo();
                let wt = if w <= 0 {
                    q::Truth::Unknown
                } else {
                    let v = w as u32;
                    q::Truth::known(v >= *w_min && v <= *w_max)
                };
                if wt == q::Truth::No {
                    return Ok(q::Truth::No);
                }
                let bt = if b <= 0 {
                    q::Truth::Unknown
                } else {
                    let v = b as u32;
                    q::Truth::known(v >= *b_min && v <= *b_max)
                };
                Ok(if bt == q::Truth::No {
                    q::Truth::No
                } else if wt == q::Truth::Yes && bt == q::Truth::Yes {
                    q::Truth::Yes
                } else {
                    q::Truth::Unknown
                })
            }
            Self::AnyElo { w_min, w_max, b_min, b_max } => {
                if h.kind() != RecordKind::Game {
                    return Ok(q::Truth::Unknown);
                }
                let (w, b) = h.elo();
                let wt = if w <= 0 {
                    q::Truth::Unknown
                } else {
                    let v = w as u32;
                    q::Truth::known(v >= *w_min && v <= *w_max)
                };
                if wt == q::Truth::Yes {
                    return Ok(q::Truth::Yes);
                }
                let bt = if b <= 0 {
                    q::Truth::Unknown
                } else {
                    let v = b as u32;
                    q::Truth::known(v >= *b_min && v <= *b_max)
                };
                Ok(if bt == q::Truth::Yes {
                    q::Truth::Yes
                } else if wt == q::Truth::No && bt == q::Truth::No {
                    q::Truth::No
                } else {
                    q::Truth::Unknown
                })
            }
            Self::General(expr) => expr.evaluate(&mut |op| op.evaluate(h)),
        }
    }
}

fn mint_snapshot() -> Result<q::Snapshot> {
    let serial = loop {
        let current = NEXT_SESSION.load(Ordering::Relaxed);
        let next = current.checked_add(1).ok_or(q::QueryError::ResourceLimit)?;
        if NEXT_SESSION.compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
            break current;
        }
    };
    let mut source = [0; 16];
    let namespace = SESSION_NAMESPACE.get_or_init(|| RandomState::new().hash_one("CBVault query session namespace"));
    source[..8].copy_from_slice(&namespace.to_le_bytes());
    source[8..].copy_from_slice(&serial.to_le_bytes());
    Ok(q::Snapshot { source, generation: 0 })
}
/// Cold-selected concrete scalar membership; all semantic facts use the
/// same canonical calendar and score projections as the general evaluator.
trait NativeScalarPredicate {
    fn evaluate<H: Head>(&self, h: H) -> q::Result<q::Truth>;
}
struct NativeDate(chessdb::metadata::CompiledDateRange);
impl NativeScalarPredicate for NativeDate {
    #[inline]
    fn evaluate<H: Head>(&self, h: H) -> q::Result<q::Truth> {
        let d = h.played_date();
        self.0.evaluate_parts(
            (d.year() != 0).then_some(d.year()),
            (d.month() != 0).then_some(d.month()),
            (d.day() != 0).then_some(d.day()),
        )
    }
}
// Canonical score projection for a native playable record. The specialized
// game-only scan has already validated eligibility, so it need not decode the
// record kind a second time. General metadata views still check guiding texts.
#[inline(always)]
fn native_result_score(result: cbvault_format::game::GameResult) -> q::Fact<q::Score> {
    use cbvault_format::game::GameResult as R;
    q::Fact::Value(match result {
        R::WhiteWins | R::WhiteWinsForfeit => q::Score::WhiteWin,
        R::BlackWins | R::BlackWinsForfeit => q::Score::BlackWin,
        R::Draw | R::DrawForfeit => q::Score::Draw,
        R::BothLost => q::Score::BothLost,
        R::Line => return q::Fact::Missing,
        R::Unknown(_) => return q::Fact::Undecodable,
    })
}
// Build a byte classification from the canonical result decoder once per
// page, not once per game. 0 = nonmatch/missing, 1 = match, 2 = undecodable.
struct ClassicScore([u8; 256]);
impl ClassicScore {
    fn new(score: q::Score) -> Self {
        Self(std::array::from_fn(|byte| {
            match native_result_score(cbvault_format::game::GameResult::from_field(byte as u8)) {
                q::Fact::Value(value) => u8::from(value == score),
                q::Fact::Missing => 0,
                q::Fact::Undecodable | q::Fact::Unsupported => 2,
            }
        }))
    }

    #[inline(always)]
    fn active(record: &[u8; cbvault_format::cbh::RECORD_SIZE]) -> bool {
        // Identical to cbh::record::count_active_games: active game only.
        record[0] & 0x83 == 1
    }

    #[inline(always)]
    fn class(&self, record: &[u8; cbvault_format::cbh::RECORD_SIZE]) -> u8 {
        self.0[record[0x1b] as usize]
    }

    // No pagination work after the page has its lookahead. The caller checks
    // cancellation before each <=256-record slice, at the original ID boundary.
    #[inline]
    fn counts(&self, records: &[[u8; cbvault_format::cbh::RECORD_SIZE]]) -> q::Result<(u64, u64)> {
        let mut eligible = 0u64;
        let mut matched = 0u64;
        let mut invalid = 0u8;
        for record in records {
            let active = u8::from(Self::active(record));
            let class = self.class(record) * active;
            eligible += u64::from(active);
            matched += u64::from(class & 1);
            invalid |= class;
        }
        if invalid & 2 != 0 {
            return Err(q::QueryError::Undecodable("metadata field"));
        }
        Ok((eligible, matched))
    }
}

struct NativeScore(q::Score);
impl NativeScalarPredicate for NativeScore {
    #[inline]
    fn evaluate<H: Head>(&self, h: H) -> q::Result<q::Truth> {
        match native_result_score(h.result()) {
            q::Fact::Value(s) => Ok(q::Truth::known(s == self.0)),
            q::Fact::Missing => Ok(q::Truth::Unknown),
            q::Fact::Undecodable => Err(q::QueryError::Undecodable("metadata field")),
            q::Fact::Unsupported => Err(q::QueryError::Unsupported("metadata field")),
        }
    }
}
struct Eligible(q::Eligibility);
impl HeaderPredicate for Eligible {
    fn accepts<H: Head>(&self, _: u32, h: &H) -> bool {
        !h.is_deleted()
            && self.0.accepts(match h.kind() {
                RecordKind::Game => q::RecordKind::Game,
                RecordKind::Analysis => q::RecordKind::Analysis,
                RecordKind::Text => q::RecordKind::GuidingText,
                RecordKind::Unknown(_) => q::RecordKind::NonPlayable,
            })
    }
}
// Prepared rows are strictly ascending by ID. Dense positioned 2CBH
// follow-ups otherwise issue a positioned header read per match, twice for
// statistics and ranked rows. Use at most 256 adjacent headers (48 KiB)
// transiently, and leave sparse or mapped requests on their existing path.
struct PreparedV2Headers<'db> {
    headers: &'db cbvault_format::twocbh::Headers,
    first: u32,
    end: u32,
    final_id: u32,
    bytes: Vec<u8>,
}

impl<'db> PreparedV2Headers<'db> {
    fn dense(db: &'db Database, prepared: &chessdb_exec::query::PreparedOpeningRows) -> Option<Self> {
        let headers = db.header_source().as_twocbh()?;
        if headers.db_file().as_slice().is_some() {
            return None;
        }
        let rows = prepared.rows_slice();
        let first = rows.first()?.id.0;
        let last = rows.last()?.id.0;
        let span = last.checked_sub(first)?.checked_add(1)?;
        // Avoid read amplification for selective workloads. No retained
        // prepared-handle capacity changes and no allocation until a lookup.
        if rows.len() < 256 || (rows.len() as u64).saturating_mul(8) < span {
            return None;
        }
        let final_id = u32::try_from(last).ok()?;
        if first == 0 || final_id > headers.games() {
            return None;
        }
        Some(Self { headers, first: 0, end: 0, final_id, bytes: Vec::new() })
    }

    #[inline]
    fn header(&mut self, id: u32) -> q::Result<cbvault_format::twocbh::GameHeaderRef<'_>> {
        use cbvault_format::twocbh::{GameHeaderRef, RECORD_SIZE};
        if id == 0 || id > self.final_id {
            return Err(q::QueryError::Undecodable("prepared record header"));
        }
        if self.first == 0 || id < self.first || id > self.end {
            let end = id.saturating_add(255).min(self.final_id);
            let count = end - id + 1;
            self.bytes.resize(count as usize * RECORD_SIZE, 0);
            if self
                .headers
                .read_records(id, count, &mut self.bytes)
                .map_err(|_| q::QueryError::Undecodable("prepared record header"))?
                != count
            {
                return Err(q::QueryError::Undecodable("prepared record header"));
            }
            self.first = id;
            self.end = end;
        }
        let offset = (id - self.first) as usize;
        let bytes = self
            .bytes
            .as_chunks::<RECORD_SIZE>()
            .0
            .get(offset)
            .ok_or(q::QueryError::Undecodable("prepared record header"))?;
        Ok(GameHeaderRef::from_bytes(id, bytes))
    }
}
/// Session-local cursor identity. CBVault has no MVCC: callers must keep
/// source files immutable throughout the session. No persistent cursor,
/// external-write detection or cross-open snapshot equivalence is promised.
pub struct NativeQuerySession<'db> {
    db: &'db Database,
    snapshot: q::Snapshot,
    scoped_cancel: Option<&'db chessdb::record::Cancel>,
}
impl q::QueryPages for NativeQuerySession<'_> {
    fn capabilities(&self) -> impl q::Capabilities + '_ {
        self.capabilities()
    }
    fn page(&self, query: &q::Query, request: &q::PageRequest, cancel: q::Cancellation<'_>) -> Result<q::Page> {
        let cancelled = || self.read_cancel().check().is_err() || cancel.check().is_err();
        self.page(query, request, q::Cancellation(Some(&cancelled)))
    }
}
impl q::QueryWitnesses for NativeQuerySession<'_> {
    fn witness_capabilities(&self) -> impl q::Capabilities + '_ {
        self.witness_capabilities()
    }
    fn record_witnesses(
        &self,
        id: GameId,
        query: &q::Query,
        cancel: q::Cancellation<'_>,
    ) -> Result<Option<Vec<q::Witness>>> {
        let cancelled = || self.read_cancel().check().is_err() || cancel.check().is_err();
        self.record_witnesses(id, query, q::Cancellation(Some(&cancelled)))
    }
}
/// Owned immutable query context for hosts that cannot keep a self-borrowing
/// Rust session. Every page is bound to this exact database and snapshot.
#[cfg(feature = "portable-source")]
pub struct OwnedNativeQuerySession {
    db: std::sync::Arc<Database>,
    snapshot: q::Snapshot,
}
#[cfg(feature = "portable-source")]
impl OwnedNativeQuerySession {
    /// Create a new snapshot-bound query context.
    pub fn new(db: std::sync::Arc<Database>) -> Result<Self> {
        Ok(Self { db, snapshot: mint_snapshot()? })
    }
    /// Execute one bounded native page in the owned snapshot.
    pub fn page(&self, query: &q::Query, request: &q::PageRequest, cancel: q::Cancellation<'_>) -> Result<q::Page> {
        NativeQuerySession { db: &self.db, snapshot: self.snapshot, scoped_cancel: None }.page(query, request, cancel)
    }
    /// Exact native opening statistics in this immutable source snapshot.
    pub fn opening_statistics(
        &self,
        query: &q::Query,
        target: &q::ExactPosition,
        cancel: q::Cancellation<'_>,
    ) -> Result<q::OpeningStatistics> {
        NativeQuerySession { db: &self.db, snapshot: self.snapshot, scoped_cancel: None }
            .opening_statistics(query, target, cancel)
    }
}

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);
static SESSION_NAMESPACE: OnceLock<u64> = OnceLock::new();
impl<'db> NativeQuerySession<'db> {
    fn validate_scope(query: &q::Query) -> Result<()> {
        if query.eligibility() != q::Eligibility::GuidingTexts {
            return Ok(());
        }
        fn metadata_only(e: &q::Expr<q::RecordAtom>) -> bool {
            match e {
                q::Expr::Atom(a) => matches!(a, q::RecordAtom::Metadata(_)),
                q::Expr::All(v) | q::Expr::Any(v) => v.iter().all(metadata_only),
                q::Expr::Not(e) => metadata_only(e),
                _ => true,
            }
        }
        if !metadata_only(query.expression()) {
            return Err(q::QueryError::Unsupported("guiding texts have no playable board or move annotations").into());
        }
        Ok(())
    }
    /// Bind a new in-process query session to an immutable open database.
    pub fn new(db: &'db Database) -> Result<Self> {
        Ok(Self { db, snapshot: mint_snapshot()?, scoped_cancel: None })
    }
    /// Live session identity for validating a portable cursor. A fresh
    /// session, even over the same files, is a different snapshot.
    pub fn snapshot(&self) -> q::Snapshot {
        self.snapshot
    }
    /// Semantic support, not a guarantee of indexed acceleration.
    pub fn capabilities(&self) -> NativeCapabilities {
        NativeCapabilities { twocbh: self.db.entity_source().as_twocbh().is_some(), witnesses: false }
    }
    /// Capabilities for single-record evidence rather than ID pagination.
    /// The shared Page type contains IDs, not witnesses.
    pub fn witness_capabilities(&self) -> NativeCapabilities {
        NativeCapabilities { witnesses: true, ..self.capabilities() }
    }
    /// Execute a validated query with bounded result storage. The initial
    /// temporal slice supports mainline and variation-local clauses; metadata-only
    /// queries never open the move file.
    pub fn page(&self, query: &q::Query, request: &q::PageRequest, cancel: q::Cancellation<'_>) -> Result<q::Page> {
        Ok(self.page_measured(query, request, cancel)?.page)
    }
    /// Execute the same native plan with observed header/replay record counts.
    pub fn page_measured(
        &self,
        query: &q::Query,
        request: &q::PageRequest,
        cancel: q::Cancellation<'_>,
    ) -> Result<chessdb_exec::query::MeasuredPage> {
        cancel.check()?;
        if query.projection() != q::Projection::Ids {
            return Err(q::QueryError::Unsupported("use record_witnesses for evidence").into());
        }
        // Select scalar execution once, outside the concrete native scan.
        if query.sort() == q::Sort::Id && query.eligibility() == q::Eligibility::Games {
            match query.expression() {
                q::Expr::Atom(q::RecordAtom::Metadata(q::MetadataAtom::Date(range))) => {
                    return self.native_scalar_page(
                        query,
                        request,
                        NativeDate(chessdb::metadata::CompiledDateRange::new(*range)?),
                        cancel,
                    );
                }
                q::Expr::Atom(q::RecordAtom::Metadata(q::MetadataAtom::Score(score))) => {
                    if self.db.generation() == crate::bridge::Generation::Classic {
                        return self.classic_score_page(query, request, *score, cancel);
                    }
                    return self.native_scalar_page(query, request, NativeScore(*score), cancel);
                }
                _ => (),
            }
        }
        let caps = self.capabilities();
        if let Some(header_expr) = NativeHeaderExpr::try_new(self.db, query, &caps, cancel)? {
            return self.native_header_page(query, request, &header_expr, cancel);
        }
        let mut collector = chessdb_exec::query::PageCollector::new(self.snapshot, query, request)?;
        let resume = collector.ordered_resume_after();
        let first_id = if let Some(after) = resume {
            if after.0 >= u64::from(self.db.records()) {
                // Validate the query even if the cursor exhausts the range.
                Self::validate_scope(query)?;
                let plan = chessdb_exec::query::ReplayPlan::new(query, &caps)?;
                let mut diagnostics = new_diagnostics(!plan.needs_replay() && !query.references_annotations());
                diagnostics.resumed_id_scan = true;
                return Ok(chessdb_exec::query::MeasuredPage { page: collector.finish()?, diagnostics });
            }
            u32::try_from(after.0 + 1).map_err(|_| q::QueryError::ResourceLimit)?
        } else {
            1
        };
        let mut diagnostics =
            if !query.references_annotations() && !query.references(q::Field::Text(q::TextField::AnalysisTitle)) {
                self.scan_ids_fast(query, first_id, 0, cancel, |id, h| {
                    collector.push(id, &ScalarFacts(h))?;
                    Ok(!collector.ordered_id_complete())
                })?
            } else {
                self.scan_ids(query, first_id, 0, cancel, |id, view| {
                    collector.push(id, view)?;
                    Ok(!collector.ordered_id_complete())
                })?
            };
        diagnostics.resumed_id_scan = resume.is_some();
        Ok(chessdb_exec::query::MeasuredPage { page: collector.finish()?, diagnostics })
    }
    fn classic_score_page(
        &self,
        query: &q::Query,
        request: &q::PageRequest,
        score: q::Score,
        cancel: q::Cancellation<'_>,
    ) -> Result<chessdb_exec::query::MeasuredPage> {
        let prepared = request.prepare(self.snapshot, query, None)?;
        Self::validate_scope(query)?;
        q::validate_capabilities(query, &self.capabilities())?;
        let after = prepared.boundary().map(|k| k.id().0);
        let resume = if request.wants_total() { None } else { after };
        let first = resume.map_or(1, |id| id.saturating_add(1));
        let last = self.db.records();
        let mut d = new_diagnostics(true);
        d.resumed_id_scan = resume.is_some();
        let mut keys = Vec::with_capacity(request.limit());
        let mut more = false;
        let mut scratch = Vec::new();
        let score = ClassicScore::new(score);
        let total = request.wants_total();
        let count_only = request.is_count_only();
        if first <= u64::from(last) {
            'ranges: for (lo, hi) in ranges_sized(self.db, first as u32, last, 8192) {
                cancel.check()?;
                let window = self.db.classic_header_window(lo, hi, &mut scratch)?;
                let mut records = window.records();
                let mut id = u64::from(lo);
                while !records.is_empty() {
                    if id.is_multiple_of(256) {
                        cancel.check()?;
                    }
                    let len = records.len().min(256 - (id % 256) as usize);
                    let (chunk, rest) = records.split_at(len);
                    if count_only || more {
                        let (eligible, matched) = score.counts(chunk)?;
                        d.eligible_headers += eligible;
                        d.header_accepted += matched;
                        d.header_rejected += eligible - matched;
                        d.matches += matched;
                    } else {
                        for (offset, record) in chunk.iter().enumerate() {
                            if !ClassicScore::active(record) {
                                continue;
                            }
                            d.eligible_headers += 1;
                            match score.class(record) {
                                0 => d.header_rejected += 1,
                                1 => {
                                    d.header_accepted += 1;
                                    d.matches += 1;
                                    let game = GameId(id + offset as u64);
                                    if after.is_none_or(|a| game.0 > a) {
                                        if keys.len() < request.limit() {
                                            keys.push(q::SortKey::by_id(game));
                                        } else {
                                            more = true;
                                            if !total {
                                                break 'ranges;
                                            }
                                        }
                                    }
                                }
                                _ => return Err(q::QueryError::Undecodable("metadata field").into()),
                            }
                        }
                    }
                    id += len as u64;
                    records = rest;
                }
            }
        }
        cancel.check()?;
        let page = prepared.finish_ordered(keys.into_iter(), more, total.then_some(d.matches))?;
        Ok(chessdb_exec::query::MeasuredPage { page, diagnostics: d })
    }

    fn native_scalar_page<P: NativeScalarPredicate>(
        &self,
        query: &q::Query,
        request: &q::PageRequest,
        predicate: P,
        cancel: q::Cancellation<'_>,
    ) -> Result<chessdb_exec::query::MeasuredPage> {
        let prepared = request.prepare(self.snapshot, query, None)?;
        Self::validate_scope(query)?;
        q::validate_capabilities(query, &self.capabilities())?;
        let after = prepared.boundary().map(|k| k.id().0);
        let resume = if request.wants_total() { None } else { after };
        let first = resume.map_or(1, |id| id.saturating_add(1));
        let last = self.db.records();
        let mut d = new_diagnostics(true);
        d.resumed_id_scan = resume.is_some();
        let mut keys = Vec::with_capacity(request.limit());
        let mut more = false;
        let mut scratch = Vec::new();
        // The closure's predicate is monomorphized separately for the two
        // formats. No enum-wrapped GameHeaderRef or generic replay state.
        fn one<H: Head, P: NativeScalarPredicate>(
            h: H,
            p: &P,
            after: Option<u64>,
            request: &q::PageRequest,
            keys: &mut Vec<q::SortKey>,
            more: &mut bool,
            d: &mut chessdb_exec::query::ExecutionDiagnostics,
        ) -> Result<bool> {
            if !Eligible(q::Eligibility::Games).accepts(h.id(), &h) {
                return Ok(true);
            }
            d.eligible_headers += 1;
            if p.evaluate(h)? != q::Truth::Yes {
                d.header_rejected += 1;
                return Ok(true);
            }
            d.header_accepted += 1;
            d.matches += 1;
            let id = GameId(u64::from(h.id()));
            if !request.is_count_only() && after.is_none_or(|a| id.0 > a) {
                if keys.len() < request.limit() {
                    keys.push(q::SortKey::by_id(id));
                } else {
                    *more = true;
                }
            }
            Ok(!*more || request.wants_total())
        }
        if first <= u64::from(last) {
            'ranges: for (lo, hi) in ranges_sized(self.db, first as u32, last, 8192) {
                cancel.check()?;
                match self.db.header_source() {
                    crate::bridge::HeaderSource::Classic(_) => {
                        let window = self.db.classic_header_window(lo, hi, &mut scratch)?;
                        for id in lo..=hi {
                            if id.is_multiple_of(256) {
                                cancel.check()?;
                            }
                            let h = window.get_ref(id).ok_or(Error::NoSuchGame { id })?;
                            if !one(h, &predicate, after, request, &mut keys, &mut more, &mut d)? {
                                break 'ranges;
                            }
                        }
                    }
                    crate::bridge::HeaderSource::TwoCbh(_) => {
                        let window = self.db.v2_header_window(lo, hi, &mut scratch)?;
                        for id in lo..=hi {
                            if id.is_multiple_of(256) {
                                cancel.check()?;
                            }
                            let h = window.get_ref(id).ok_or(Error::NoSuchGame { id })?;
                            if !one(h, &predicate, after, request, &mut keys, &mut more, &mut d)? {
                                break 'ranges;
                            }
                        }
                    }
                }
            }
        }
        cancel.check()?;
        let page = prepared.finish_ordered(keys.into_iter(), more, request.wants_total().then_some(d.matches))?;
        Ok(chessdb_exec::query::MeasuredPage { page, diagnostics: d })
    }
    fn native_header_page(
        &self,
        query: &q::Query,
        request: &q::PageRequest,
        predicate: &NativeHeaderExpr<'_>,
        cancel: q::Cancellation<'_>,
    ) -> Result<chessdb_exec::query::MeasuredPage> {
        let mut collector = chessdb_exec::query::PageCollector::new(self.snapshot, query, request)?;
        let resume = collector.ordered_resume_after();
        let first = if let Some(after) = resume {
            if after.0 >= u64::from(self.db.records()) {
                let mut d = new_diagnostics(true);
                d.resumed_id_scan = true;
                return Ok(chessdb_exec::query::MeasuredPage { page: collector.finish()?, diagnostics: d });
            }
            u32::try_from(after.0 + 1).map_err(|_| q::QueryError::ResourceLimit)?
        } else {
            1
        };
        let last = self.db.records();
        let mut d = new_diagnostics(true);
        d.resumed_id_scan = resume.is_some();
        let eligible = Eligible(query.eligibility());
        let mut scratch = Vec::new();
        #[inline]
        fn one<H: Head>(
            h: H,
            eligible: &Eligible,
            p: &NativeHeaderExpr<'_>,
            collector: &mut chessdb_exec::query::PageCollector<'_>,
            d: &mut chessdb_exec::query::ExecutionDiagnostics,
        ) -> Result<bool> {
            if !eligible.accepts(h.id(), &h) {
                return Ok(true);
            }
            d.eligible_headers += 1;
            if p.evaluate(h)? != q::Truth::Yes {
                d.header_rejected += 1;
                return Ok(true);
            }
            d.header_accepted += 1;
            d.matches += 1;
            collector.push(GameId(u64::from(h.id())), &ScalarFacts(h))?;
            Ok(!collector.ordered_id_complete())
        }
        if first <= last {
            'ranges: for (lo, hi) in ranges_sized(self.db, first, last, 8192) {
                cancel.check()?;
                match self.db.header_source() {
                    crate::bridge::HeaderSource::Classic(_) => {
                        let window = self.db.classic_header_window(lo, hi, &mut scratch)?;
                        for id in lo..=hi {
                            if id.is_multiple_of(256) {
                                cancel.check()?;
                            }
                            let h = window.get_ref(id).ok_or(Error::NoSuchGame { id })?;
                            if !one(h, &eligible, predicate, &mut collector, &mut d)? {
                                break 'ranges;
                            }
                        }
                    }
                    crate::bridge::HeaderSource::TwoCbh(_) => {
                        let window = self.db.v2_header_window(lo, hi, &mut scratch)?;
                        for id in lo..=hi {
                            if id.is_multiple_of(256) {
                                cancel.check()?;
                            }
                            let h = window.get_ref(id).ok_or(Error::NoSuchGame { id })?;
                            if !one(h, &eligible, predicate, &mut collector, &mut d)? {
                                break 'ranges;
                            }
                        }
                    }
                }
            }
        }
        cancel.check()?;
        Ok(chessdb_exec::query::MeasuredPage { page: collector.finish()?, diagnostics: d })
    }
    /// Exact complete ascending ID membership. Unlike a page, this
    /// intentionally materializes all matching IDs, without occurrences.
    /// Useful for equivalent-output comparisons and explicit bulk callers.
    pub fn search_ids(
        &self,
        query: &q::Query,
        cancel: q::Cancellation<'_>,
    ) -> Result<(Vec<GameId>, chessdb_exec::query::ExecutionDiagnostics)> {
        if query.sort() != q::Sort::Id || query.projection() != q::Projection::Ids {
            return Err(q::QueryError::Unsupported("complete ID search requires ID sort and ID projection").into());
        }
        let caps = self.capabilities();
        if let Some(plan) = NativeHeaderExpr::try_new(self.db, query, &caps, cancel)? {
            let (ids, d) = self.header_range_u32(&plan, query.eligibility(), 1, self.db.records(), None, cancel)?;
            return Ok((ids.into_iter().map(|id| GameId(u64::from(id))).collect(), d));
        }
        let mut ids = Vec::new();
        let diagnostics =
            if !query.references_annotations() && !query.references(q::Field::Text(q::TextField::AnalysisTitle)) {
                self.scan_ids_fast(query, 1, 0, cancel, |id, _| {
                    ids.push(id);
                    Ok(true)
                })?
            } else {
                self.scan_ids(query, 1, 0, cancel, |id, _| {
                    ids.push(id);
                    Ok(true)
                })?
            };
        Ok((ids, diagnostics))
    }

    fn header_range_u32(
        &self,
        plan: &NativeHeaderExpr<'_>,
        eligibility: q::Eligibility,
        first: u32,
        last: u32,
        retain: Option<usize>,
        cancel: q::Cancellation<'_>,
    ) -> Result<(Vec<u32>, chessdb_exec::query::ExecutionDiagnostics)> {
        struct Scan<'a, 'db, 'c> {
            plan: &'a NativeHeaderExpr<'db>,
            eligible: Eligible,
            retain: Option<usize>,
            cancel: q::Cancellation<'c>,
            ids: Vec<u32>,
            d: chessdb_exec::query::ExecutionDiagnostics,
        }
        impl Scan<'_, '_, '_> {
            #[inline]
            fn visit<H: Head>(&mut self, h: H) -> Result<()> {
                if h.id().is_multiple_of(256) {
                    self.cancel.check()?;
                }
                if !self.eligible.accepts(h.id(), &h) {
                    return Ok(());
                }
                self.d.eligible_headers += 1;
                if self.plan.evaluate(h)? == q::Truth::Yes {
                    self.d.header_accepted += 1;
                    self.d.matches += 1;
                    if self.retain.is_none_or(|n| self.ids.len() < n) {
                        self.ids.push(h.id());
                    }
                } else {
                    self.d.header_rejected += 1;
                }
                Ok(())
            }
        }
        let mut scan =
            Scan { plan, eligible: Eligible(eligibility), retain, cancel, ids: Vec::new(), d: new_diagnostics(true) };
        cancel.check()?;
        let mut bytes = Vec::new();
        for (lo, hi) in ranges_sized(self.db, first, last, 8192) {
            cancel.check()?;
            match self.db.header_source() {
                crate::bridge::HeaderSource::Classic(_) => {
                    let window = self.db.classic_header_window(lo, hi, &mut bytes)?;
                    for id in lo..=hi {
                        scan.visit(window.get_ref(id).ok_or(Error::NoSuchGame { id })?)?;
                    }
                }
                crate::bridge::HeaderSource::TwoCbh(_) => {
                    let window = self.db.v2_header_window(lo, hi, &mut bytes)?;
                    for id in lo..=hi {
                        scan.visit(window.get_ref(id).ok_or(Error::NoSuchGame { id })?)?;
                    }
                }
            }
        }
        cancel.check()?;
        Ok((scan.ids, scan.d))
    }

    /// Complete membership over an inclusive native record range, with bounded
    /// parallel workers and optionally bounded retained IDs. Diagnostics count
    /// the full range even when only the first N matching IDs are retained.
    /// No partial result is returned on cancellation or a required decode error.
    pub fn search_range(
        &self,
        query: &q::Query,
        context: &crate::bridge::SearchContext,
        first: u32,
        last: u32,
        retain: Option<usize>,
        cancel: q::Cancellation<'_>,
    ) -> Result<(Vec<GameId>, chessdb_exec::query::ExecutionDiagnostics)> {
        let (ids, diagnostics) = self.search_range_u32(query, context, first, last, retain, cancel)?;
        Ok((ids.into_iter().map(|id| GameId(u64::from(id))).collect(), diagnostics))
    }

    /// Compact `u32` variant of [`Self::search_range`] for CLI and native callers
    /// that want half the per-ID retained buffer footprint.
    pub fn search_range_u32(
        &self,
        query: &q::Query,
        context: &crate::bridge::SearchContext,
        first: u32,
        last: u32,
        retain: Option<usize>,
        cancel: q::Cancellation<'_>,
    ) -> Result<(Vec<u32>, chessdb_exec::query::ExecutionDiagnostics)> {
        cancel.check()?;
        if query.sort() != q::Sort::Id || query.projection() != q::Projection::Ids {
            return Err(q::QueryError::Unsupported("bulk search requires ID sort and ID projection").into());
        }
        Self::validate_scope(query)?;
        let caps = self.capabilities();
        let header_only_plan = NativeHeaderExpr::try_new(self.db, query, &caps, cancel)?;
        let plan =
            if header_only_plan.is_none() { Some(chessdb_exec::query::ReplayPlan::new(query, &caps)?) } else { None };
        let needs_replay = plan.as_ref().is_some_and(chessdb_exec::query::ReplayPlan::needs_replay);
        let mut total = new_diagnostics(!needs_replay && !query.references_annotations());
        let first = first.max(1);
        let last = if last == 0 { self.db.records() } else { last.min(self.db.records()) };
        if first > last {
            return Ok((Vec::new(), total));
        }
        let fast_replay = header_only_plan.is_none()
            && !query.references_annotations()
            && !query.references(q::Field::Text(q::TextField::AnalysisTitle));
        let prefix = if fast_replay && plan.as_ref().is_some_and(|p| p.residual_mainline_kernel().is_some()) {
            NativeHeaderExpr::try_prefix(self.db, query, &caps, cancel)?
        } else {
            None
        };
        let run = |lo, hi, retain| {
            if let Some(p) = &header_only_plan {
                return self.header_range_u32(p, query.eligibility(), lo, hi, retain, cancel);
            }
            let mut ids = Vec::new();
            let d = if fast_replay {
                let p = plan.as_ref().expect("replay plan");
                self.scan_ids_fast_with_plan(query, p, prefix.as_ref(), lo, hi, cancel, |id, _| {
                    if retain.is_none_or(|limit| ids.len() < limit) {
                        ids.push(id.0 as u32);
                    }
                    Ok(true)
                })?
            } else {
                self.scan_ids(query, lo, hi, cancel, |id, _| {
                    if retain.is_none_or(|limit| ids.len() < limit) {
                        ids.push(id.0 as u32);
                    }
                    Ok(true)
                })?
            };
            Ok((ids, d))
        };
        if context.threads() <= 1 {
            return run(first, last, retain);
        }
        if header_only_plan.is_none()
            && prefix.is_none()
            && (!fast_replay || expr_any_atom(query.expression(), &mut |a| matches!(a, q::RecordAtom::Metadata(_))))
        {
            drop(HeaderValues::new(self.db, query, cancel)?);
        }
        let workers = context.threads().min(u32::MAX as usize) as u32;
        let partitions = if needs_replay { workers.saturating_mul(8) } else { workers };
        let span = (last - first + 1).div_ceil(partitions).max(1024);
        let ranges = ranges_sized(self.db, first, last, span);
        let mut ids = Vec::new();
        let wave_len =
            if retain.is_some() { context.threads().saturating_mul(2) } else { context.threads().saturating_mul(16) };
        for wave in ranges.chunks(wave_len) {
            let remaining = retain.map(|limit| limit.saturating_sub(ids.len()));
            let parts = context.collect_query_ranges(wave, |&(lo, hi)| run(lo, hi, remaining))?;
            for (mut part, d) in parts {
                match retain {
                    Some(limit) => {
                        let remaining = limit.saturating_sub(ids.len());
                        ids.extend(part.into_iter().take(remaining));
                    }
                    None if ids.is_empty() => ids = part,
                    None => ids.append(&mut part),
                }
                total.eligible_headers += d.eligible_headers;
                total.header_accepted += d.header_accepted;
                total.header_rejected += d.header_rejected;
                total.replayed_records += d.replayed_records;
                *total.annotation_payload_records.get_or_insert(0) += d.annotation_payload_records.unwrap_or(0);
                *total.annotation_topology_records.get_or_insert(0) += d.annotation_topology_records.unwrap_or(0);
                total.matches += d.matches;
            }
        }
        cancel.check()?;
        Ok((ids, total))
    }

    /// Exact membership of the records that satisfy `query` and in which
    /// `manoeuvre` was played, over an inclusive record range. The manoeuvre is
    /// refused before any record is read when it is invalid or not defined.
    ///
    /// The manoeuvre is a second stage: only the records `query` keeps are
    /// replayed for it. The diagnostics count the full range even when only the
    /// first `retain` matches are returned. Replay diagnostics count operations
    /// in both stages; a record requiring both stages can contribute twice.
    /// Intermediate candidate/match storage is bounded by source waves; only
    /// the caller's explicitly unbounded result can grow with the whole source.
    #[allow(clippy::too_many_arguments)]
    pub fn search_manoeuvre(
        &self,
        query: &q::Query,
        manoeuvre: &super::Manoeuvre,
        context: &crate::bridge::SearchContext,
        first: u32,
        last: u32,
        retain: Option<usize>,
        cancel: q::Cancellation<'_>,
    ) -> Result<(Vec<u32>, chessdb_exec::query::ExecutionDiagnostics)> {
        let compiled = Manoeuvres::new(manoeuvre)?;
        if query.eligibility() == q::Eligibility::GuidingTexts {
            return Err(q::QueryError::Unsupported("manoeuvres in guiding texts").into());
        }
        // Bound intermediate candidate and replay results by an actual source
        // range; applying retain only at the end of a full database scan
        // previously allocated every candidate and every matched ID.
        // The caller asking for every match can already own a large result.
        // Use a still fixed, larger wave in that case to amortize stage
        // initialization (at most 1 MiB of logical u32 candidate IDs).
        const RETAINED_RAW_WAVE: u32 = 65_536;
        const ALL_RAW_WAVE: u32 = 262_144;
        let raw_wave = if retain.is_some() { RETAINED_RAW_WAVE } else { ALL_RAW_WAVE };
        let first = first.max(1);
        let last = if last == 0 { self.db.records() } else { last.min(self.db.records()) };
        let mut total = new_diagnostics(true);
        let mut ids = Vec::new();
        if first > last {
            // Preserve validation and unsupported-query errors on empty input.
            return self.search_range_u32(query, context, first, last, Some(0), cancel);
        }
        let mut lo = first;
        loop {
            cancel.check()?;
            let hi = lo.saturating_add(raw_wave - 1).min(last);
            let (candidates, d) = self.search_range_u32(query, context, lo, hi, None, cancel)?;
            total.header_only &= d.header_only && candidates.is_empty();
            total.eligible_headers += d.eligible_headers;
            total.header_accepted += d.header_accepted;
            total.header_rejected += d.header_rejected;
            total.summary_records += d.summary_records;
            total.summary_decided += d.summary_decided;
            total.summary_sampled += d.summary_sampled;
            total.summary_sample_possible += d.summary_sample_possible;
            total.resumed_id_scan |= d.resumed_id_scan;
            total.replayed_records += d.replayed_records + candidates.len() as u64;
            *total.annotation_payload_records.get_or_insert(0) += d.annotation_payload_records.unwrap_or(0);
            *total.annotation_topology_records.get_or_insert(0) += d.annotation_topology_records.unwrap_or(0);
            let span = candidates.len().div_ceil(context.threads().saturating_mul(16)).clamp(256, 8192);
            let count = candidates.len() as u32;
            let parts: Vec<(u32, u32)> =
                (0..count).step_by(span).map(|lo| (lo, lo.saturating_add(span as u32).min(count))).collect();
            let remaining = retain.map(|limit| limit.saturating_sub(ids.len()));
            let found = context.collect_query_ranges(&parts, |&(lo, hi)| {
                self.replay_manoeuvre(&compiled, &candidates[lo as usize..hi as usize], remaining, cancel)
            })?;
            cancel.check()?;
            for (mut part, n) in found {
                total.matches += n;
                match retain {
                    Some(limit) => ids.extend(part.into_iter().take(limit.saturating_sub(ids.len()))),
                    None if ids.is_empty() => ids = part,
                    None => ids.append(&mut part),
                }
            }
            if hi == last {
                break;
            }
            lo = hi + 1;
        }
        cancel.check()?;
        Ok((ids, total))
    }

    /// Exact membership of the records that satisfy `query` and have a position in
    /// which a man is attacked and defended as `attacks` asks, over an inclusive
    /// record range; with `manoeuvre`, only those in which it was played as well.
    /// Both pages are refused before any record is read when they are invalid or not
    /// defined.
    ///
    /// The pages are a second stage, with the retention, order and diagnostics of
    /// [`Self::search_manoeuvre`]. A record tested for both counts as one replayed
    /// record of that stage.
    #[allow(clippy::too_many_arguments)]
    pub fn search_attacks(
        &self,
        query: &q::Query,
        attacks: &super::Attacks,
        manoeuvre: Option<&super::Manoeuvre>,
        context: &crate::bridge::SearchContext,
        first: u32,
        last: u32,
        retain: Option<usize>,
        cancel: q::Cancellation<'_>,
    ) -> Result<(Vec<u32>, chessdb_exec::query::ExecutionDiagnostics)> {
        attacks.validate()?;
        let compiled = manoeuvre.map(Manoeuvres::new).transpose()?;
        if query.eligibility() == q::Eligibility::GuidingTexts {
            return Err(q::QueryError::Unsupported("attacks in guiding texts").into());
        }
        self.search_second_stage(query, context, first, last, retain, cancel, |ids, remaining| {
            let mut sink = AttackSink { attacks, cancel, found: false, done: false };
            let mut moves = compiled.as_ref().map(|m| ManoeuvreSink::new(m, cancel));
            let test = move |replay: &mut crate::bridge::search::SelectedReplay<'_>, h: GameHeaderRef<'_>| {
                Ok(sink.replay(replay, h)?
                    && match &mut moves {
                        Some(moves) => moves.replay(replay, h)?,
                        None => true,
                    })
            };
            self.replay_selected(test, ids, remaining, cancel)
        })
    }

    /// Attack/combined bounded wave coordinator. Each partition uses its own typed
    /// replay lane and reuses its scratch for all selected records.
    #[allow(clippy::too_many_arguments)]
    fn search_second_stage(
        &self,
        query: &q::Query,
        context: &crate::bridge::SearchContext,
        first: u32,
        last: u32,
        retain: Option<usize>,
        cancel: q::Cancellation<'_>,
        replay_partition: impl Fn(&[u32], Option<usize>) -> Result<(Vec<u32>, u64)> + Sync,
    ) -> Result<(Vec<u32>, chessdb_exec::query::ExecutionDiagnostics)> {
        // Bound intermediate candidate and replay results by an actual source
        // range; applying retain only at the end of a full database scan
        // previously allocated every candidate and every matched ID.
        // The caller asking for every match can already own a large result.
        // Use a still fixed, larger wave in that case to amortize stage
        // initialization (at most 1 MiB of logical u32 candidate IDs).
        const RETAINED_RAW_WAVE: u32 = 65_536;
        const ALL_RAW_WAVE: u32 = 262_144;
        let raw_wave = if retain.is_some() { RETAINED_RAW_WAVE } else { ALL_RAW_WAVE };
        let first = first.max(1);
        let last = if last == 0 { self.db.records() } else { last.min(self.db.records()) };
        let mut total = new_diagnostics(true);
        let mut ids = Vec::new();
        if first > last {
            // Preserve validation and unsupported-query errors on empty input.
            return self.search_range_u32(query, context, first, last, Some(0), cancel);
        }
        let mut lo = first;
        loop {
            cancel.check()?;
            let hi = lo.saturating_add(raw_wave - 1).min(last);
            let (candidates, d) = self.search_range_u32(query, context, lo, hi, None, cancel)?;
            total.header_only &= d.header_only && candidates.is_empty();
            total.eligible_headers += d.eligible_headers;
            total.header_accepted += d.header_accepted;
            total.header_rejected += d.header_rejected;
            total.summary_records += d.summary_records;
            total.summary_decided += d.summary_decided;
            total.summary_sampled += d.summary_sampled;
            total.summary_sample_possible += d.summary_sample_possible;
            total.resumed_id_scan |= d.resumed_id_scan;
            total.replayed_records += d.replayed_records + candidates.len() as u64;
            *total.annotation_payload_records.get_or_insert(0) += d.annotation_payload_records.unwrap_or(0);
            *total.annotation_topology_records.get_or_insert(0) += d.annotation_topology_records.unwrap_or(0);
            let span = candidates.len().div_ceil(context.threads().saturating_mul(16)).clamp(256, 8192);
            let count = candidates.len() as u32;
            let parts: Vec<(u32, u32)> =
                (0..count).step_by(span).map(|lo| (lo, lo.saturating_add(span as u32).min(count))).collect();
            let remaining = retain.map(|limit| limit.saturating_sub(ids.len()));
            let found = context.collect_query_ranges(&parts, |&(lo, hi)| {
                replay_partition(&candidates[lo as usize..hi as usize], remaining)
            })?;
            cancel.check()?;
            for (mut part, n) in found {
                total.matches += n;
                match retain {
                    Some(limit) => ids.extend(part.into_iter().take(limit.saturating_sub(ids.len()))),
                    None if ids.is_empty() => ids = part,
                    None => ids.append(&mut part),
                }
            }
            if hi == last {
                break;
            }
            lo = hi + 1;
        }
        cancel.check()?;
        Ok((ids, total))
    }

    /// The records of ascending `ids` in which the manoeuvre was played.
    fn replay_manoeuvre(
        &self,
        compiled: &Manoeuvres,
        ids: &[u32],
        retain: Option<usize>,
        cancel: q::Cancellation<'_>,
    ) -> Result<(Vec<u32>, u64)> {
        let mut replay = crate::bridge::search::SelectedReplay::new(self.db);
        let mut sink = ManoeuvreSink::new(compiled, cancel);
        let mut header_bytes = Vec::new();
        let mut found = Vec::new();
        let mut count = 0u64;
        let mut rest = ids;
        while let (Some(&lo), Some(&end)) = (rest.first(), rest.last()) {
            cancel.check()?;
            let hi = lo.saturating_add(4095).min(end);
            let (now, later) = rest.split_at(rest.partition_point(|&id| id <= hi));
            rest = later;
            let mut error = None;
            let (_, complete) = visit_query_records_with_scratch(
                self.db,
                lo,
                hi,
                &mut header_bytes,
                &Selected(now),
                || cancel.check().is_err(),
                |h| match sink.replay(&mut replay, h) {
                    Ok(matched) => {
                        if matched {
                            count += 1;
                            if retain.is_none_or(|n| found.len() < n) {
                                found.push(h.id());
                            }
                        }
                        true
                    }
                    Err(e) => {
                        error = Some(e);
                        false
                    }
                },
            )?;
            if let Some(e) = error {
                return Err(e);
            }
            cancel.check()?;
            if !complete {
                return Err(q::QueryError::Backend("native query execution").into());
            }
        }
        Ok((found, count))
    }

    /// The records of ascending `ids` for which `test` holds.
    fn replay_selected(
        &self,
        mut test: impl FnMut(&mut crate::bridge::search::SelectedReplay<'_>, GameHeaderRef<'_>) -> Result<bool>,
        ids: &[u32],
        retain: Option<usize>,
        cancel: q::Cancellation<'_>,
    ) -> Result<(Vec<u32>, u64)> {
        let mut replay = crate::bridge::search::SelectedReplay::new(self.db);
        replay_selected_records!(self.db, ids, retain, cancel, h => test(&mut replay, h))
    }

    fn scan_ids_fast(
        &self,
        query: &q::Query,
        first_id: u32,
        last_id: u32,
        cancel: q::Cancellation<'_>,
        accept: impl FnMut(GameId, GameHeaderRef<'_>) -> Result<bool>,
    ) -> Result<chessdb_exec::query::ExecutionDiagnostics> {
        cancel.check()?;
        Self::validate_scope(query)?;
        let caps = self.capabilities();
        let plan = chessdb_exec::query::ReplayPlan::new(query, &caps)?;
        let prefix = if plan.residual_mainline_kernel().is_some() {
            NativeHeaderExpr::try_prefix(self.db, query, &caps, cancel)?
        } else {
            None
        };
        self.scan_ids_fast_with_plan(query, &plan, prefix.as_ref(), first_id, last_id, cancel, accept)
    }

    #[allow(clippy::too_many_arguments)]
    fn scan_ids_fast_with_plan(
        &self,
        query: &q::Query,
        plan: &chessdb_exec::query::ReplayPlan,
        prefix: Option<&NativeHeaderExpr<'_>>,
        first_id: u32,
        last_id: u32,
        cancel: q::Cancellation<'_>,
        mut accept: impl FnMut(GameId, GameHeaderRef<'_>) -> Result<bool>,
    ) -> Result<chessdb_exec::query::ExecutionDiagnostics> {
        cancel.check()?;
        let mut diagnostics = new_diagnostics(!plan.needs_replay() && !query.references_annotations());
        let kernel = plan.mainline_kernel();
        let residual_kernel = plan.residual_mainline_kernel();
        let scalar_meta_only = !expr_any_atom(query.expression(), &mut |a| match a {
            q::RecordAtom::Metadata(m) => m.fields().any(|f| matches!(f, q::Field::Text(_) | q::Field::TimeControl)),
            _ => false,
        });
        if kernel.is_none() && !(residual_kernel.is_some() && prefix.is_some()) && !scalar_meta_only {
            return self.scan_ids(query, first_id, last_id, cancel, |id, view| accept(id, view.header));
        }
        let mut replay = crate::bridge::search::SelectedReplay::new(self.db);
        let mut state = (kernel.is_none() && !(residual_kernel.is_some() && prefix.is_some())).then(|| plan.state());
        let mut header_bytes = Vec::new();
        let mut scratch = String::new();
        let cancelled = || cancel.check().is_err();
        let eligible = Eligible(query.eligibility());
        let mut stopped = false;
        for (first, last) in ranges_sized(self.db, first_id, last_id, 4096) {
            let mut error = None;
            let (_, complete) =
                visit_query_records_with_scratch(self.db, first, last, &mut header_bytes, &eligible, cancelled, |h| {
                    let result = (|| -> Result<bool> {
                        cancel.check()?;
                        diagnostics.eligible_headers += 1;
                        let matches = if let Some(k) = &kernel {
                            diagnostics.replayed_records += 1;
                            replay_kernel(&mut replay, h, k, cancel)?
                        } else if let (Some(k), Some(pref)) = (&residual_kernel, prefix) {
                            match pref.evaluate(h) {
                                Ok(q::Truth::No) => {
                                    diagnostics.header_rejected += 1;
                                    false
                                }
                                Ok(q::Truth::Yes) => {
                                    diagnostics.replayed_records += 1;
                                    replay_kernel(&mut replay, h, k, cancel)?
                                }
                                Ok(q::Truth::Unknown) => {
                                    diagnostics.replayed_records += 1;
                                    let _ = replay_kernel(&mut replay, h, k, cancel)?;
                                    false
                                }
                                Err(e) => {
                                    diagnostics.replayed_records += 1;
                                    let _ = replay_kernel(&mut replay, h, k, cancel)?;
                                    return Err(e.into());
                                }
                            }
                        } else {
                            let scalar = ScalarFacts(h);
                            let st = state.as_mut().expect("general replay state");
                            if let Some(answer) = plan.header_decision(&scalar, &mut scratch) {
                                if answer {
                                    diagnostics.header_accepted += 1;
                                } else {
                                    diagnostics.header_rejected += 1;
                                }
                                answer
                            } else {
                                st.reset();
                                diagnostics.replayed_records += 1;
                                if !plan.needs_variations() && query.projection() == q::Projection::Ids {
                                    replay_mainline_membership(&mut replay, h, st, cancel, !plan.is_terminal())?;
                                } else {
                                    replay_mainline(&mut replay, h, st, cancel)?;
                                }
                                st.finish(&scalar, &mut scratch)?.0 == q::Truth::Yes
                            }
                        };
                        if matches {
                            diagnostics.matches += 1;
                            return accept(GameId(u64::from(h.id())), h);
                        }
                        Ok(true)
                    })();
                    match result {
                        Ok(v) => {
                            stopped = !v;
                            v
                        }
                        Err(e) => {
                            error = Some(e);
                            false
                        }
                    }
                })?;
            if let Some(e) = error {
                return Err(e);
            }
            cancel.check()?;
            if stopped {
                break;
            }
            if !complete {
                return Err(q::QueryError::Backend("native query execution").into());
            }
        }
        cancel.check()?;
        Ok(diagnostics)
    }
    fn scan_ids(
        &self,
        query: &q::Query,
        first_id: u32,
        last_id: u32,
        cancel: q::Cancellation<'_>,
        mut accept: impl FnMut(GameId, &View<'_, '_>) -> Result<bool>,
    ) -> Result<chessdb_exec::query::ExecutionDiagnostics> {
        cancel.check()?;
        Self::validate_scope(query)?;
        let plan = chessdb_exec::query::ReplayPlan::new(query, &self.capabilities())?;
        let mut diagnostics = new_diagnostics(!plan.needs_replay() && !query.references_annotations());
        let kernel = plan.mainline_kernel();
        let board_only = query.projection() == q::Projection::Ids && !plan.needs_variations() && !plan.is_terminal();
        let mut values = HeaderValues::new(self.db, query, cancel)?;
        values.set_annotation_predicates(plan.annotation_predicates());
        let mut replay = crate::bridge::search::SelectedReplay::new(self.db);
        let mut state = plan.state();
        let mut header_bytes = Vec::new();
        let cancelled = || cancel.check().is_err();
        let mut stopped = false;
        for (first, last) in ranges_sized(self.db, first_id, last_id, 4096) {
            let mut error = None;
            let (_, complete) = visit_query_records_with_scratch(
                self.db,
                first,
                last,
                &mut header_bytes,
                &Eligible(query.eligibility()),
                cancelled,
                |h| {
                    let result = (|| -> Result<bool> {
                        cancel.check()?;
                        values.with_view(h, |view, scratch| {
                            diagnostics.eligible_headers += 1;
                            let mut replayed = false;
                            let (matches, header_only) = if let Some(k) = &kernel {
                                replayed = true;
                                (replay_kernel(&mut replay, h, k, cancel)?, false)
                            } else if plan.needs_replay() {
                                let answer = plan.header_decision(view, scratch).or_else(|| {
                                    if !query.references_annotations() {
                                        return None;
                                    }
                                    let answer = plan.annotation_decision(view, scratch, 0);
                                    if answer.is_none() {
                                        // A speculative evaluation error must be retried only if the
                                        // final expression needs that fact, not leak out of the view.
                                        view.annotation_scratch.borrow_mut().error.take();
                                    }
                                    answer
                                });
                                if let Some(answer) = answer {
                                    (answer, !query.references_annotations())
                                } else {
                                    state.reset();
                                    replayed = true;
                                    if !plan.needs_variations() && query.projection() == q::Projection::Ids {
                                        replay_mainline_membership(&mut replay, h, &mut state, cancel, board_only)?;
                                    } else {
                                        replay_mainline(&mut replay, h, &mut state, cancel)?;
                                    }
                                    (state.finish(view, scratch)?.0 == q::Truth::Yes, false)
                                }
                            } else {
                                state.reset();
                                (state.finish(view, scratch)?.0 == q::Truth::Yes, !query.references_annotations())
                            };
                            let annotations = view.annotation_scratch.borrow();
                            diagnostics.replayed_records += u64::from(replayed);
                            *diagnostics.annotation_payload_records.get_or_insert(0) +=
                                u64::from(annotations.inspected);
                            *diagnostics.annotation_topology_records.get_or_insert(0) +=
                                u64::from(annotations.topology.ready && !annotations.topology.indices.is_empty());
                            if header_only {
                                if matches {
                                    diagnostics.header_accepted += 1;
                                } else {
                                    diagnostics.header_rejected += 1;
                                }
                            }
                            if matches {
                                diagnostics.matches += 1;
                                return accept(GameId(u64::from(view.header.id())), view);
                            }
                            Ok(true)
                        })
                    })();
                    match result {
                        Ok(v) => {
                            stopped = !v;
                            v
                        }
                        Err(e) => {
                            error = Some(e);
                            false
                        }
                    }
                },
            )?;
            if let Some(e) = error {
                return Err(e);
            }
            cancel.check()?;
            if stopped {
                break;
            }
            if !complete {
                return Err(q::QueryError::Backend("native query execution").into());
            }
        }
        cancel.check()?;
        Ok(diagnostics)
    }
    /// Exact first-mainline continuation statistics and a bounded ranked
    /// record page. Uses native headers and the selected replay decoder;
    /// no annotated game, variation tree or persistent aggregate cache.
    pub fn opening_page(
        &self,
        query: &q::Query,
        target: &q::ExactPosition,
        request: &q::PageRequest,
        cancel: q::Cancellation<'_>,
    ) -> Result<chessdb_exec::query::ExplorerPage> {
        self.opening_mode(query, target, request, cancel, chessdb_exec::query::ExplorerOutput::Combined)
    }
    /// Exact continuation aggregates independent of ranking and pagination.
    pub fn opening_statistics(
        &self,
        query: &q::Query,
        target: &q::ExactPosition,
        cancel: q::Cancellation<'_>,
    ) -> Result<q::OpeningStatistics> {
        let selection = query.clone().with_sort(q::Sort::Id);
        Ok(self
            .opening_mode(
                &selection,
                target,
                &q::PageRequest::new(1)?,
                cancel,
                chessdb_exec::query::ExplorerOutput::Statistics,
            )?
            .into_statistics(&selection, target))
    }
    /// Exact explorer membership count, without rankings or score aggregation.
    pub fn opening_count(
        &self,
        query: &q::Query,
        target: &q::ExactPosition,
        cancel: q::Cancellation<'_>,
    ) -> Result<u64> {
        let selection = query.clone().with_sort(q::Sort::Id);
        Ok(self
            .opening_mode(
                &selection,
                target,
                &q::PageRequest::count_only(),
                cancel,
                chessdb_exec::query::ExplorerOutput::Rows,
            )?
            .total)
    }
    /// Exact query membership count, without ranking or collecting witnesses.
    pub fn count(&self, query: &q::Query, cancel: q::Cancellation<'_>) -> Result<u64> {
        let selection = query.clone().with_sort(q::Sort::Id);
        let caps = self.capabilities();
        if let Some(plan) = NativeHeaderExpr::try_new(self.db, &selection, &caps, cancel)? {
            return Ok(self
                .header_range_u32(&plan, selection.eligibility(), 1, self.db.records(), Some(0), cancel)?
                .1
                .matches);
        }
        self.page(&selection, &q::PageRequest::count_only(), cancel)?
            .exact_total
            .ok_or_else(|| q::QueryError::Backend("native query execution").into())
    }
    /// Prepare an owned, snapshot-bound opening explorer result under explicit
    /// retained/working byte and match limits.
    pub fn prepare_opening(
        &self,
        query: &q::Query,
        target: &q::ExactPosition,
        limits: chessdb::read::OpeningPreparationLimits,
        cancel: q::Cancellation<'_>,
    ) -> Result<chessdb_exec::query::PreparedOpeningRows> {
        cancel.check()?;
        if query.eligibility() == q::Eligibility::GuidingTexts {
            return Err(q::QueryError::Unsupported("guiding texts have no opening position").into());
        }
        let caps = self.capabilities();
        let selection = query.clone().with_sort(q::Sort::Id);
        let (mut builder, compiled_meta) = chessdb_exec::query::PreparedOpeningRowsBuilder::with_metadata(
            self.snapshot,
            &selection,
            target,
            limits,
            &caps,
        )?;
        let header_expr = NativeHeaderExpr::try_new(self.db, &selection, &caps, cancel)?;
        let mut values =
            if header_expr.is_none() { Some(HeaderValues::new(self.db, &selection, cancel)?) } else { None };
        let mut replay = crate::bridge::search::SelectedReplay::new(self.db);
        let mut header_bytes = Vec::new();
        let cancelled = || cancel.check().is_err();
        let eligible = Eligible(selection.eligibility());
        for (first, last) in ranges_sized(self.db, 1, 0, 4096) {
            let mut error = None;
            let (_, complete) =
                visit_query_records_with_scratch(self.db, first, last, &mut header_bytes, &eligible, cancelled, |h| {
                    let result = (|| -> Result<()> {
                        cancel.check()?;
                        let header_matches = if let Some(expr) = &header_expr {
                            expr.evaluate(h)? == q::Truth::Yes
                        } else if let Some(vals) = &mut values {
                            vals.with_view(h, |view, scratch| {
                                Ok(compiled_meta.evaluate(view, scratch)? == q::Truth::Yes)
                            })?
                        } else {
                            false
                        };
                        if header_matches {
                            let mut sink = OpeningSink { target, cancel, last: None, found: None, done: false, ply: 0 };
                            replay.walk_with_start(h, &mut sink, OpeningSink::start)?;
                            cancel.check()?;
                            sink.terminal();
                            if let Some((ply, next)) = sink.found {
                                builder.push(q::ExplorerRow { id: GameId(u64::from(h.id())), ply, next })?;
                            }
                        }
                        Ok(())
                    })();
                    if let Err(e) = result {
                        error = Some(e);
                        false
                    } else {
                        true
                    }
                })?;
            if let Some(e) = error {
                return Err(e);
            }
            cancel.check()?;
            if !complete {
                return Err(q::QueryError::Backend("native query execution").into());
            }
        }
        cancel.check()?;
        Ok(builder.finish())
    }
    /// Exact match count from an already prepared opening explorer handle.
    pub fn prepared_opening_count(
        &self,
        prepared: &chessdb_exec::query::PreparedOpeningRows,
        cancel: q::Cancellation<'_>,
    ) -> Result<u64> {
        Ok(prepared.count(self.snapshot, cancel)?)
    }
    /// Exact continuation aggregates from an already prepared opening explorer handle.
    pub fn prepared_opening_statistics(
        &self,
        prepared: &chessdb_exec::query::PreparedOpeningRows,
        cancel: q::Cancellation<'_>,
    ) -> Result<q::OpeningStatistics> {
        let mut dense_headers = PreparedV2Headers::dense(self.db, prepared);
        Ok(prepared.statistics(self.snapshot, &self.capabilities(), cancel, |id, stats| {
            let native = u32::try_from(id).map_err(|_| q::QueryError::Invalid("record id outside native range"))?;
            if let Some(headers) = &mut dense_headers {
                stats.observe(&ScalarFacts(headers.header(native)?))
            } else {
                let h = self.db.header_ref(native).map_err(|_| q::QueryError::Undecodable("prepared record header"))?;
                stats.observe(&ScalarFacts(h))
            }
        })?)
    }
    /// Ranked page of matching first-occurrence rows from an already prepared opening explorer handle.
    pub fn prepared_opening_rows(
        &self,
        prepared: &chessdb_exec::query::PreparedOpeningRows,
        query: &q::Query,
        target: &q::ExactPosition,
        request: &q::PageRequest,
        cancel: q::Cancellation<'_>,
    ) -> Result<q::OpeningRows> {
        let mut dense_headers = PreparedV2Headers::dense(self.db, prepared);
        Ok(prepared.rows(self.snapshot, query, target, request, &self.capabilities(), cancel, |id, sort| {
            let native = u32::try_from(id).map_err(|_| q::QueryError::Invalid("record id outside native range"))?;
            if let Some(headers) = &mut dense_headers {
                sort.key(id, &ScalarFacts(headers.header(native)?))
            } else {
                let h = self.db.header_ref(native).map_err(|_| q::QueryError::Undecodable("prepared record header"))?;
                sort.key(id, &ScalarFacts(h))
            }
        })?)
    }
    /// Bounded ranked first-occurrence rows with an optional exact total.
    pub fn opening_rows(
        &self,
        query: &q::Query,
        target: &q::ExactPosition,
        request: &q::PageRequest,
        cancel: q::Cancellation<'_>,
    ) -> Result<q::OpeningRows> {
        Ok(self.opening_mode(query, target, request, cancel, chessdb_exec::query::ExplorerOutput::Rows)?.into_rows())
    }
    fn opening_mode(
        &self,
        query: &q::Query,
        target: &q::ExactPosition,
        request: &q::PageRequest,
        cancel: q::Cancellation<'_>,
        output: chessdb_exec::query::ExplorerOutput,
    ) -> Result<chessdb_exec::query::ExplorerPage> {
        cancel.check()?;
        if query.eligibility() == q::Eligibility::GuidingTexts {
            return Err(q::QueryError::Unsupported("guiding texts have no opening position").into());
        }
        let mut collector = chessdb_exec::query::ExplorerCollector::new_mode(
            self.snapshot,
            query,
            target,
            request,
            &self.capabilities(),
            output,
        )?;
        let first_id = if let Some(after) = collector.ordered_resume_after() {
            if after.0 >= u64::from(self.db.records()) {
                return Ok(collector.finish()?);
            }
            u32::try_from(after.0 + 1).map_err(|_| q::QueryError::ResourceLimit)?
        } else {
            1
        };
        let header_expr =
            NativeHeaderExpr::try_new(self.db, &query.clone().with_sort(q::Sort::Id), &self.capabilities(), cancel)?;
        let mut values = if header_expr.is_none() { Some(HeaderValues::new(self.db, query, cancel)?) } else { None };
        let mut replay = crate::bridge::search::SelectedReplay::new(self.db);
        let mut header_bytes = Vec::new();
        let cancelled = || cancel.check().is_err();
        for (first, last) in ranges_sized(self.db, first_id, 0, 4096) {
            let mut error = None;
            let (_, complete) = visit_query_records_with_scratch(
                self.db,
                first,
                last,
                &mut header_bytes,
                &Eligible(query.eligibility()),
                cancelled,
                |h| {
                    let result = (|| -> Result<()> {
                        cancel.check()?;
                        let matches_header = if let Some(expr) = &header_expr {
                            expr.evaluate(h)? == q::Truth::Yes
                        } else if let Some(vals) = &mut values {
                            vals.with_view(h, |view, scratch| Ok(collector.matches_header(view, scratch)?))?
                        } else {
                            false
                        };
                        if matches_header {
                            let mut sink = OpeningSink { target, cancel, last: None, found: None, done: false, ply: 0 };
                            replay.walk_with_start(h, &mut sink, OpeningSink::start)?;
                            cancel.check()?;
                            sink.terminal();
                            if let Some((ply, next)) = sink.found {
                                collector.push(GameId(u64::from(h.id())), ply, next, &ScalarFacts(h))?;
                            }
                        }
                        Ok(())
                    })();
                    match result {
                        Ok(()) => !collector.ordered_id_complete(),
                        Err(e) => {
                            error = Some(e);
                            false
                        }
                    }
                },
            )?;
            if let Some(e) = error {
                return Err(e);
            }
            cancel.check()?;
            if collector.ordered_id_complete() {
                break;
            }
            if !complete {
                return Err(q::QueryError::Backend("native query execution").into());
            }
        }
        cancel.check()?;
        Ok(collector.finish()?)
    }
    /// Visit borrowed logical annotations from one native record without
    /// replaying moves. Native attachment indices are retained until a
    /// canonical branch mapper is qualified. The callback is transient.
    /// This raw reader does not apply query eligibility; callers selecting
    /// records must enforce their explicit record scope.
    pub fn visit_annotations(
        &self,
        id: GameId,
        demand: q::annotation::Demand,
        scratch: &mut Vec<u8>,
        visit: impl FnMut(q::annotation::AnnotationRef<'_>) -> q::Result<()>,
        cancel: q::Cancellation<'_>,
    ) -> Result<bool> {
        cancel.check()?;
        let native = u32::try_from(id).map_err(|_| q::QueryError::Invalid("record id outside native range"))?;
        let h = self.db.header_ref(native)?;
        visit_native_annotations(
            self.db,
            &h,
            scratch,
            &mut AnnotationTopology::new(self.db),
            demand,
            false,
            visit,
            cancel,
        )
    }
    /// Visit borrowed annotations with canonical move paths and record-relative
    /// plies. Only the requested native attachment indices are replayed.
    /// Unmapped indices remain unresolved; initial-position identity is not
    /// inferred from record-level comments.
    pub fn visit_resolved_annotations(
        &self,
        id: GameId,
        demand: q::annotation::Demand,
        scratch: &mut Vec<u8>,
        visit: impl FnMut(q::annotation::AnnotationRef<'_>) -> q::Result<()>,
        cancel: q::Cancellation<'_>,
    ) -> Result<bool> {
        cancel.check()?;
        let native = u32::try_from(id).map_err(|_| q::QueryError::Invalid("record id outside native range"))?;
        let h = self.db.header_ref(native)?;
        visit_native_annotations(
            self.db,
            &h,
            scratch,
            &mut AnnotationTopology::new(self.db),
            demand,
            true,
            visit,
            cancel,
        )
    }
    /// Evaluate one eligible native record and return witnesses attributed
    /// to individual positive existential clauses. None means nonmembership,
    /// Some(empty) means membership without a positive witness.
    pub fn record_witnesses(
        &self,
        id: chessdb::GameId,
        query: &q::Query,
        cancel: q::Cancellation<'_>,
    ) -> Result<Option<Vec<q::Witness>>> {
        cancel.check()?;
        Self::validate_scope(query)?;
        let plan = chessdb_exec::query::ReplayPlan::new(query, &self.witness_capabilities())?;
        let native = u32::try_from(id).map_err(|_| q::QueryError::Invalid("record id outside native range"))?;
        let h = self.db.header_ref(native)?;
        if !Eligible(query.eligibility()).accepts(native, &h) {
            return Ok(None);
        }
        let mut values = HeaderValues::new(self.db, query, cancel)?;
        values.set_annotation_predicates(plan.annotation_predicates());
        let mut state = plan.state();
        let rejected = values.with_view(h, |view, scratch| Ok(plan.header_decision(view, scratch) == Some(false)))?;
        if rejected {
            return Ok(None);
        }
        if plan.needs_replay() {
            replay_mainline(&mut crate::bridge::search::SelectedReplay::new(self.db), h, &mut state, cancel)?;
        }
        cancel.check()?;
        values.with_view(h, |view, scratch| {
            let (truth, witnesses) = state.finish(view, scratch)?;
            Ok((truth == q::Truth::Yes).then(|| witnesses.to_vec()))
        })
    }
}
struct HeaderValues<'db, 'c> {
    db: &'db Database,
    cancel: q::Cancellation<'c>,
    annotation_scratch: std::cell::RefCell<AnnotationScratch<'db>>,
    annotation_predicates: Vec<chessdb_exec::annotation::Compiled>,
    players: Option<&'db FoldedTable>,
    tournaments: Option<&'db FoldedTable>,
    annotators: Option<&'db FoldedTable>,
    sources: Option<&'db FoldedTable>,
    flags: Option<&'db std::collections::BTreeMap<i64, u8>>,
    twocbh: bool,
    needs_eco: bool,
    needs_round: bool,
    white: String,
    black: String,
    annotator: String,
    author: String,
    scratch: String,
}
impl<'db, 'c> HeaderValues<'db, 'c> {
    fn new(db: &'db Database, query: &q::Query, cancel: q::Cancellation<'c>) -> Result<Self> {
        let mut flags = Fields::default();
        flags.visit(query.expression());
        let cancelled = || cancel.check().is_err();
        Ok(Self {
            db,
            cancel,
            annotation_scratch: std::cell::RefCell::new(AnnotationScratch::new(db)),
            annotation_predicates: Vec::new(),
            players: if flags.players { Some(names::cached(db, Table::Player, &cancelled)?) } else { None },
            tournaments: if flags.tournaments { Some(names::cached(db, Table::Tournament, &cancelled)?) } else { None },
            annotators: if query.references(q::Field::Text(q::TextField::Annotator)) {
                Some(names::cached(db, Table::Annotator, &cancelled)?)
            } else {
                None
            },
            sources: if query.references(q::Field::Text(q::TextField::Source)) {
                Some(names::cached(db, Table::Source, &cancelled)?)
            } else {
                None
            },
            flags: if query.references(q::Field::TimeControl) {
                Some(names::tournament_flags(db, &cancelled)?)
            } else {
                None
            },
            twocbh: db.entity_source().as_twocbh().is_some(),
            needs_eco: query.references(q::Field::Text(q::TextField::Eco)),
            needs_round: query.references(q::Field::Text(q::TextField::Round)),
            white: String::new(),
            black: String::new(),
            annotator: String::new(),
            author: String::new(),
            scratch: String::new(),
        })
    }
    fn set_annotation_predicates(&mut self, predicates: Vec<&chessdb_exec::annotation::Compiled>) {
        self.annotation_predicates = predicates.into_iter().cloned().collect();
        self.annotation_scratch.get_mut().truths.resize(self.annotation_predicates.len(), None);
    }
    fn with_view<R>(
        &mut self,
        h: GameHeaderRef<'_>,
        f: impl FnOnce(&View<'_, '_>, &mut String) -> Result<R>,
    ) -> Result<R> {
        let game = h.kind() == RecordKind::Game;
        let white_id = if game { h.white() } else { -1 };
        let black_id = if game { h.black() } else { -1 };
        let w = player(self.players, white_id, self.twocbh, &mut self.white);
        let b = player(self.players, black_id, self.twocbh, &mut self.black);
        let (white_last, white_first) = tournament(self.players, white_id, self.twocbh);
        let (black_last, black_first) = tournament(self.players, black_id, self.twocbh);
        let author =
            player(self.players, h.as_twocbh().map_or(-1, |v| v.analysis_author()), self.twocbh, &mut self.author);
        let (event, site) = tournament(self.tournaments, h.tournament(), self.twocbh);
        let annotator = player(self.annotators, h.annotator(), self.twocbh, &mut self.annotator);
        let source = self.sources.map_or(q::Fact::Unsupported, |t| {
            t.fields(h.source()).map_or_else(|| absent(h.source(), self.twocbh), |(title, _)| value(title))
        });
        let flags = self.flags.as_ref().map_or(q::Fact::Unsupported, |f| {
            f.get(&h.tournament()).copied().map_or_else(
                || if h.tournament() < 0 { q::Fact::Missing } else { q::Fact::Undecodable },
                q::Fact::Value,
            )
        });
        let eco = if self.needs_eco { h.eco().code_text() } else { None };
        let mut round = [0; ROUND_TEXT_BYTES];
        let round = if self.needs_round {
            let (r, s) = h.round();
            round_text(r, s, &mut round)
        } else {
            ""
        };
        self.annotation_scratch.get_mut().reset_record();
        let view = View {
            db: self.db,
            cancel: self.cancel,
            annotation_scratch: &self.annotation_scratch,
            annotation_predicates: &self.annotation_predicates,
            header: h,
            white: w,
            black: b,
            white_last,
            white_first,
            black_last,
            black_first,
            author,
            analysis_title: std::cell::OnceCell::new(),
            title_error_used: std::cell::Cell::new(false),
            event,
            site,
            annotator,
            source,
            flags,
            eco: eco.as_ref().and_then(|v| std::str::from_utf8(v).ok()),
            round,
        };
        let result = f(&view, &mut self.scratch);
        if result.is_err()
            && view.title_error_used.get()
            && let Some(Err(e)) = view.analysis_title.into_inner()
        {
            return Err(e.into());
        }
        if let Some(e) = self.annotation_scratch.get_mut().error.take() {
            return Err(e.into());
        }
        result
    }
}
use cbvault_chess::decode::MoveSink;
use chessdb::{GameId, OccurrenceRef};
use gigachess::Board;
/// Native decoder feeds the shared evaluator at each pre-move endpoint.
/// The terminal endpoint is emitted on resume/end, including empty lines.
// The outer Option distinguishes no occurrence from a terminal occurrence.
struct OpeningSink<'a, 'c> {
    target: &'a q::ExactPosition,
    cancel: q::Cancellation<'c>,
    last: Option<Board>,
    found: Option<(u32, Option<u16>)>,
    ply: u32,
    done: bool,
}
impl OpeningSink<'_, '_> {
    fn start(&mut self, b: &Board) -> bool {
        self.last = Some(*b);
        self.stopped()
    }
    fn terminal(&mut self) {
        if !self.done && self.found.is_none() && self.last.as_ref().is_some_and(|b| self.target.holds(b)) {
            self.found = Some((self.ply, None));
        }
    }
}
impl MoveSink for OpeningSink<'_, '_> {
    fn play(&mut self, b: &Board, mv: u16, _: bool) {
        if self.target.holds(b) {
            self.found = Some((self.ply, Some(mv)));
        }
    }
    fn played(&mut self, b: &Board) {
        self.ply += 1;
        self.last = Some(*b);
    }
    fn branch(&mut self) {}
    fn resume(&mut self) {
        self.terminal();
        self.done = true;
    }
    fn stopped(&self) -> bool {
        self.done || self.found.is_some() || self.cancel.check().is_err()
    }
    fn wants_checkers(&self) -> bool {
        false
    }
    fn wants_variation_caches(&self) -> bool {
        false
    }
}

struct Branch {
    path: Vec<u32>,
    base: u32,
    prefix: Vec<q::Persistence>,
}
struct ReplaySink<'state, 'plan, 'cancel> {
    state: &'state mut chessdb_exec::query::ReplayState<'plan>,
    cancel: q::Cancellation<'cancel>,
    id: GameId,
    labels: Option<q::MoveLabels>,
    ply: u32,
    base: u32,
    path: Vec<u32>,
    last: Option<Board>,
    pending: Vec<Branch>,
    pre: Vec<q::Persistence>,
    at_root: bool,
    checkers: bool,
    variation_checkers: bool,
    done: bool,
    error: Option<q::QueryError>,
}
impl ReplaySink<'_, '_, '_> {
    fn start(&mut self, b: &Board) -> bool {
        self.labels = Some(q::MoveLabels::new(b));
        self.last = Some(*b);
        self.stopped()
    }
    fn endpoint(&mut self, b: Option<&Board>, next: Option<u16>) {
        if self.error.is_some() {
            return;
        }
        let endpoint = OccurrenceRef { game: self.id, variation: &self.path, ply: self.ply, next };
        let result = if self.at_root {
            self.at_root = false;
            self.state.branch_root(endpoint)
        } else {
            match (b, self.labels) {
                (Some(b), Some(labels)) => self.state.observe_native(b, labels, endpoint),
                _ => Err(q::QueryError::Backend("native query execution")),
            }
        };
        if let Err(e) = result {
            self.error = Some(e);
        }
    }
    fn terminal(&mut self) {
        if !self.done && !self.state.decided() {
            let b = self.last;
            self.endpoint(b.as_ref(), None);
        }
    }
}
impl MoveSink for ReplaySink<'_, '_, '_> {
    fn play(&mut self, b: &Board, mv: u16, _: bool) {
        self.endpoint(Some(b), Some(mv));
        // Decoder callbacks cannot skip a single branch without walking its
        // token stream. Only a mainline-only query may stop here.
        if !self.state.needs_variations()
            && self.labels.is_some_and(|labels| self.state.line_exhausted(labels, self.ply, false))
        {
            self.done = true;
        }
        if self.state.needs_variations() {
            self.state.save_prefix(&mut self.pre);
        }
    }
    fn played(&mut self, b: &Board) {
        if let Some(n) = self.ply.checked_add(1) {
            self.ply = n;
            self.last = Some(*b);
        } else {
            self.error = Some(q::QueryError::ResourceLimit);
        }
    }
    fn branch(&mut self) {
        if !self.state.needs_variations() {
            return;
        }
        let Some(base) = self.ply.checked_sub(1) else {
            self.error = Some(q::QueryError::Backend("native query execution"));
            return;
        };
        let Some(local) = base.checked_sub(self.base) else {
            self.error = Some(q::QueryError::Backend("native query execution"));
            return;
        };
        let Some(path) = crate::bridge::alternative_path(&self.path, local) else {
            self.error = Some(q::QueryError::ResourceLimit);
            return;
        };
        self.pending.push(Branch { path, base, prefix: self.pre.clone() });
    }
    fn resume(&mut self) {
        self.terminal();
        if !self.state.needs_variations() {
            self.done = true;
            return;
        }
        let Some(branch) = self.pending.pop() else {
            self.error = Some(q::QueryError::Backend("native query execution"));
            return;
        };
        if let Err(e) = self.state.restore_prefix(&branch.prefix) {
            self.error = Some(e);
            return;
        }
        self.path = branch.path;
        self.ply = branch.base;
        self.base = branch.base;
        self.last = None;
        self.at_root = true;
    }
    fn stopped(&self) -> bool {
        self.done || self.error.is_some() || self.cancel.check().is_err() || self.state.decided()
    }
    fn wants_checkers(&self) -> bool {
        self.checkers
    }
    fn wants_variation_caches(&self) -> bool {
        self.variation_checkers
    }
}

/// Zero-allocation stack-resident mainline ID-only kernel sink: observes boards
/// in place without copying a 96-byte `Option<Board>` on every ply.
struct KernelSink<'a, 'p, 'c> {
    kernel: &'p chessdb_exec::query::MainlineKernel<'a>,
    state: Option<chessdb_exec::query::MainlineKernelState<'a>>,
    cancel: q::Cancellation<'c>,
    ply: u32,
    done: bool,
    overflow: bool,
}
impl KernelSink<'_, '_, '_> {
    #[inline]
    fn start(&mut self, b: &Board) -> bool {
        let mut st = self.kernel.state(b);
        st.observe_board(b, 0);
        let done = st.done();
        self.state = Some(st);
        self.done = done;
        done || self.cancel.check().is_err()
    }
}
impl MoveSink for KernelSink<'_, '_, '_> {
    #[inline]
    fn play(&mut self, b: &Board, mv: u16, _: bool) {
        if !self.done
            && let Some(state) = &mut self.state
        {
            state.advance_move(b, mv);
        }
    }
    #[inline]
    fn played(&mut self, b: &Board) {
        if self.done {
            return;
        }
        if let Some(ply) = self.ply.checked_add(1) {
            self.ply = ply;
            if let Some(state) = &mut self.state {
                state.observe_board(b, ply);
                self.done = state.done();
            }
        } else {
            self.overflow = true;
        }
    }
    fn branch(&mut self) {}
    fn resume(&mut self) {
        self.done = true;
    }
    #[inline]
    fn stopped(&self) -> bool {
        self.done || self.overflow || self.cancel.check().is_err()
    }
    fn wants_checkers(&self) -> bool {
        false
    }
    fn wants_variation_caches(&self) -> bool {
        false
    }
}
fn replay_kernel(
    replay: &mut crate::bridge::search::SelectedReplay<'_>,
    h: GameHeaderRef<'_>,
    kernel: &chessdb_exec::query::MainlineKernel<'_>,
    cancel: q::Cancellation<'_>,
) -> Result<bool> {
    let mut sink = KernelSink { kernel, state: None, cancel, ply: 0, done: false, overflow: false };
    replay.walk_with_start(h, &mut sink, KernelSink::start)?;
    cancel.check()?;
    if sink.overflow {
        return Err(q::QueryError::ResourceLimit.into());
    }
    Ok(sink.state.ok_or(q::QueryError::Backend("native query execution"))?.found())
}

// ID-only mainline execution needs neither a variation stack nor saved
// occurrence paths. Non-terminal queries observe boards directly in `start` and
// `played` and advance material epochs in `play` without copying a 96-byte Board.
struct MainlineMembership<'s, 'p, 'c> {
    state: &'s mut chessdb_exec::query::ReplayState<'p>,
    cancel: q::Cancellation<'c>,
    id: GameId,
    labels: Option<q::MoveLabels>,
    ply: u32,
    last: Option<Board>,
    board_only: bool,
    checkers: bool,
    done: bool,
    error: Option<q::QueryError>,
}
impl MainlineMembership<'_, '_, '_> {
    fn start(&mut self, board: &Board) -> bool {
        let labels = q::MoveLabels::new(board);
        self.labels = Some(labels);
        if self.board_only {
            self.observe_board_only(board, labels);
        } else {
            self.last = Some(*board);
        }
        self.stopped()
    }
    #[inline]
    fn observe_board_only(&mut self, board: &Board, labels: q::MoveLabels) {
        if self.done || self.error.is_some() {
            return;
        }
        if let Err(e) = self.state.observe_mainline_id_board(board, labels, self.id, self.ply) {
            self.error = Some(e);
            return;
        }
        self.done = self.state.line_exhausted(labels, self.ply.saturating_add(1), false);
    }
    #[inline]
    fn observe(&mut self, board: &Board, next: Option<u16>) {
        if self.done || self.error.is_some() {
            return;
        }
        let labels = self.labels.expect("initialized native start");
        if let Err(e) = self.state.observe_native(
            board,
            labels,
            OccurrenceRef { game: self.id, variation: &[], ply: self.ply, next },
        ) {
            self.error = Some(e);
            return;
        }
        self.done = self.state.line_exhausted(labels, self.ply, false);
    }
    fn terminal(&mut self) {
        if !self.board_only
            && !self.done
            && let Some(board) = self.last
        {
            self.observe(&board, None);
        }
        self.done = true;
    }
}
impl MoveSink for MainlineMembership<'_, '_, '_> {
    #[inline]
    fn play(&mut self, board: &Board, mv: u16, _: bool) {
        if self.board_only {
            self.state.advance_move(board, mv);
        } else {
            self.observe(board, Some(mv));
        }
    }
    #[inline]
    fn played(&mut self, board: &Board) {
        if self.done || self.error.is_some() {
            return;
        }
        let Some(ply) = self.ply.checked_add(1) else {
            self.error = Some(q::QueryError::ResourceLimit);
            return;
        };
        self.ply = ply;
        if self.board_only {
            let labels = self.labels.expect("initialized native start");
            self.observe_board_only(board, labels);
        } else {
            self.last = Some(*board);
        }
    }
    fn branch(&mut self) {}
    fn resume(&mut self) {
        self.terminal();
    }
    #[inline]
    fn stopped(&self) -> bool {
        self.done || self.error.is_some() || self.cancel.check().is_err()
    }
    fn wants_checkers(&self) -> bool {
        self.checkers
    }
    fn wants_variation_caches(&self) -> bool {
        false
    }
}
fn replay_mainline_membership(
    replay: &mut crate::bridge::search::SelectedReplay<'_>,
    h: GameHeaderRef<'_>,
    state: &mut chessdb_exec::query::ReplayState<'_>,
    cancel: q::Cancellation<'_>,
    board_only: bool,
) -> Result<()> {
    let checkers = state.needs_checkers();
    let mut sink = MainlineMembership {
        state,
        cancel,
        id: GameId(u64::from(h.id())),
        labels: None,
        ply: 0,
        last: None,
        board_only,
        checkers,
        done: false,
        error: None,
    };
    replay.walk_with_start(h, &mut sink, MainlineMembership::start)?;
    cancel.check()?;
    sink.terminal();
    if let Some(e) = sink.error {
        return Err(e.into());
    }
    Ok(())
}

fn replay_mainline(
    replay: &mut crate::bridge::search::SelectedReplay<'_>,
    h: GameHeaderRef<'_>,
    state: &mut chessdb_exec::query::ReplayState<'_>,
    cancel: q::Cancellation<'_>,
) -> Result<()> {
    let checkers = state.needs_checkers();
    let variation_checkers = state.needs_variation_checkers();
    let mut sink = ReplaySink {
        state,
        cancel,
        id: GameId(u64::from(h.id())),
        labels: None,
        ply: 0,
        base: 0,
        path: Vec::new(),
        last: None,
        pending: Vec::new(),
        pre: Vec::new(),
        at_root: false,
        checkers,
        variation_checkers,
        done: false,
        error: None,
    };
    replay.walk_with_start(h, &mut sink, ReplaySink::start)?;
    cancel.check()?;
    sink.terminal();
    if let Some(e) = sink.error {
        return Err(e.into());
    }
    Ok(())
}

/// The records of an ascending list, already accepted by the header stage.
struct Selected<'a>(&'a [u32]);
impl HeaderPredicate for Selected<'_> {
    fn accepts<H: Head>(&self, id: u32, _: &H) -> bool {
        self.0.binary_search(&id).is_ok()
    }
}

/// Tests the positions of a record for the "Attacks" page.
struct AttackSink<'a, 'c> {
    attacks: &'a super::Attacks,
    cancel: q::Cancellation<'c>,
    found: bool,
    done: bool,
}
impl AttackSink<'_, '_> {
    fn replay(&mut self, replay: &mut crate::bridge::search::SelectedReplay<'_>, h: GameHeaderRef<'_>) -> Result<bool> {
        (self.found, self.done) = (false, false);
        replay.walk_with_start(h, self, |sink, board| {
            sink.played(board);
            sink.found
        })?;
        self.cancel.check()?;
        Ok(self.found)
    }
}
impl MoveSink for AttackSink<'_, '_> {
    #[inline]
    fn play(&mut self, _: &Board, _: u16, _: bool) {}
    #[inline]
    fn played(&mut self, board: &Board) {
        if !self.stopped() {
            self.found = self.attacks.holds_validated(board);
        }
    }
    fn branch(&mut self) {}
    fn resume(&mut self) {
        self.done = !self.attacks.include_variations;
    }
    #[inline]
    fn stopped(&self) -> bool {
        self.found || self.done || self.cancel.check().is_err()
    }
    fn wants_variation_caches(&self) -> bool {
        false
    }
}

/// Replays records for a manoeuvre. Its buffers are reused between records.
struct ManoeuvreSink<'m, 'c> {
    compiled: &'m Manoeuvres,
    cancel: q::Cancellation<'c>,
    /// The state of the current line, and of the same line one move earlier.
    state: Vec<u32>,
    before: Vec<u32>,
    /// The open alternatives: their ply here, their states in `saved`.
    pending: Vec<u32>,
    saved: Vec<u32>,
    hits: u32,
    tactical: Box<Tactical>,
    ply: u32,
    found: bool,
    done: bool,
    overflow: bool,
}
impl<'m, 'c> ManoeuvreSink<'m, 'c> {
    fn new(compiled: &'m Manoeuvres, cancel: q::Cancellation<'c>) -> Self {
        Self {
            compiled,
            cancel,
            state: Vec::new(),
            before: Vec::new(),
            pending: Vec::new(),
            saved: Vec::new(),
            hits: 0,
            tactical: Box::default(),
            ply: 0,
            found: false,
            done: false,
            overflow: false,
        }
    }
    fn replay(&mut self, replay: &mut crate::bridge::search::SelectedReplay<'_>, h: GameHeaderRef<'_>) -> Result<bool> {
        self.compiled.reset(&mut self.state);
        self.pending.clear();
        self.saved.clear();
        (self.hits, self.ply) = (0, 0);
        (self.found, self.done, self.overflow) = (false, false, false);
        replay.walk(h, self)?;
        self.cancel.check()?;
        if self.overflow {
            return Err(q::QueryError::ResourceLimit.into());
        }
        self.line_end();
        Ok(self.found)
    }
    fn line_end(&mut self) {
        self.found |= !self.done && self.compiled.line_end(&self.state);
    }
}
impl MoveSink for ManoeuvreSink<'_, '_> {
    #[inline]
    fn play(&mut self, board: &Board, mv: u16, _: bool) {
        if self.stopped() {
            return;
        }
        if self.compiled.variations {
            self.before.clone_from(&self.state);
        }
        self.hits = self.compiled.before(&mut self.tactical, board, mv);
    }
    #[inline]
    fn played(&mut self, board: &Board) {
        if self.stopped() {
            return;
        }
        let Some(ply) = self.ply.checked_add(1).filter(|&n| n != u32::MAX) else {
            self.overflow = true;
            return;
        };
        self.ply = ply;
        self.found = self.compiled.after(&mut self.state, self.hits, &self.tactical, board, ply);
        self.done = !self.compiled.variations && self.compiled.exhausted(&self.state, board);
    }
    fn branch(&mut self) {
        if self.compiled.variations && !self.stopped() {
            self.pending.push(self.ply - 1);
            self.saved.extend_from_slice(&self.before);
        }
    }
    fn resume(&mut self) {
        if self.stopped() {
            return;
        }
        self.line_end();
        if !self.compiled.variations {
            self.done = true;
        } else if let Some(ply) = self.pending.pop() {
            let at = self.saved.len() - self.state.len();
            self.state.copy_from_slice(&self.saved[at..]);
            self.saved.truncate(at);
            self.ply = ply;
        } else {
            self.overflow = true;
        }
    }
    #[inline]
    fn stopped(&self) -> bool {
        self.found || self.done || self.overflow || self.cancel.check().is_err()
    }
    fn wants_checkers(&self) -> bool {
        self.compiled.checkers
    }
    fn wants_variation_caches(&self) -> bool {
        self.compiled.variations
    }
}

#[derive(Default)]
struct Fields {
    players: bool,
    tournaments: bool,
}
impl Fields {
    fn visit(&mut self, e: &q::Expr<q::RecordAtom>) {
        match e {
            q::Expr::All(v) | q::Expr::Any(v) => {
                for x in v {
                    self.visit(x);
                }
            }
            q::Expr::Not(x) => self.visit(x),
            q::Expr::Atom(q::RecordAtom::Metadata(m)) => {
                let field = match m {
                    q::MetadataAtom::Text { field, .. } => Some(*field),
                    q::MetadataAtom::Missing(q::Field::Text(f)) | q::MetadataAtom::Present(q::Field::Text(f)) => {
                        Some(*f)
                    }
                    _ => None,
                };
                match field {
                    Some(
                        q::TextField::White
                        | q::TextField::Black
                        | q::TextField::WhiteLastName
                        | q::TextField::WhiteFirstName
                        | q::TextField::BlackLastName
                        | q::TextField::BlackFirstName
                        | q::TextField::AnalysisAuthor,
                    ) => self.players = true,
                    Some(q::TextField::Event | q::TextField::Site) => self.tournaments = true,
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
fn value(s: &str) -> q::Fact<&str> {
    if s.is_empty() { q::Fact::Missing } else { q::Fact::Value(s) }
}
/// Classic fixed-layout enumeration skips blank/deleted names. In 2CBH
/// a positive slot absent from the decoded cache can be malformed;
/// distinguish that uncertainty from an explicitly absent negative ID.
fn absent(id: i64, twocbh: bool) -> q::Fact<&'static str> {
    if id < 0 || !twocbh { q::Fact::Missing } else { q::Fact::Undecodable }
}
fn player<'a>(table: Option<&FoldedTable>, id: i64, twocbh: bool, out: &'a mut String) -> q::Fact<&'a str> {
    let Some(table) = table else { return q::Fact::Unsupported };
    let Some((last, first)) = table.fields(id) else { return absent(id, twocbh) };
    out.clear();
    out.push_str(last);
    if !first.is_empty() {
        if !last.is_empty() {
            out.push_str(", ");
        }
        out.push_str(first);
    }
    value(out)
}
fn tournament(table: Option<&FoldedTable>, id: i64, twocbh: bool) -> (q::Fact<&str>, q::Fact<&str>) {
    let Some(table) = table else { return (q::Fact::Unsupported, q::Fact::Unsupported) };
    match table.fields(id) {
        Some((title, place)) => (value(title), value(place)),
        None => (absent(id, twocbh), absent(id, twocbh)),
    }
}
fn annotation_error(e: &Error) -> q::QueryError {
    match e {
        Error::Io { .. } => q::QueryError::Backend("native query execution"),
        _ => q::QueryError::Undecodable("native annotation record"),
    }
}
/// Emit one borrowed logical annotation. A path is supplied only after
/// successful selective resolution; unresolved indices stay explicit.
fn emit_annotation(
    fact: crate::bridge::AnnotationFact<'_>,
    resolved: Option<&crate::bridge::ResolvedAnnotationMove>,
    demand: q::annotation::Demand,
    page: cbvault_format::codepage::CodePage,
    visit: &mut impl FnMut(q::annotation::AnnotationRef<'_>) -> q::Result<()>,
    cancel: q::Cancellation<'_>,
) -> q::Result<()> {
    use crate::bridge::{AnnotationAttachment, Generation};
    use cbvault_format::game::annotations::{Annotation as A, Kind as K};
    use q::annotation::{AnnotationRef, Attachment, Kind, NativeProvenance, Placement, Value};
    let position = match fact.attachment {
        AnnotationAttachment::Record => -1,
        AnnotationAttachment::StoredMove(index) => {
            i32::try_from(index).map_err(|_| q::QueryError::Undecodable("annotation attachment"))?
        }
    };
    let (format, item_base) = match fact.generation {
        Generation::Classic => ("CBH", 0),
        Generation::TwoCbh => ("2CBH", cbvault_format::twocbh::bytes::FRAME_HEADER as u64),
        Generation::Unknown => return Err(q::QueryError::Undecodable("annotation generation")),
    };
    let offset = fact
        .record_offset
        .checked_add(item_base)
        .and_then(|base| base.checked_add(u64::from(fact.item_offset)))
        .ok_or(q::QueryError::ResourceLimit)?;
    cancel.check()?;
    let mut emit = |value, code, placement| {
        let attachment = match position {
            -1 => Attachment::Record,
            0.. => match resolved {
                Some(m) => Attachment::Move { path: &m.variation, ply: m.ply, placement },
                None => Attachment::UnresolvedMove { stored_index: position as u32, placement },
            },
            _ => return Err(q::QueryError::Undecodable("annotation attachment")),
        };
        visit(AnnotationRef::new(attachment, value, Some(NativeProvenance::new(format, code, offset))))
    };
    match fact.annotation {
        A::Text { before, text, .. } => {
            let text = cbvault_format::game::annotations::comment_bytes(text, page);
            let code = if before { 0x82 } else { 2 };
            let placement = if before { Placement::Before } else { Placement::After };
            if demand.text {
                let decoded;
                let t = if let Ok(t) = std::str::from_utf8(text) {
                    t
                } else {
                    decoded = page.utf8_or(text);
                    &decoded
                };
                emit(Value::Text(t), code, placement)?;
            } else {
                emit(Value::Kind(Kind::Text), code, placement)?;
            }
        }
        A::Symbols { on_move, on_position, prefix } => {
            if demand.symbols {
                let nags = [u16::from(on_move), u16::from(on_position), u16::from(prefix)];
                emit(Value::Symbols(&nags), 3, Placement::Unspecified)?;
            } else {
                emit(Value::Kind(Kind::Symbol), 3, Placement::Unspecified)?;
            }
        }
        A::Squares(_) => emit(Value::Kind(Kind::ColoredSquare), 4, Placement::Unspecified)?,
        A::Arrows(_) => emit(Value::Kind(Kind::ColoredArrow), 5, Placement::Unspecified)?,
        A::Other { code, .. } => emit(
            match K::of(code) {
                K::Training => Value::Kind(Kind::Training),
                K::Sound | K::Picture | K::Video | K::VideoStreamTime => Value::Kind(Kind::Multimedia),
                K::PawnStructure => Value::Kind(Kind::PawnStructure),
                K::PiecePath => Value::Kind(Kind::PiecePath),
                K::CriticalPosition => Value::Kind(Kind::CriticalPosition),
                K::Medal => Value::Kind(Kind::Medal),
                K::ClockWhite | K::ClockBlack | K::TimeSpent => Value::Kind(Kind::Clock),
                K::ComputerEvaluation | K::Evaluations => Value::Kind(Kind::Evaluation),
                K::Other(_) => Value::Opaque,
                _ => Value::OtherKnown,
            },
            code,
            Placement::Unspecified,
        )?,
    }
    Ok(())
}
struct AnnotationTopology<'db> {
    replay: crate::bridge::search::SelectedReplay<'db>,
    indices: Vec<u32>,
    resolved: Vec<Option<crate::bridge::ResolvedAnnotationMove>>,
    ready: bool,
}
impl<'db> AnnotationTopology<'db> {
    fn new(db: &'db Database) -> Self {
        Self {
            replay: crate::bridge::search::SelectedReplay::new(db),
            indices: Vec::new(),
            resolved: Vec::new(),
            ready: false,
        }
    }
    fn reset_record(&mut self) {
        self.ready = false;
        self.indices.clear();
        self.resolved.clear();
    }
}
struct AnnotationScratch<'db> {
    bytes: Vec<u8>,
    topology: AnnotationTopology<'db>,
    error: Option<Error>,
    truths: Vec<Option<q::Truth>>,
    inspected: bool,
}
impl<'db> AnnotationScratch<'db> {
    fn new(db: &'db Database) -> Self {
        Self {
            bytes: Vec::new(),
            topology: AnnotationTopology::new(db),
            error: None,
            truths: Vec::new(),
            inspected: false,
        }
    }
    fn reset_record(&mut self) {
        self.topology.reset_record();
        self.error = None;
        self.truths.fill(None);
        self.inspected = false;
    }
}
#[allow(clippy::too_many_arguments)]
fn visit_native_annotations(
    db: &Database,
    header: &GameHeaderRef<'_>,
    bytes: &mut Vec<u8>,
    topology: &mut AnnotationTopology<'_>,
    demand: q::annotation::Demand,
    resolve: bool,
    mut visit: impl FnMut(q::annotation::AnnotationRef<'_>) -> q::Result<()>,
    cancel: q::Cancellation<'_>,
) -> Result<bool> {
    use crate::bridge::{AnnotationAttachment, annotation_view::ResolveError};
    cancel.check()?;
    db.visit_prepared_annotation_facts(
        header,
        bytes,
        resolve,
        |indices| {
            if resolve && !topology.ready {
                topology.resolved = db
                    .resolve_annotation_indices(&mut topology.replay, header, indices, cancel)
                    .map_err(|e| match e {
                        ResolveError::Native(e) => NativeQueryError::Database(e),
                        ResolveError::Contract(e) => NativeQueryError::Contract(e),
                    })?;
                topology.indices.extend_from_slice(indices);
                topology.ready = true;
            }
            Ok::<_, NativeQueryError>(if resolve {
                Some((&topology.indices[..], &topology.resolved[..]))
            } else {
                None
            })
        },
        |fact, resolved| {
            let m = match (fact.attachment, resolved) {
                (AnnotationAttachment::StoredMove(index), Some((indices, results))) => {
                    indices.binary_search(&index).ok().and_then(|i| results[i].as_ref())
                }
                _ => None,
            };
            emit_annotation(fact, m, demand, db.legacy_codepage(), &mut visit, cancel)?;
            Ok::<(), NativeQueryError>(())
        },
        || Ok(cancel.check()?),
    )?;
    cancel.check()?;
    Ok(true)
}
struct View<'a, 'db> {
    db: &'a Database,
    cancel: q::Cancellation<'a>,
    annotation_scratch: &'a std::cell::RefCell<AnnotationScratch<'db>>,
    annotation_predicates: &'a [chessdb_exec::annotation::Compiled],
    header: GameHeaderRef<'a>,
    white: q::Fact<&'a str>,
    black: q::Fact<&'a str>,
    white_last: q::Fact<&'a str>,
    white_first: q::Fact<&'a str>,
    black_last: q::Fact<&'a str>,
    black_first: q::Fact<&'a str>,
    author: q::Fact<&'a str>,
    analysis_title: std::cell::OnceCell<std::result::Result<Option<String>, Error>>,
    title_error_used: std::cell::Cell<bool>,
    event: q::Fact<&'a str>,
    site: q::Fact<&'a str>,
    annotator: q::Fact<&'a str>,
    source: q::Fact<&'a str>,
    flags: q::Fact<u8>,
    eco: Option<&'a str>,
    round: &'a str,
}
impl chessdb_exec::annotation::BorrowedAnnotations for View<'_, '_> {
    fn visit_annotations(
        &self,
        demand: q::annotation::Demand,
        visit: impl FnMut(q::annotation::AnnotationRef<'_>) -> q::Result<()>,
        cancel: q::Cancellation<'_>,
    ) -> q::Result<bool> {
        self.read_annotations(demand, false, visit, cancel)
    }
}
impl View<'_, '_> {
    fn read_annotations(
        &self,
        demand: q::annotation::Demand,
        resolve: bool,
        visit: impl FnMut(q::annotation::AnnotationRef<'_>) -> q::Result<()>,
        cancel: q::Cancellation<'_>,
    ) -> q::Result<bool> {
        let mut state = self.annotation_scratch.borrow_mut();
        state.inspected = true;
        let AnnotationScratch { bytes, topology, error, .. } = &mut *state;
        visit_native_annotations(self.db, &self.header, bytes, topology, demand, resolve, visit, cancel).map_err(|e| {
            match e {
                NativeQueryError::Contract(e) => e,
                NativeQueryError::Logical(_) => q::QueryError::Backend("unexpected logical error in native annotation"),
                NativeQueryError::Database(e) => {
                    let portable = annotation_error(&e);
                    *error = Some(e);
                    portable
                }
            }
        })
    }
}
impl chessdb_exec::query::EvaluationView for View<'_, '_> {
    fn annotation(&self, p: &chessdb_exec::annotation::Compiled, scratch: &mut String) -> q::Result<q::Truth> {
        use q::annotation::Scope;
        let scoped = |p: &chessdb_exec::annotation::Compiled| {
            matches!(p.predicate().scope, Scope::MainlineMove | Scope::VariationMove)
        };
        let resolve = scoped(p);
        // A single leaf stays on the allocation-free fast path.
        if self.annotation_predicates.len() > 1
            && let Some(index) = self.annotation_predicates.iter().position(|x| x.predicate() == p.predicate())
        {
            if let Some(truth) = self.annotation_scratch.borrow().truths[index] {
                return Ok(truth);
            }
            let mut scans = self
                .annotation_predicates
                .iter()
                .enumerate()
                .filter(|(_, x)| scoped(x) == resolve)
                .map(|(i, x)| (i, x.scan()))
                .collect::<Vec<_>>();
            let mut text = false;
            let mut symbols = false;
            for &(i, _) in &scans {
                let demand = self.annotation_predicates[i].demand();
                text |= demand.text;
                symbols |= demand.symbols;
            }
            let complete = self.read_annotations(
                q::annotation::Demand::new(text, symbols),
                resolve,
                |item| {
                    for (_, scan) in &mut scans {
                        if !scan.matched() {
                            scan.observe(item, scratch, self.cancel)?;
                        }
                    }
                    Ok(())
                },
                self.cancel,
            )?;
            let mut state = self.annotation_scratch.borrow_mut();
            for (i, scan) in scans {
                state.truths[i] = Some(scan.finish(complete));
            }
            return state.truths[index].ok_or(q::QueryError::Backend("missing cached annotation truth"));
        }
        let index = self.annotation_predicates.iter().position(|x| x.predicate() == p.predicate());
        if let Some(i) = index
            && let Some(truth) = self.annotation_scratch.borrow().truths[i]
        {
            return Ok(truth);
        }
        let mut scan = p.scan();
        let complete = self.read_annotations(
            p.demand(),
            resolve,
            |item| {
                if scan.matched() { Ok(()) } else { scan.observe(item, scratch, self.cancel) }
            },
            self.cancel,
        )?;
        let truth = scan.finish(complete);
        if let Some(i) = index {
            self.annotation_scratch.borrow_mut().truths[i] = Some(truth);
        }
        Ok(truth)
    }
}
impl q::MetadataView for View<'_, '_> {
    fn text(&self, f: q::TextField) -> q::Fact<&str> {
        match f {
            q::TextField::White => self.white,
            q::TextField::Black => self.black,
            q::TextField::WhiteLastName => self.white_last,
            q::TextField::WhiteFirstName => self.white_first,
            q::TextField::BlackLastName => self.black_last,
            q::TextField::BlackFirstName => self.black_first,
            q::TextField::AnalysisAuthor => self.author,
            q::TextField::AnalysisTitle => {
                let Some(h) = self.header.as_twocbh() else { return q::Fact::Unsupported };
                let id = h.analysis_title();
                if id < 0 {
                    return q::Fact::Missing;
                }
                match self.analysis_title.get_or_init(|| {
                    let entities = self
                        .db
                        .entity_source()
                        .as_twocbh()
                        .ok_or_else(|| Error::corrupt(self.db.base(), 0, "missing native entity store"))?;
                    entities.title(id)
                }) {
                    Ok(Some(v)) => value(v),
                    Ok(None) => q::Fact::Missing,
                    Err(_) => {
                        self.title_error_used.set(true);
                        q::Fact::Undecodable
                    }
                }
            }
            q::TextField::Event => self.event,
            q::TextField::Site => self.site,
            q::TextField::Eco => {
                if matches!(self.header.eco(), Eco::Invalid(_)) {
                    q::Fact::Undecodable
                } else {
                    self.eco.map_or(q::Fact::Missing, q::Fact::Value)
                }
            }
            q::TextField::Round => value(self.round),
            q::TextField::Annotator => self.annotator,
            q::TextField::Source => self.source,
            _ => q::Fact::Unsupported,
        }
    }
    fn eco_code(&self) -> q::Fact<q::EcoCode> {
        q::MetadataView::eco_code(&ScalarFacts(self.header))
    }
    fn date(&self) -> q::Fact<q::PartialDate> {
        q::MetadataView::date(&ScalarFacts(self.header))
    }
    fn score(&self) -> q::Fact<q::Score> {
        q::MetadataView::score(&ScalarFacts(self.header))
    }
    fn time_controls(&self) -> q::Fact<q::TimeControls> {
        native_time_controls(self.flags)
    }
    #[inline]
    fn rating(&self, side: q::PlayerSide, kind: q::RatingKind) -> q::Fact<u32> {
        q::MetadataView::rating(&ScalarFacts(self.header), side, kind)
    }
    fn reported_count(&self, unit: q::CountUnit) -> q::Fact<q::ReportedCount> {
        q::MetadataView::reported_count(&ScalarFacts(self.header), unit)
    }
    fn award_method(&self) -> q::Fact<q::AwardMethod> {
        q::MetadataView::award_method(&ScalarFacts(self.header))
    }
    fn number(&self, f: q::NumberField) -> q::Fact<u32> {
        q::MetadataView::number(&ScalarFacts(self.header), f)
    }
}

// Read scalar facts directly from native headers. The canonical shared
// evaluator owns all comparison, presence, negation and Boolean semantics.
#[inline]
pub(crate) fn native_time_controls(flags: q::Fact<u8>) -> q::Fact<q::TimeControls> {
    use q::{Fact, TimeControl as T, TimeControls as Set};
    match flags {
        Fact::Value(flags) => {
            let mut classes = None;
            for (bit, class) in [(0x20, T::Blitz), (0x40, T::Rapid), (0x80, T::Correspondence)] {
                if flags & bit != 0 {
                    classes = Some(classes.map_or(Set::single(class), |s: Set| s.union(Set::single(class))));
                }
            }
            Fact::Value(classes.unwrap_or(Set::single(T::Classical)))
        }
        Fact::Missing => Fact::Missing,
        Fact::Undecodable => Fact::Undecodable,
        Fact::Unsupported => Fact::Unsupported,
    }
}

pub(crate) struct ScalarFacts<H: Head>(pub(crate) H);
impl<H: Head> chessdb_exec::query::EvaluationView for ScalarFacts<H> {}
impl<H: Head> q::MetadataView for ScalarFacts<H> {
    fn text(&self, _: q::TextField) -> q::Fact<&str> {
        q::Fact::Unsupported
    }
    fn eco_code(&self) -> q::Fact<q::EcoCode> {
        if self.0.kind() != RecordKind::Game {
            return q::Fact::Missing;
        }
        match self.0.eco() {
            Eco::Code { code, sub } => q::Fact::Value(q::EcoCode {
                code,
                extension: Some(q::EcoExtension { scheme: q::EcoScheme::ChessBase, subdivision: sub }),
            }),
            Eco::None | Eco::Chess960(_) => q::Fact::Missing,
            Eco::Invalid(_) => q::Fact::Undecodable,
        }
    }
    fn date(&self) -> q::Fact<q::PartialDate> {
        let d = self.0.played_date();
        q::date_fact(
            (d.year() != 0).then_some(d.year()),
            // Zero is the native unknown marker. Pass every nonzero
            // component to the shared validator, including corrupt months.
            (d.month() != 0).then_some(d.month()),
            (d.day() != 0).then_some(d.day()),
        )
    }
    fn score(&self) -> q::Fact<q::Score> {
        if self.0.kind() == RecordKind::Text { q::Fact::Missing } else { native_result_score(self.0.result()) }
    }
    fn number(&self, f: q::NumberField) -> q::Fact<u32> {
        if f == q::NumberField::Year {
            return match self.date() {
                q::Fact::Value(d) => q::Fact::Value(u32::from(d.year)),
                q::Fact::Missing => q::Fact::Missing,
                q::Fact::Undecodable => q::Fact::Undecodable,
                q::Fact::Unsupported => q::Fact::Unsupported,
            };
        }
        q::Fact::Unsupported
    }
    #[inline]
    fn rating(&self, side: q::PlayerSide, kind: q::RatingKind) -> q::Fact<u32> {
        if kind != q::RatingKind::ELO {
            return q::Fact::Unsupported;
        }
        if self.0.kind() != RecordKind::Game {
            return q::Fact::Missing;
        }
        let (w, b) = self.0.elo();
        let n = match side {
            q::PlayerSide::White => w,
            q::PlayerSide::Black => b,
        };
        if n <= 0 { q::Fact::Missing } else { q::Fact::Value(n as u32) }
    }
    fn reported_count(&self, unit: q::CountUnit) -> q::Fact<q::ReportedCount> {
        use chessdb::metadata::CountPrecision;
        if unit != q::CountUnit::FullMoves {
            return q::Fact::Unsupported;
        }
        if self.0.kind() == RecordKind::Text {
            return q::Fact::Missing;
        }
        u32::try_from(self.0.move_count()).map_or(q::Fact::Undecodable, |value| {
            let precision = if !self.0.classic_move_count() {
                CountPrecision::Unspecified
            } else if value == 255 {
                CountPrecision::Saturated
            } else {
                CountPrecision::Exact
            };
            q::Fact::Value(q::ReportedCount { value, unit, precision })
        })
    }
    fn award_method(&self) -> q::Fact<q::AwardMethod> {
        use cbvault_format::game::GameResult as R;
        use q::{AwardMethod as A, Fact};
        if self.0.kind() != RecordKind::Game {
            return Fact::Missing;
        }
        match self.0.result() {
            R::BlackWins | R::WhiteWins | R::Draw => Fact::Value(A::NonForfeit),
            R::BlackWinsForfeit | R::WhiteWinsForfeit | R::DrawForfeit => Fact::Value(A::Forfeit),
            R::Line | R::BothLost => Fact::Missing,
            R::Unknown(_) => Fact::Undecodable,
        }
    }
}

/// Typed read-only source factory. Opening does not create or modify data.
#[derive(Clone, Copy, Debug, Default)]
pub struct DatabaseFactory;
impl chessdb::read::DatabaseDriver for DatabaseFactory {
    type Source = std::path::PathBuf;
    type Options = crate::bridge::ReadMode;
    type Database = Database;
    fn descriptor(&self) -> chessdb::read::DriverDescriptor {
        chessdb::read::DriverDescriptor::new("io.github.itshak.cbvault", "CBVault")
    }
    fn open(&self, source: Self::Source, options: Self::Options, cancel: &chessdb::record::Cancel) -> Result<Database> {
        cancel.check()?;
        let db = Database::open_with_mode(source, options)?;
        cancel.check()?;
        Ok(db)
    }
}

impl chessdb::read::Database for Database {
    type Error = NativeQueryError;
    type Session<'a> = NativeQuerySession<'a>;
    fn read<T>(
        &self,
        cancel: &chessdb::record::Cancel,
        operation: impl FnOnce(&Self::Session<'_>) -> Result<T>,
    ) -> Result<T> {
        cancel.check()?;
        let snapshot = match self.query_names.snapshot.get() {
            Some(&snap) => snap,
            None => {
                let minted = mint_snapshot()?;
                let _ = self.query_names.snapshot.set(minted);
                *self.query_names.snapshot.get().expect("snapshot initialized")
            }
        };
        let session = NativeQuerySession { db: self, snapshot, scoped_cancel: Some(cancel) };
        operation(&session)
    }
}

impl NativeQuerySession<'_> {
    fn read_cancel(&self) -> &chessdb::record::Cancel {
        static NO_CANCEL: OnceLock<chessdb::record::Cancel> = OnceLock::new();
        self.scoped_cancel.unwrap_or_else(|| NO_CANCEL.get_or_init(Default::default))
    }
}

impl chessdb::read::Session for NativeQuerySession<'_> {
    type Error = NativeQueryError;
    fn profiles(&self) -> &[chessdb::profile::SupportedProfile] {
        use chessdb::profile::{Profile as P, SupportedProfile as S};
        const PROFILES: &[S] = &[
            S::experimental(P::RecordBrowse),
            S::experimental(P::RecordRead),
            S::experimental(P::HeaderProjection),
            S::experimental(P::QueryPages),
            S::experimental(P::QueryWitnesses),
            S::experimental(P::QueryCount),
            S::experimental(P::OpeningStatistics),
            S::experimental(P::OpeningRows),
            S::experimental(P::OpeningCount),
            S::experimental(P::PreparedOpeningExplorer),
            S::experimental(P::RecordStream),
            S::experimental(P::BorrowedMainline),
            S::experimental(P::BorrowedVariations),
        ];
        PROFILES
    }
    fn driver(&self) -> chessdb::read::DriverDescriptor {
        chessdb::read::DriverDescriptor::new("io.github.itshak.cbvault", "CBVault")
    }
    fn snapshot(&self) -> q::Snapshot {
        self.snapshot()
    }
    fn consistency(&self) -> chessdb::read::Consistency {
        chessdb::read::Consistency::ImmutableByContract
    }
}
impl chessdb::read::RecordBrowse for NativeQuerySession<'_> {
    fn supports_browse_count(&self, scope: q::Eligibility) -> bool {
        self.supports_eligibility(scope)
    }
    fn supports_eligibility(&self, scope: q::Eligibility) -> bool {
        q::Capabilities::eligibility(&self.capabilities(), scope)
    }
    fn browse(&self, scope: q::Eligibility, request: &q::PageRequest) -> Result<q::Page> {
        let cancelled = || self.read_cancel().check().is_err();
        self.page(&q::Query::new(q::Expr::True).with_eligibility(scope), request, q::Cancellation(Some(&cancelled)))
    }
}
impl chessdb::read::RecordRead for NativeQuerySession<'_> {
    type Scratch = crate::logical::LogicalScratch;
    type Coverage = crate::logical::NativeCoverage;
    fn read_record(
        &self,
        id: GameId,
        scratch: &mut Self::Scratch,
    ) -> Result<chessdb::read::ReadRecord<Self::Coverage>> {
        Ok(scratch.read(self.db, id, self.read_cancel())?)
    }
}

impl chessdb::read::SearchCount for NativeQuerySession<'_> {
    fn query_count(&self, query: &q::Query) -> Result<u64> {
        let cancelled = || self.read_cancel().check().is_err();
        self.count(query, q::Cancellation(Some(&cancelled)))
    }
}

impl chessdb::read::OpeningStatistics for NativeQuerySession<'_> {
    fn opening_statistics(&self, query: &q::Query, target: &q::ExactPosition) -> Result<q::OpeningStatistics> {
        let cancelled = || self.read_cancel().check().is_err();
        self.opening_statistics(query, target, q::Cancellation(Some(&cancelled)))
    }
}
impl chessdb::read::OpeningRows for NativeQuerySession<'_> {
    fn opening_rows(
        &self,
        query: &q::Query,
        target: &q::ExactPosition,
        request: &q::PageRequest,
    ) -> Result<q::OpeningRows> {
        let cancelled = || self.read_cancel().check().is_err();
        self.opening_rows(query, target, request, q::Cancellation(Some(&cancelled)))
    }
}
impl chessdb::read::OpeningCount for NativeQuerySession<'_> {
    fn opening_count(&self, query: &q::Query, target: &q::ExactPosition) -> Result<u64> {
        let cancelled = || self.read_cancel().check().is_err();
        self.opening_count(query, target, q::Cancellation(Some(&cancelled)))
    }
}

impl chessdb::read::PreparedOpeningExplorer for NativeQuerySession<'_> {
    type Prepared = chessdb_exec::query::PreparedOpeningRows;
    fn prepare_opening(
        &self,
        query: &q::Query,
        target: &q::ExactPosition,
        limits: chessdb::read::OpeningPreparationLimits,
    ) -> Result<Self::Prepared> {
        let cancelled = || self.read_cancel().check().is_err();
        self.prepare_opening(query, target, limits, q::Cancellation(Some(&cancelled)))
    }
    fn prepared_opening_count(&self, prepared: &Self::Prepared) -> Result<u64> {
        let cancelled = || self.read_cancel().check().is_err();
        self.prepared_opening_count(prepared, q::Cancellation(Some(&cancelled)))
    }
    fn prepared_opening_statistics(&self, prepared: &Self::Prepared) -> Result<q::OpeningStatistics> {
        let cancelled = || self.read_cancel().check().is_err();
        self.prepared_opening_statistics(prepared, q::Cancellation(Some(&cancelled)))
    }
    fn prepared_opening_rows(
        &self,
        prepared: &Self::Prepared,
        query: &q::Query,
        target: &q::ExactPosition,
        request: &q::PageRequest,
    ) -> Result<q::OpeningRows> {
        let cancelled = || self.read_cancel().check().is_err();
        self.prepared_opening_rows(prepared, query, target, request, q::Cancellation(Some(&cancelled)))
    }
}

impl chessdb::read::RecordStream for NativeQuerySession<'_> {
    type Coverage = crate::logical::NativeCoverage;
    fn stream_records<V>(
        &self,
        scope: q::Eligibility,
        visit: impl FnMut(chessdb::read::ReadRecord<Self::Coverage>) -> std::result::Result<(), V>,
    ) -> std::result::Result<chessdb::read::RecordCatalogue, chessdb::read::VisitError<Self::Error, V>> {
        use chessdb::read::VisitError;
        crate::logical::stream_open_database(self.db, scope, self.read_cancel(), visit).map_err(|e| match e {
            VisitError::Request(e) => VisitError::Request(e),
            VisitError::Driver(e) => VisitError::Driver(e.into()),
            VisitError::Visitor(e) => VisitError::Visitor(e),
        })
    }
}

impl chessdb::header::HeaderReader for NativeQuerySession<'_> {
    fn field_origin(&self, field: q::Field) -> Option<chessdb::header::Origin> {
        use q::Capabilities;
        if !self.capabilities().field(field) {
            return None;
        }
        Some(if matches!(field, q::Field::Text(q::TextField::AnalysisTitle | q::TextField::GuidingTextBody)) {
            chessdb::header::Origin::BodyDerived
        } else {
            chessdb::header::Origin::Indexed
        })
    }
    fn max_header_batch(&self) -> std::num::NonZeroUsize {
        std::num::NonZeroUsize::new(10_000).unwrap()
    }
    fn visit_headers<V: chessdb::header::Visitor>(
        &self,
        request: chessdb::header::Request<'_>,
        visitor: &mut V,
    ) -> std::result::Result<(), chessdb::read::VisitError<Self::Error, V::Error>> {
        use chessdb::{read::VisitError, record::Error as E};
        request.validate(self).map_err(VisitError::Request)?;
        let fields = request.fields;
        fn active<'a>(db: &'a Database, id: GameId) -> Result<GameHeaderRef<'a>> {
            let native = u32::try_from(id).map_err(|_| E::NotFound)?;
            if native == 0 || native > db.records() {
                return Err(E::NotFound.into());
            }
            let h = db.header_ref(native)?;
            if h.is_deleted() {
                return Err(E::NotFound.into());
            }
            Ok(h)
        }
        let check = || self.read_cancel().check().map_err(|e| VisitError::Driver(e.into()));
        check()?;
        if fields.iter().all(|f| {
            matches!(
                f,
                q::Field::Number(_)
                    | q::Field::Date
                    | q::Field::EcoCode
                    | q::Field::Score
                    | q::Field::Rating(_, _)
                    | q::Field::AwardMethod
                    | q::Field::ReportedCount(_)
            )
        }) {
            for &id in request.ids {
                check()?;
                let scalar = ScalarFacts(active(self.db, id).map_err(VisitError::Driver)?);
                visitor.header(id, chessdb::header::Projection::new(fields, &scalar)).map_err(VisitError::Visitor)?;
            }
            return Ok(());
        }
        let query = q::Query::new(q::Expr::All(
            fields.iter().map(|f| q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Present(*f)))).collect(),
        ));
        let cancelled = || self.read_cancel().check().is_err();
        let mut values =
            HeaderValues::new(self.db, &query, q::Cancellation(Some(&cancelled))).map_err(VisitError::Driver)?;
        for &id in request.ids {
            check()?;
            let header = active(self.db, id).map_err(VisitError::Driver)?;
            // Keep the sink error in the inner Result, independent of the
            // native View's own decoding/error bookkeeping.
            values
                .with_view(header, |view, _| Ok(visitor.header(id, chessdb::header::Projection::new(fields, view))))
                .map_err(VisitError::Driver)?
                .map_err(VisitError::Visitor)?;
        }
        Ok(())
    }
}

impl chessdb::BorrowedMainline for NativeQuerySession<'_> {
    type Scratch = crate::bridge::GameBuf;
    type Mainline<'a>
        = crate::bridge::GameRef<'a>
    where
        Self: 'a;
    fn borrowed_mainline<'a>(&'a self, id: GameId, scratch: &'a mut Self::Scratch) -> Result<Self::Mainline<'a>> {
        self.read_cancel().check()?;
        let game = self.db.borrowed_game(id, scratch)?;
        self.read_cancel().check()?;
        Ok(game)
    }
}
impl chessdb::BorrowedVariations for NativeQuerySession<'_> {
    type Scratch = crate::bridge::GameBuf;
    fn visit_variations<V>(
        &self,
        id: GameId,
        scratch: &mut Self::Scratch,
        visit: impl FnMut(&[u32], chessdb::VariationLine<'_>) -> std::result::Result<(), V>,
    ) -> std::result::Result<(), chessdb::read::VisitError<Self::Error, V>> {
        let cancelled = || self.read_cancel().check().is_err();
        self.db.visit_variations_typed(id, scratch, visit, q::Cancellation(Some(&cancelled)))
    }
}

#[cfg(test)]
mod classic_score_tests {
    use super::*;

    #[test]
    fn classic_score_byte_classification_matches_canonical_facts_exhaustively() {
        use cbvault_format::cbh::{GameHeaderRef, RECORD_SIZE};
        for score in [q::Score::WhiteWin, q::Score::BlackWin, q::Score::Draw, q::Score::BothLost, q::Score::Unfinished]
        {
            let native = NativeScore(score);
            let fast = ClassicScore::new(score);
            for status in 0..=255u8 {
                for result in 0..=255u8 {
                    let mut record = [0; RECORD_SIZE];
                    record[0] = status;
                    record[0x1b] = result;
                    let h = GameHeaderRef::from_bytes(1, &record);
                    let active = Eligible(q::Eligibility::Games).accepts(1, &h);
                    assert_eq!(ClassicScore::active(&record), active);
                    let expected = if !active {
                        Ok((0, 0))
                    } else {
                        native.evaluate(h).map(|truth| (1, u64::from(truth == q::Truth::Yes)))
                    };
                    match (fast.counts(&[record]), expected) {
                        (Ok(a), Ok(b)) => assert_eq!(a, b),
                        (Err(q::QueryError::Undecodable(_)), Err(q::QueryError::Undecodable(_))) => (),
                        _ => panic!("score classification differs: status={status} result={result}"),
                    }
                }
            }
        }
    }
}
