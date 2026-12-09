//! Diagnose random 2CBH retrieval by stage. This is deliberately not a
//! production gate: isolated stage timings need not add up to the full call.
use cbvault::bridge::{Database, GameBuf};
use cbvault_format::{
    error::Result as NativeResult,
    twocbh::{Entities, GameHeader, moves::GameMoves, segment::Segment},
};
use std::{hint::black_box, time::Instant};

type Any<T> = Result<T, Box<dyn std::error::Error>>;

fn player(entities: &Entities, id: i64, scratch: &mut Vec<u8>, out: &mut String) -> NativeResult<()> {
    out.clear();
    if id >= 0
        && let Some((last, first)) = entities.player_name_into(id, scratch)?
    {
        out.push_str(&last);
        if !first.is_empty() {
            if !out.is_empty() {
                out.push_str(", ");
            }
            out.push_str(&first);
        }
    }
    Ok(())
}

fn names(entities: &Entities, h: &GameHeader, scratch: &mut Vec<u8>, out: &mut [String; 6]) -> NativeResult<()> {
    player(entities, h.white(), scratch, &mut out[0])?;
    player(entities, h.black(), scratch, &mut out[1])?;
    out[2].clear();
    out[3].clear();
    if h.tournament() >= 0
        && let Some((title, place)) = entities.tournament_name_into(h.tournament(), scratch)?
    {
        out[2].push_str(&title);
        out[3].push_str(&place);
    }
    player(entities, h.annotator(), scratch, &mut out[4])?;
    out[5].clear();
    if h.source() >= 0
        && let Some(source) = entities.source_name_into(h.source(), scratch)?
    {
        out[5].push_str(&source);
    }
    Ok(())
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
    let segment = Segment::open(db.members().moves.clone())?;
    assert!(segment.db_file().as_slice().is_some(), "mapped diagnostic only");
    let entities = db.entity_source().as_twocbh().expect("2CBH fixture");
    let headers: Vec<_> = ids
        .iter()
        .map(|&id| db.header_ref(id).map(|h| *h.as_twocbh().expect("2CBH fixture")))
        .collect::<NativeResult<_>>()?;
    let frames: Vec<_> = headers.iter().map(|h| segment.record_at(h.moves_offset())).collect::<NativeResult<_>>()?;
    let games: Vec<_> =
        frames.iter().map(|f| GameMoves::from_record(segment.path(), f.record())).collect::<NativeResult<_>>()?;
    let mut full = GameBuf::with_capacity(512);
    let mut replay = GameBuf::with_capacity(512);
    let mut scratch = Vec::new();
    let mut text: [String; 6] = std::array::from_fn(|_| String::new());
    let mut digest = 14695981039346656037u64;
    let mut units = 0usize;

    // Direct replay and entity projection must agree with the production
    // call for every sampled record before any stage can be timed.
    for ((&id, h), g) in ids.iter().zip(&headers).zip(&games) {
        let expected = db.game_with(id, &mut full, false)?;
        replay.walk_v2(id, h.moves_offset(), g)?;
        assert_eq!(expected.moves, replay.moves());
        assert_eq!(expected.start_fen, replay.start_fen());
        names(entities, h, &mut scratch, &mut text)?;
        assert_eq!(
            [expected.white, expected.black, expected.event, expected.site, expected.annotator, expected.source],
            text.each_ref().map(String::as_str)
        );
        units += expected.moves.len();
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
        for h in black_box(&headers) {
            let f = segment.record_view_into(h.moves_offset(), &mut scratch)?;
            black_box(GameMoves::from_record(segment.path(), f)?);
        }
        Ok(())
    })?;
    let replay_ns = measure(|| {
        for (h, g) in black_box(&headers).iter().zip(black_box(&games)) {
            replay.walk_v2(h.id(), h.moves_offset(), g)?;
            black_box(replay.moves());
        }
        Ok(())
    })?;
    let names_ns = measure(|| {
        for h in black_box(&headers) {
            names(entities, h, &mut scratch, &mut text)?;
            black_box(&text);
        }
        Ok(())
    })?;
    let decode_ns = measure(|| {
        for h in black_box(&headers) {
            let f = segment.record_view_into(h.moves_offset(), &mut scratch)?;
            let g = GameMoves::from_record(segment.path(), f)?;
            replay.walk_v2(h.id(), h.moves_offset(), &g)?;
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
        "{{\"count\":2048,\"units\":{units},\"fingerprint\":\"{digest:016x}\",\"header_ns\":{header_ns},\"frame_ns\":{frame_ns},\"replay_ns\":{replay_ns},\"names_ns\":{names_ns},\"decode_ns\":{decode_ns},\"full_ns\":{full_ns}}}"
    );
    Ok(())
}
