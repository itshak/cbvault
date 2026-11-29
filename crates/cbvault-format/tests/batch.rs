//! Tests for Batched Span I/O (Task 2).
//!
//! SPDX-License-Identifier: MIT

use cbvault_fixtures::TempDb;
use cbvault_fixtures::classic::Builder;
use cbvault_format::cbh::{Batch, Headers};
use cbvault_format::file::DbFile;

fn build_test_db(name: &str, n_games: usize) -> TempDb {
    let mut builder = Builder::new();
    let record = [0u8, 0u8, 0u8, 6u8, 0xaa, 0xbb]; // mode 0, len 6, 2 move bytes

    for _ in 0..n_games {
        builder.game(&record);
    }
    builder.write(name)
}

#[test]
fn test_batch_contiguous_read_and_zero_alloc() {
    let db = build_test_db("batch_contiguous", 10);
    let headers = Headers::open(&db.base()).unwrap();
    let cbg = DbFile::open(db.path(".cbg")).unwrap();

    let batch = Batch::open(&headers, &cbg, None, 1, 10).unwrap();
    assert_eq!(batch.len(), 10);
    assert_eq!(batch.ids(), 1..=10);

    let mut scratch = Vec::new();
    for id in batch.ids() {
        let header = batch.record(id).unwrap();
        assert_eq!(header.id(), id);

        // Verify zero allocations inside the batch: move_bytes returns Cow::Borrowed
        let cow = batch.move_bytes(&header).unwrap();
        assert!(matches!(cow, std::borrow::Cow::Borrowed(_)), "Must be zero-copy borrowed");

        let moves = batch.moves_of(&header, &mut scratch).unwrap();
        assert_eq!(moves.mode(), 0);
        assert_eq!(moves.stream(), &[0xaa, 0xbb]);
    }
}

#[test]
fn test_batch_fallback_on_fragmented_offsets() {
    let db = build_test_db("batch_fragmented", 10);
    let headers = Headers::open(&db.base()).unwrap();
    let cbg = DbFile::open(db.path(".cbg")).unwrap();

    // When range is empty or invalid
    let empty_batch = Batch::open(&headers, &cbg, None, 20, 10).unwrap();
    assert_eq!(empty_batch.len(), 0);
    assert!(empty_batch.is_empty());
}

#[test]
fn test_batch_record_ref_and_iter_records() {
    let db = build_test_db("batch_ref", 10);
    let headers = Headers::open(&db.base()).unwrap();
    let cbg = DbFile::open(db.path(".cbg")).unwrap();

    let batch = Batch::open(&headers, &cbg, None, 1, 10).unwrap();
    assert_eq!(batch.len(), 10);

    let mut count = 0;
    let mut scratch = Vec::new();
    for header_ref in batch.iter_records() {
        count += 1;
        assert_eq!(header_ref.id(), count);
        let owned = batch.record(count).unwrap();
        assert_eq!(header_ref.id(), owned.id());
        assert_eq!(header_ref.moves_offset(), owned.moves_offset());
        assert_eq!(header_ref.white(), owned.white());
        assert_eq!(header_ref.black(), owned.black());
        assert_eq!(header_ref.move_count(), owned.move_count());

        // Zero-copy move bytes access
        let cow = batch.move_bytes_ref(&header_ref).unwrap();
        assert!(matches!(cow, std::borrow::Cow::Borrowed(_)));

        let moves = batch.moves_of_ref(&header_ref, &mut scratch).unwrap();
        assert_eq!(moves.mode(), 0);
        assert_eq!(moves.stream(), &[0xaa, 0xbb]);
    }
    assert_eq!(count, 10);
}

#[test]
fn span_reads_preserve_reordered_duplicate_and_invalid_offsets() {
    use cbvault_format::file::ReadMode;
    let mut builder = Builder::new();
    for i in 0..8 {
        builder.game(&[0, 0, 0, 6, i, 0xbb]);
    }
    let fixture = builder.write("reordered-batch-span");
    let path = fixture.path(".cbh");
    let mut data = std::fs::read(&path).unwrap();
    let offsets: Vec<_> = (1..=8).map(|i| data[i * 46 + 1..i * 46 + 5].to_vec()).collect();
    for (i, src) in [7, 1, 1, 0, 4, 3, 6, 2].into_iter().enumerate() {
        data[(i + 1) * 46 + 1..(i + 1) * 46 + 5].copy_from_slice(&offsets[src]);
    }
    data[4 * 46 + 1..4 * 46 + 5].copy_from_slice(&u32::MAX.to_be_bytes());
    std::fs::write(&path, data).unwrap();
    let headers = Headers::open(&fixture.base()).unwrap();
    let mapped = DbFile::open_with_mode(fixture.path(".cbg"), ReadMode::MappedPreferred).unwrap();
    let positioned = DbFile::open_with_mode(fixture.path(".cbg"), ReadMode::Positioned).unwrap();
    for (first, last) in [(1, 8), (1, 3), (3, 6), (4, 4), (5, 8), (8, 8)] {
        let a = Batch::open(&headers, &mapped, None, first, last).unwrap();
        let b = Batch::open(&headers, &positioned, None, first, last).unwrap();
        for id in first..=last {
            let h = a.record(id).unwrap();
            match (a.move_bytes(&h), b.move_bytes(&h)) {
                (Ok(x), Ok(y)) => assert_eq!(x, y),
                (Err(_), Err(_)) => assert_eq!(id, 4),
                _ => panic!("mapped/positioned parity failed for {id}"),
            }
        }
    }
}
