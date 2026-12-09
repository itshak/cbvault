//! Diagnostic, not a release gate: isolate classic frame and replay cost.
use cbvault::bridge::{Database, GameBuf};
use cbvault_format::{cbh::moves::GameMoves, error::Result as NativeResult, file::DbFile};
use std::{hint::black_box, time::Instant};
type Any<T> = Result<T, Box<dyn std::error::Error>>;

fn frame(file: &DbFile, at: u64) -> Any<GameMoves<'_>> {
    let h = file.slice_at(at, 4).ok_or("frame head")?;
    let size = u32::from_be_bytes([0, h[1], h[2], h[3]]) as usize;
    let bytes = file.slice_at(at, size).ok_or("frame body")?;
    Ok(GameMoves::parse(file.path(), bytes)?)
}
fn measure(mut pass: impl FnMut() -> Any<()>) -> Any<u128> {
    pass()?;
    let start = Instant::now();
    for _ in 0..8 {
        pass()?;
    }
    Ok(start.elapsed().as_nanos() / 8)
}
fn main() -> Any<()> {
    let a: Vec<_> = std::env::args().collect();
    let db = Database::open(&a[1])?;
    let n: u32 = a[2].parse()?;
    let mut seed = 0x58b0a13du64;
    let ids: Vec<_> = (0..2048)
        .map(|_| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            1 + ((seed >> 32) % u64::from(n)) as u32
        })
        .collect();
    let file = DbFile::open(db.members().moves.clone())?;
    assert!(file.as_slice().is_some());
    let offsets: Vec<_> = ids
        .iter()
        .map(|&id| {
            let h = db.header_ref(id)?;
            db.move_offset(&h)
        })
        .collect::<NativeResult<_>>()?;
    let frames: Vec<_> = offsets.iter().map(|&at| frame(&file, at)).collect::<Any<_>>()?;
    let mut full = GameBuf::with_capacity(512);
    let mut replay = GameBuf::with_capacity(512);
    let mut digest = 14695981039346656037u64;
    let mut units = 0usize;
    let mut metadata = 14695981039346656037u64;
    for ((&id, &at), g) in ids.iter().zip(&offsets).zip(&frames) {
        let expected = db.game_with(id, &mut full, false)?;
        replay.walk(id, at, g)?;
        assert_eq!(expected.moves, replay.moves());
        assert_eq!(expected.start_fen, replay.start_fen());
        units += expected.moves.len();
        for text in [
            expected.white,
            expected.black,
            expected.event,
            expected.site,
            expected.annotator,
            expected.source,
            expected.start_fen.unwrap_or(""),
        ] {
            for b in text.as_bytes().iter().copied().chain([0xff]) {
                metadata = (metadata ^ u64::from(b)).wrapping_mul(1099511628211);
            }
        }
        for b in id.to_le_bytes().into_iter().chain(expected.moves.iter().flat_map(|m| m.to_le_bytes())) {
            digest = (digest ^ u64::from(b)).wrapping_mul(1099511628211);
        }
    }
    let header_ns = measure(|| {
        for &id in black_box(&ids) {
            black_box(db.header_ref(id)?);
        }
        Ok(())
    })?;
    let frame_ns = measure(|| {
        for &at in black_box(&offsets) {
            black_box(frame(&file, at)?);
        }
        Ok(())
    })?;
    let replay_ns = measure(|| {
        for ((&id, &at), g) in ids.iter().zip(&offsets).zip(black_box(&frames)) {
            replay.walk(id, at, g)?;
            black_box(replay.moves());
        }
        Ok(())
    })?;
    let decode_ns = measure(|| {
        for (&id, &at) in ids.iter().zip(black_box(&offsets)) {
            let g = frame(&file, at)?;
            replay.walk(id, at, &g)?;
            black_box(replay.moves());
        }
        Ok(())
    })?;
    let full_ns = measure(|| {
        for &id in black_box(&ids) {
            black_box(db.game_with(id, &mut full, false)?);
        }
        Ok(())
    })?;
    println!(
        "{{\"count\":2048,\"units\":{units},\"fingerprint\":\"{digest:016x}\",\"metadata\":\"{metadata:016x}\",\"header_ns\":{header_ns},\"frame_ns\":{frame_ns},\"replay_ns\":{replay_ns},\"decode_ns\":{decode_ns},\"full_ns\":{full_ns}}}"
    );
    Ok(())
}
