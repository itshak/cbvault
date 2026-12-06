//! Borrow one decoded alternative at a time, without a materialized tree.
use super::{Database, GameBuf, search::SelectedReplay};
use cbvault_chess::decode::MoveSink;
use cbvault_format::{error::Error, game::RecordKind};
use chessdb_core_poc::{BorrowedVariations, GameId, VariationLine};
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
}
impl<F: FnMut(&[u32], VariationLine<'_>) -> Result<()>> Lines<'_, F> {
    fn fail(&mut self, reason: &str) {
        self.error = Some(Error::corrupt(self.base, 0, reason));
    }
    fn emit(&mut self) {
        if self.error.is_none() && !self.path.is_empty() {
            if let Err(e) = (self.visit)(&self.path, VariationLine::from_words(self.words)) {
                self.error = Some(e);
            }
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
        let mut path = self.path.clone();
        if anchor == 0 && !path.is_empty() {
            let Some(n) = path.last_mut().and_then(|v| v.checked_add(1)) else {
                self.fail("variation alternative overflow");
                return;
            };
            *path.last_mut().expect("nonempty") = n;
        } else {
            if path.len() >= 256 {
                self.fail("variation path limit");
                return;
            }
            path.extend([anchor, 0]);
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
        self.error.is_some()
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
        };
        SelectedReplay::new(self).walk(h, &mut sink)?;
        sink.emit();
        if let Some(e) = sink.error {
            return Err(e);
        }
        Ok(())
    }
}
