//! A ChessBase-style game search: every field of the "Game data" page of the
//! search dialog, combined, over a raw classic or 2CBH database.
//!
//! [`GameDataQuery`] is that page as a value: two player names with "ignore
//! colours" and "wins only", tournament, annotator, a date range, an ECO range,
//! a move-count range, an Elo range in each of ChessBase's four modes with a
//! rating difference, the result boxes including mate, stalemate and check,
//! guiding texts, "any text" with "not", and the time control. Every field is
//! optional and every field set must hold: an empty query is every game.
//! [`GameDataQuery::position`] adds the "Position" page: a partial position
//! ([`PositionQuery`]).
//!
//! [`search`] answers it in two stages:
//!
//! 1. **The header stage** compiles the names to entity-id sets once (ADR-007
//!    §2), then scans the header file in parallel, comparing integers. It
//!    never opens the moves file.
//! 2. **The replay stage** runs only when mate, stalemate or check, or a
//!    position, is asked for, and only on the games the first stage kept: it
//!    replays each main line once with `gigachess`, tests the fragment on
//!    its positions and looks at the final one.
//!
//! The module sits beside [`crate::bridge::search`] and builds only on the
//! bridge's public API, so a caller can mix the two: a resolved
//! [`Filter`](crate::bridge::Filter) can be added as one more criterion with
//! [`search_with_filter`].

mod ending;
mod header;
mod material_page;
mod material_parse;
pub(crate) mod names;
mod occurrence;
mod position;
mod scan;
mod text;

use cbvault_format::error::Error;

use crate::bridge::Database;

pub use chessdb_core_poc::parse::{ParseError, parse_fragment, parse_range};
pub use chessdb_core_poc::{GameId, OccurrenceRef, ReadSearch};
pub use ending::Ending;
pub use material_page::{Count, MaterialCondition, MaterialPage, PawnFlags, SideMaterial};
pub use material_parse::{parse_material_side, parse_pawn_flags};
pub use occurrence::{OccurrenceOptions, visit_position_occurrences};
pub use position::{Fragment, Man, MoveNumbering, PositionQuery};
pub use scan::{
    Found, QueryPagePlan, QueryPlan, SearchOptions, search, search_with, search_with_context, search_with_filter,
};
pub use text::TextMatch;

// The portable query is a concrete shared nominal type. Resolved native
// bridge filters are passed explicitly to the native plan instead.
pub use chessdb_core_poc::metadata::MetadataQuery as GameDataQuery;
pub(crate) use chessdb_core_poc::metadata::date_key as key;
pub use chessdb_core_poc::metadata::{
    AnyText, DateRange, EcoCode, EcoRange, EloDifference, EloMode, EloQuery, Endings, MetadataQuery, PartialDate,
    PlayerName, RecordScope, ResultSet, TextsMatch, TimeControl,
};

/// Why a query could not be answered.
#[derive(Debug)]
pub enum QueryError {
    /// Query was cancelled before a complete plan could be built.
    Cancelled,
    /// Reading the database failed.
    Database(Error),
    /// The query asks for something this database's format does not tell.
    Unsupported(&'static str),
    /// The query contradicts itself.
    Invalid(&'static str),
}

impl std::fmt::Display for QueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            QueryError::Cancelled => f.write_str("query cancelled"),
            QueryError::Database(e) => write!(f, "{e}"),
            QueryError::Unsupported(what) => write!(f, "not supported: {what}"),
            QueryError::Invalid(what) => write!(f, "invalid query: {what}"),
        }
    }
}

impl std::error::Error for QueryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            QueryError::Database(e) => Some(e),
            _ => None,
        }
    }
}

impl From<Error> for QueryError {
    fn from(e: Error) -> QueryError {
        QueryError::Database(e)
    }
}

impl From<chessdb_core_poc::ValidationError> for QueryError {
    fn from(e: chessdb_core_poc::ValidationError) -> Self {
        match e {
            chessdb_core_poc::ValidationError::Invalid(s) => Self::Invalid(s),
            chessdb_core_poc::ValidationError::Unsupported(s) => Self::Unsupported(s),
        }
    }
}

/// The result of compiling or running a query.
pub type QueryResult<T> = std::result::Result<T, QueryError>;

/// Compiles a query against `db`: what [`search`] does first, exposed for a
/// caller that wants to know a query is answerable before running it.
pub fn check(db: &Database, query: &GameDataQuery) -> QueryResult<()> {
    header::Compiled::new(db, query).map(|_| ())
}

/// Experimental shared expression execution; not a stable public API.
pub mod native_expression;
