//! Borrow one decoded alternative at a time, without a materialized tree.
use super::{Database, GameBuf, search::SelectedReplay};
use cbvault_chess::decode::MoveSink;
use cbvault_format::{error::Error, game::RecordKind};
use chessdb::{BorrowedVariations, GameId, VariationLine};
use gigachess::Board;
use std::path::Path;

type Result<T> = std::result::Result<T, Error>;

struct Lines<'a, F> {
    base: &'a Path,
    words: &'a mut Vec<u16>,
    visit: F,
    path: Vec<u32>,
    pending: Vec<Vec<u32>>,
    local: u32,
    error: Option<Error>,
    cancel: chessdb::query::Cancellation<'a>,
}
impl<F: FnMut(&[u32], VariationLine<'_>) -> Result<()>> Lines<'_, F> {
    fn fail(&mut self, reason: &str) {
        self.error = Some(Error::corrupt(self.base, 0, reason));
    }
    fn emit(&mut self) {
        if self.error.is_none()
            && !self.path.is_empty()
            && let Err(e) = (self.visit)(&self.path, VariationLine::from_words(self.words))
        {
            self.error = Some(e);
        }
        self.words.clear();
    }
}
impl<F: FnMut(&[u32], VariationLine<'_>) -> Result<()>> MoveSink for Lines<'_, F> {
    fn play(&mut self, _: &Board, mv: u16, _: bool) {
        if let Some(n) = self.local.checked_add(1) {
            self.local = n;
        } else {
            self.fail("variation ply overflow");
            return;
        }
        if !self.path.is_empty() {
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
impl BorrowedVariations for Database {
    fn visit_variations(
        &self,
        id: GameId,
        scratch: &mut GameBuf,
        visit: impl FnMut(&[u32], VariationLine<'_>) -> Result<()>,
    ) -> Result<()> {
        self.walk_variations(id, scratch, visit, chessdb::query::Cancellation::default())
    }
}
impl Database {
    /// Borrow each complete alternative with cancellation during native move replay.
    /// Delivery order is not a tree order; callers must use the canonical paths.
    /// A visitor or cancellation failure invalidates the delivered prefix.
    pub fn visit_variations_cancellable(
        &self,
        id: GameId,
        scratch: &mut GameBuf,
        visit: impl FnMut(&[u32], VariationLine<'_>) -> Result<()>,
        cancel: chessdb::query::Cancellation<'_>,
    ) -> std::result::Result<(), crate::query::NativeQueryError> {
        cancel.check()?;
        self.walk_variations(id, scratch, visit, cancel)?;
        cancel.check()?;
        Ok(())
    }

    fn walk_variations(
        &self,
        id: GameId,
        scratch: &mut GameBuf,
        visit: impl FnMut(&[u32], VariationLine<'_>) -> Result<()>,
        cancel: chessdb::query::Cancellation<'_>,
    ) -> Result<()> {
        let native = u32::try_from(id).map_err(|_| Error::corrupt(self.base(), 0, "record id outside native range"))?;
        let h = self.header_ref(native)?;
        if h.is_deleted() || !matches!(h.kind(), RecordKind::Game | RecordKind::Analysis) {
            return Err(Error::corrupt(self.base(), 0, "record not eligible for variation access"));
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
        };
        SelectedReplay::new(self).walk(h, &mut sink)?;
        if cancel.check().is_ok() {
            sink.emit();
        }
        if let Some(e) = sink.error {
            return Err(e);
        }
        Ok(())
    }
}
