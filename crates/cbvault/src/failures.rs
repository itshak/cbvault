//! Collect the earliest bounded diagnostics independent of worker completion.
use std::collections::BinaryHeap;
use std::sync::Mutex;

pub(crate) struct FailureLog {
    limit: usize,
    entries: Mutex<BinaryHeap<(u32, u8, String)>>,
}

impl FailureLog {
    pub(crate) fn new(limit: usize) -> Self {
        Self { limit, entries: Mutex::new(BinaryHeap::new()) }
    }

    pub(crate) fn record(&self, id: u32, stage: u8, message: impl FnOnce() -> String) {
        if self.limit == 0 {
            return;
        }
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if entries.len() == self.limit && entries.peek().is_some_and(|worst| (id, stage) > (worst.0, worst.1)) {
            return;
        }
        let entry = (id, stage, message());
        if entries.len() < self.limit {
            entries.push(entry);
        } else if entries.peek().is_some_and(|worst| entry < *worst) {
            *entries.peek_mut().expect("bounded heap is full") = entry;
        }
    }

    pub(crate) fn finish(self) -> Vec<String> {
        self.entries
            .into_inner()
            .unwrap_or_else(|e| e.into_inner())
            .into_sorted_vec()
            .into_iter()
            .map(|(_, _, msg)| msg)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::FailureLog;
    #[test]
    fn bounded_diagnostics_are_earliest_records_then_stage() {
        let log = FailureLog::new(4);
        for (id, stage) in [(400, 0), (100, 1), (9, 2), (10, 0), (9, 1), (2, 0), (1, 0), (9, 0)] {
            log.record(id, stage, || format!("{id}:{stage}"));
        }
        assert_eq!(log.finish(), ["1:0", "2:0", "9:0", "9:1"]);
        let disabled = FailureLog::new(0);
        disabled.record(1, 0, || panic!("disabled log must not format"));
        assert!(disabled.finish().is_empty());
    }
}
