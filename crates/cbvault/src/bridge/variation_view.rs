//! Borrow one decoded alternative at a time, without a materialized tree.
use super::{Database, GameBuf, GameHeaderRef, search::SelectedReplay};
use cbvault_chess::decode::MoveSink;
use cbvault_format::{error::Error, game::RecordKind};
use chessdb::{GameId, VariationLine, read::VisitError};
use gigachess::Board;
use std::path::Path;

type Result<T> = std::result::Result<T, Error>;

// Keep native and consumer failure domains distinct throughout traversal.
enum LineFailure<V> {
    Driver(Error),
    Visitor(V),
}
impl<V> From<Error> for LineFailure<V> {
    fn from(e: Error) -> Self {
        Self::Driver(e)
    }
}
impl LineFailure<Error> {
    fn native(self) -> Error {
        match self {
            Self::Driver(e) | Self::Visitor(e) => e,
        }
    }
}
impl<V> LineFailure<V> {
    fn canonical(self) -> VisitError<crate::query::NativeQueryError, V> {
        match self {
            Self::Driver(e) => VisitError::Driver(e.into()),
            Self::Visitor(e) => VisitError::Visitor(e),
        }
    }
}

struct Lines<'a, F, V> {
    base: &'a Path,
    words: &'a mut Vec<u16>,
    visit: F,
    path: Vec<u32>,
    pending: Vec<Vec<u32>>,
    local: u32,
    error: Option<LineFailure<V>>,
    cancel: chessdb::query::Cancellation<'a>,
    include_mainline: bool,
}
impl<V, F: FnMut(&[u32], VariationLine<'_>) -> std::result::Result<(), V>> Lines<'_, F, V> {
    fn fail(&mut self, reason: &str) {
        self.error = Some(LineFailure::Driver(Error::corrupt(self.base, 0, reason)));
    }
    fn emit(&mut self) {
        if self.error.is_none()
            && (self.include_mainline || !self.path.is_empty())
            && let Err(e) = (self.visit)(&self.path, VariationLine::from_words(self.words))
        {
            self.error = Some(LineFailure::Visitor(e));
        }
        self.words.clear();
    }
}
impl<V, F: FnMut(&[u32], VariationLine<'_>) -> std::result::Result<(), V>> MoveSink for Lines<'_, F, V> {
    fn play(&mut self, _: &Board, mv: u16, _: bool) {
        if let Some(n) = self.local.checked_add(1) {
            self.local = n;
        } else {
            self.fail("variation ply overflow");
            return;
        }
        if self.include_mainline || !self.path.is_empty() {
            if self.words.len() >= 1_000_000 {
                self.fail("variation line word limit");
                return;
            }
            self.words.push(mv);
        }
    }
    fn played(&mut self, _: &Board) {}
    fn branch(&mut self) {
        if self.error.is_some() {
            return;
        }
        let Some(anchor) = self.local.checked_sub(1) else {
            self.fail("variation without anchor");
            return;
        };
        let Some(path) = super::alternative_path(&self.path, anchor) else {
            self.fail("variation path limit or alternative overflow");
            return;
        };
        if self.pending.len() >= 256 {
            self.fail("variation pending limit");
            return;
        }
        self.pending.push(path);
    }
    fn resume(&mut self) {
        self.emit();
        if self.error.is_some() {
            return;
        }
        let Some(path) = self.pending.pop() else {
            self.fail("variation without pending branch");
            return;
        };
        self.path = path;
        self.local = 0;
    }
    fn stopped(&self) -> bool {
        self.error.is_some() || self.cancel.check().is_err()
    }
    fn wants_variation_caches(&self) -> bool {
        false
    }
}
impl Database {
    /// Visit native alternatives without constructing an owned game tree.
    pub fn visit_variations(
        &self,
        id: GameId,
        scratch: &mut GameBuf,
        visit: impl FnMut(&[u32], VariationLine<'_>) -> Result<()>,
    ) -> Result<()> {
        self.walk_lines(id, scratch, visit, chessdb::query::Cancellation::default(), false).map(|_| ())
    }
}
impl Database {
    /// Borrow the complete mainline and every alternative in native traversal
    /// order, and return the validated initial board. The empty path is
    /// the mainline. Cancellation or a visitor failure invalidates the prefix.
    /// This avoids a separate mainline decode or a textual start-position round trip.
    pub fn visit_record_lines(
        &self,
        id: GameId,
        scratch: &mut GameBuf,
        visit: impl FnMut(&[u32], VariationLine<'_>) -> Result<()>,
        cancel: chessdb::query::Cancellation<'_>,
    ) -> std::result::Result<Board, crate::query::NativeQueryError> {
        cancel.check()?;
        let native = u32::try_from(id).map_err(|_| Error::corrupt(self.base(), 0, "record id outside native range"))?;
        let h = self.header_ref(native)?;
        self.visit_record_lines_for_header(h, scratch, visit, cancel)
    }

    pub(crate) fn visit_record_lines_for_header(
        &self,
        h: GameHeaderRef<'_>,
        scratch: &mut GameBuf,
        visit: impl FnMut(&[u32], VariationLine<'_>) -> Result<()>,
        cancel: chessdb::query::Cancellation<'_>,
    ) -> std::result::Result<Board, crate::query::NativeQueryError> {
        cancel.check()?;
        let board = self.walk_header_lines(h, scratch, visit, cancel, true)?;
        cancel.check()?;
        Ok(board)
    }

    fn walk_lines(
        &self,
        id: GameId,
        scratch: &mut GameBuf,
        visit: impl FnMut(&[u32], VariationLine<'_>) -> Result<()>,
        cancel: chessdb::query::Cancellation<'_>,
        include_mainline: bool,
    ) -> Result<Board> {
        let native = u32::try_from(id).map_err(|_| Error::corrupt(self.base(), 0, "record id outside native range"))?;
        let h = self.header_ref(native)?;
        self.walk_header_lines(h, scratch, visit, cancel, include_mainline)
    }

    pub(crate) fn visit_variations_typed<V>(
        &self,
        id: GameId,
        scratch: &mut GameBuf,
        visit: impl FnMut(&[u32], VariationLine<'_>) -> std::result::Result<(), V>,
        cancel: chessdb::query::Cancellation<'_>,
    ) -> std::result::Result<(), VisitError<crate::query::NativeQueryError, V>> {
        let driver = |e: Error| VisitError::Driver(e.into());
        cancel.check().map_err(|e| VisitError::Driver(e.into()))?;
        let native =
            u32::try_from(id).map_err(|_| driver(Error::corrupt(self.base(), 0, "record id outside native range")))?;
        let h = self.header_ref(native).map_err(driver)?;
        self.walk_header_lines_typed(h, scratch, visit, cancel, false).map_err(LineFailure::canonical)?;
        cancel.check().map_err(|e| VisitError::Driver(e.into()))?;
        Ok(())
    }

    fn walk_header_lines(
        &self,
        h: GameHeaderRef<'_>,
        scratch: &mut GameBuf,
        visit: impl FnMut(&[u32], VariationLine<'_>) -> Result<()>,
        cancel: chessdb::query::Cancellation<'_>,
        include_mainline: bool,
    ) -> Result<Board> {
        self.walk_header_lines_typed(h, scratch, visit, cancel, include_mainline).map_err(LineFailure::native)
    }

    fn walk_header_lines_typed<V>(
        &self,
        h: GameHeaderRef<'_>,
        scratch: &mut GameBuf,
        visit: impl FnMut(&[u32], VariationLine<'_>) -> std::result::Result<(), V>,
        cancel: chessdb::query::Cancellation<'_>,
        include_mainline: bool,
    ) -> std::result::Result<Board, LineFailure<V>> {
        if h.is_deleted() || !matches!(h.kind(), RecordKind::Game | RecordKind::Analysis) {
            return Err(Error::corrupt(self.base(), 0, "record not eligible for variation access").into());
        }
        scratch.variation_words.clear();
        let mut sink = Lines {
            base: self.base(),
            words: &mut scratch.variation_words,
            visit,
            path: Vec::new(),
            pending: Vec::new(),
            local: 0,
            error: None,
            cancel,
            include_mainline,
        };
        let board = SelectedReplay::new(self).walk(h, &mut sink)?;
        if cancel.check().is_ok() {
            sink.emit();
        }
        if let Some(e) = sink.error {
            return Err(e);
        }
        Ok(board)
    }
}
