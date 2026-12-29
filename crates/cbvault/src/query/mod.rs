//! Native read-only execution of canonical ChessDB queries.
//! Construct expressions with ChessDB; use NativeQuerySession to scan source
//! records, page results and collect attributed witnesses.

mod material_parse;
pub(crate) mod names;
pub(crate) mod native;
mod text;

pub use chessdb::material::{Count, MaterialCondition, PawnFlags, SideMaterial};
pub use chessdb::metadata::{DateRange, EcoCode, EcoRange, Ending, PartialDate, TimeControl};
pub use chessdb::parse::{ParseError, parse_fragment, parse_range};
pub use chessdb::query as contracts;
pub use chessdb::{Fragment, GameId, Man, MoveNumbering, OccurrenceRef};
pub use material_parse::{parse_material_side, parse_pawn_flags};
#[cfg(feature = "portable-source")]
pub use native::OwnedNativeQuerySession;
pub use native::{DatabaseFactory, NativeCapabilities, NativeQueryError, NativeQuerySession};
pub use text::TextMatch;
