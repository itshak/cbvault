//! Experimental shared metadata expressions, native header-only execution.
//! Uses existing folded entity caches and bounded classic/2CBH header windows.
//! No move replay, full game materialization or serialized bridge.
use super::names::{self, FoldedTable, Table};
use crate::bridge::{
    Database, GameHeaderRef,
    search::{HeaderPredicate, ranges_sized, visit_query_records},
};
use cbvault_format::{
    error::Error,
    game::{Eco, Head, ROUND_TEXT_BYTES, RecordKind, round_text},
};
pub use chessdb_core_poc::query as contracts;
use contracts as q;
use std::sync::atomic::{AtomicU64, Ordering};

/// Preserve underlying native read errors, alongside portable query errors.
#[derive(Debug)]
#[non_exhaustive]
pub enum NativeQueryError {
    /// Portable validation, capability, cancellation or cursor error.
    Contract(q::QueryError),
    /// Underlying native reader failure, preserving native details.
    Database(Error),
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
impl From<super::QueryError> for NativeQueryError {
    fn from(e: super::QueryError) -> Self {
        match e {
            super::QueryError::Database(e) => Self::Database(e),
            super::QueryError::Cancelled => q::QueryError::Cancelled.into(),
            super::QueryError::Unsupported(s) => q::QueryError::Unsupported(s).into(),
            super::QueryError::Invalid(s) => q::QueryError::Invalid(s).into(),
        }
    }
}
impl std::fmt::Display for NativeQueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Contract(e) => write!(f, "{e}"),
            Self::Database(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for NativeQueryError {}
type Result<T> = std::result::Result<T, NativeQueryError>;

/// Supported metadata fields, scope and sorts for this execution slice.
pub struct MetadataCapabilities;
impl q::Capabilities for MetadataCapabilities {
    fn field(&self, f: q::Field) -> bool {
        // A classic header stores a capped move count, not exact plies.
        // Do not label that value as shared MainlinePlies.
        matches!(
            f,
            q::Field::Text(
                q::TextField::White
                    | q::TextField::Black
                    | q::TextField::Event
                    | q::TextField::Site
                    | q::TextField::Eco
                    | q::TextField::Round
            ) | q::Field::Number(q::NumberField::Year | q::NumberField::WhiteElo | q::NumberField::BlackElo)
        )
    }
    fn eligibility(&self, s: q::Eligibility) -> bool {
        matches!(s, q::Eligibility::Games | q::Eligibility::Analysis | q::Eligibility::GamesAndAnalysis)
    }
    fn sort(&self, s: q::Sort) -> bool {
        matches!(s, q::Sort::Id | q::Sort::YearAscending | q::Sort::YearDescending | q::Sort::WhiteEloDescending)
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
/// Session-local cursor identity. CBVault has no MVCC: callers must keep
/// source files immutable throughout the session. No persistent cursor,
/// external-write detection or cross-open snapshot equivalence is promised.
pub struct MetadataSession<'db> {
    db: &'db Database,
    snapshot: q::Snapshot,
}
static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);
impl<'db> MetadataSession<'db> {
    /// Bind a new in-process query session to an immutable open database.
    pub fn new(db: &'db Database) -> Result<Self> {
        let serial = loop {
            let current = NEXT_SESSION.load(Ordering::Relaxed);
            let next = current.checked_add(1).ok_or(q::QueryError::ResourceLimit)?;
            if NEXT_SESSION.compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
                break current;
            }
        };
        let mut source = [0; 16];
        source[..8].copy_from_slice(b"CBVQUERY");
        source[8..].copy_from_slice(&serial.to_le_bytes());
        Ok(Self { db, snapshot: q::Snapshot { source, generation: 0 } })
    }
    /// Semantic support, not a guarantee of indexed acceleration.
    pub fn capabilities(&self) -> MetadataCapabilities {
        MetadataCapabilities
    }
    /// Execute a validated metadata-only query with bounded result storage.
    pub fn page(&self, query: &q::Query, request: &q::PageRequest, cancel: q::Cancellation<'_>) -> Result<q::Page> {
        cancel.check()?;
        let compiled = q::CompiledMetadata::new(query, &MetadataCapabilities)?;
        let mut collector = q::PageCollector::new(self.snapshot, query, request)?;
        // Resolve only the namebase categories requested by the query.
        let mut flags = Fields::default();
        flags.visit(query.expression());
        let cancelled = || cancel.check().is_err();
        let players = if flags.players { Some(names::cached(self.db, Table::Player, &cancelled)?) } else { None };
        let tournaments =
            if flags.tournaments { Some(names::cached(self.db, Table::Tournament, &cancelled)?) } else { None };
        let twocbh = self.db.entity_source().as_twocbh().is_some();
        let mut white = String::new();
        let mut black = String::new();
        let mut scratch = String::new();
        for (first, last) in ranges_sized(self.db, 1, 0, 4096) {
            let mut error = None;
            let (_, complete) =
                visit_query_records(self.db, first, last, &Eligible(query.eligibility()), cancelled, |h| {
                    let result = (|| -> q::Result<bool> {
                        cancel.check()?;
                        let w = player(players, h.white(), twocbh, &mut white);
                        let b = player(players, h.black(), twocbh, &mut black);
                        let (event, site) = tournament(tournaments, h.tournament(), twocbh);
                        let eco = h.eco().code_text();
                        let mut round = [0; ROUND_TEXT_BYTES];
                        let (r, s) = h.round();
                        let round = round_text(r, s, &mut round);
                        let view = View {
                            header: h,
                            white: w,
                            black: b,
                            event,
                            site,
                            eco: eco.as_ref().and_then(|v| std::str::from_utf8(v).ok()),
                            round,
                        };
                        if compiled.evaluate(&view, &mut scratch)? == q::Truth::Yes {
                            collector.push(chessdb_core_poc::GameId(u64::from(view.header.id())), &view)?;
                        }
                        Ok(!collector.ordered_id_complete())
                    })();
                    match result {
                        Ok(v) => v,
                        Err(e) => {
                            error = Some(e);
                            false
                        }
                    }
                })?;
            if let Some(e) = error {
                return Err(e.into());
            }
            cancel.check()?;
            if collector.ordered_id_complete() {
                break;
            }
            if !complete {
                return Err(q::QueryError::Backend.into());
            }
        }
        cancel.check()?;
        Ok(collector.finish())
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
                    Some(q::TextField::White | q::TextField::Black) => self.players = true,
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
struct View<'a> {
    header: GameHeaderRef<'a>,
    white: q::Fact<&'a str>,
    black: q::Fact<&'a str>,
    event: q::Fact<&'a str>,
    site: q::Fact<&'a str>,
    eco: Option<&'a str>,
    round: &'a str,
}
impl q::MetadataView for View<'_> {
    fn text(&self, f: q::TextField) -> q::Fact<&str> {
        match f {
            q::TextField::White => self.white,
            q::TextField::Black => self.black,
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
            _ => q::Fact::Unsupported,
        }
    }
    fn number(&self, f: q::NumberField) -> q::Fact<u32> {
        let (w, b) = self.header.elo();
        let v = match f {
            q::NumberField::Year => i32::from(self.header.played_date().year()),
            q::NumberField::WhiteElo => w,
            q::NumberField::BlackElo => b,
            _ => return q::Fact::Unsupported,
        };
        if v <= 0 { q::Fact::Missing } else { q::Fact::Value(v as u32) }
    }
}
