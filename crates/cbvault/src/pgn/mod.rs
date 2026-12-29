//! PGN output: native CBH/2CBH producer driving `pgnvault-core`'s high-performance
//! ChessBase-compatible writer.
//!
//! CBVault owns binary decoding (`.cbh`/`.2cbh` headers, namebase resolution,
//! move-stream decoding on `gigachess::Board`, and binary annotation extraction).
//! `pgnvault-core` owns PGN serialization (tag escaping, player/round/clock
//! formatting, fused mainline and move-tree SAN emission, comment/NAG/directive
//! formatting, and PGN lexical range splitting).

/// The PGN text splitter delegated to `pgnvault-core`.
pub mod split;
pub use split::{split_game_ranges, split_games};

/// The parallel export pipeline (Rayon, record-ordered output).
pub mod parallel;
pub use parallel::{
    DEFAULT_BATCH, ExportStats, export_parallel, export_range, export_range_from, export_span, export_span_report,
    export_span_report_with_options, export_span_with_options,
};

use std::io::{self, Write};
use std::path::Path;

use cbvault_chess::decode::{GameRef, MoveSink, WalkScratch, start_as_played, walk_from_board};
use cbvault_chess::start::{Start, StartCache, standard_board, start_board_cached};
use cbvault_format::cbh::bytes::NameBuf;
use cbvault_format::cbh::cbj::CbjEntry;
use cbvault_format::cbh::{Entities, GameAnnotations, GameMoves};
use cbvault_format::error::{Error, Result};
use cbvault_format::game::annotations::{Annotation, GAME_POSITION, Quotation, Training, TrainingKind, timing};
use cbvault_format::game::{GameResult, Head, RecordKind, Source, Team, Tournament};
use gigachess::{Board, Move};
use pgnvault_core::{
    AnnotationIndexMode, ChessBaseTagWriter, FusedChessBaseSink, NativeAnnotationArena, NativeLocalizedText,
    NativePgnWriter, NativeTrainingSolution, NativeTrainingSpec, TreeChessBaseSink,
};

/// Options controlling PGN export formatting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PgnOptions {
    /// Emit ChessBase GUI-specific extended PGN tags (`[Annotator]`,
    /// `[WhiteTeam]`, `[BlackTeam]`, `[WhiteTeamCountry]`,
    /// `[BlackTeamCountry]`, `[WhiteFideId]`, `[BlackFideId]`, `[GameId]`,
    /// `[Beauty]`, `[EventDate]`, `[EventType]`, `[EventRounds]`,
    /// `[EventCategory]`, `[EventCountry]`, `[SourceTitle]`, `[Source]`,
    /// `[SourceDate]`, `[SourceVersion]`, `[SourceVersionDate]`,
    /// `[SourceQuality]`, `[TimeControl]`, `[WhiteClock]`, `[BlackClock]`,
    /// `[PlyCount]`) when present.
    pub gui_tags: bool,
}

/// The result as ChessBase's export writes it: `*` where the record has
/// result 7 (both players lost); `0-0` is no PGN result token.
pub fn result_tag(result: GameResult) -> &'static str {
    match result {
        GameResult::BothLost => "*",
        other => other.pgn(),
    }
}

/// A game's decode error as an I/O error carrying it.
fn as_io(e: Error) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}

fn tag_as_io(e: pgnvault_core::NativeEmissionError) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}

#[inline]
fn str_from_bytes(bytes: &[u8; 10]) -> &str {
    std::str::from_utf8(bytes).unwrap_or("????.??.??")
}

/// The FEN tag ChessBase's export writes: the stored move number verbatim —
/// a record holding 0 writes `… 0 0` even though the board's own FEN, parsed
/// from 1, cannot carry it back (`docs/format-spec.md` §8).
fn fen_tag(board: &Board, start: &Start) -> String {
    let fen = board.to_fen();
    match start {
        Start::Setup(setup) if setup.move_number == 0 && fen.ends_with(" 1") => format!("{}0", &fen[..fen.len() - 1]),
        _ => fen,
    }
}

/// Timing GUI tags extracted in the same single pass as annotation staging.
#[derive(Default)]
struct TimingGuiTags {
    time_control: Option<String>,
    white_clock: Option<u32>,
    black_clock: Option<u32>,
}

/// Summary of the single-pass annotation staging step.
struct StagedAnnotations {
    timing: TimingGuiTags,
    first_nonneg: Option<(i32, u32)>,
    deferred_err: Option<Error>,
}

#[derive(Clone, Copy)]
struct AnnotationPolicy {
    is_classic: bool,
    want_timing: bool,
    page: cbvault_format::codepage::CodePage,
}

#[inline]
fn stage_one_annotation(
    arena: &mut NativeAnnotationArena,
    timing_out: &mut TimingGuiTags,
    pos: i32,
    offset: u32,
    ann: Annotation<'_>,
    policy: AnnotationPolicy,
) -> Result<()> {
    let AnnotationPolicy { is_classic, want_timing, page } = policy;
    match ann {
        Annotation::Text { before, language, text } => {
            let text = cbvault_format::game::annotations::comment_bytes(text, page);
            if page != cbvault_format::codepage::CodePage::WESTERN && std::str::from_utf8(text).is_err() {
                let decoded = page.utf8_or(text);
                arena.push_text(pos, before, language, decoded.as_bytes());
            } else {
                arena.push_text(pos, before, language, text);
            }
        }
        Annotation::Symbols { on_move, on_position, prefix } => {
            arena.push_symbols(pos, prefix, on_move, on_position);
        }
        Annotation::Squares(data) => {
            arena.push_squares(pos, data);
        }
        Annotation::Arrows(data) => {
            arena.push_arrows(pos, data);
        }
        Annotation::Other { code, data } => match code {
            0x22 => {
                if let Ok(bytes) = <[u8; 4]>::try_from(data) {
                    let bits = if is_classic { u32::from_be_bytes(bytes) } else { u32::from_le_bytes(bytes) };
                    arena.push_medal(pos, bits);
                }
            }
            0x21 => {
                if let Some((score, depth)) = timing::evaluation_pair(data) {
                    arena.push_eval(pos, i32::from(score), i32::from(depth));
                }
            }
            0x07 => {
                if let Some((h, m, s, hs)) = timing::time_spent(data, is_classic) {
                    arena.push_time_spent(pos, u32::from(h), m, s, hs);
                }
            }
            0x26 if pos == GAME_POSITION => {
                if let Some(entries) = timing::evaluations(data, is_classic)
                    && let Some(last) = entries.len().checked_sub(1)
                {
                    let first = entries.iter().position(|e| e.flag != 0xff).unwrap_or(0);
                    arena.set_evp_if_empty(first, last, entries[first..].iter().map(|e| e.profile_value()));
                }
            }
            0x13 => {
                if is_classic {
                    if let Some(q) = Quotation::parse_classic_with_codepage(data, page)
                        .or_else(|| Quotation::parse_with_codepage(data, page))
                    {
                        arena.push_quotation_with(pos, |s| q.chessbase_text_into(s));
                    }
                } else {
                    let mut text = String::new();
                    match Quotation::parse_v2_chessbase_text_with_codepage(data, &mut text, page) {
                        Some(true) => {
                            arena.push_quotation_with(pos, |s| {
                                s.clear();
                                s.push_str(&text);
                            });
                        }
                        Some(false) => {}
                        None if data.starts_with(&[1, 2]) => {
                            return Err(Error::corrupt(
                                "<.2cba>",
                                u64::from(offset),
                                "unhandled 2CBH quoted-game annotation payload",
                            ));
                        }
                        None => {}
                    }
                }
            }
            0x09 => {
                let t = Training::parse_with_codepage(data, is_classic, page).ok_or_else(|| {
                    Error::corrupt("<training>", u64::from(offset), "unrecognized or truncated training annotation")
                })?;
                if matches!(t.kind, TrainingKind::Other(_)) {
                    return Err(Error::corrupt("<training>", u64::from(offset), "unsupported training question kind"));
                }
                push_training_into_arena(arena, pos, &t);
            }
            0x24 if want_timing && timing_out.time_control.is_none() => {
                if let Some(stages) = timing::time_control(data, is_classic) {
                    timing_out.time_control = timing::format_time_control_pgn(&stages);
                }
            }
            0x16 if want_timing && timing_out.white_clock.is_none() && pos <= 0 => {
                timing_out.white_clock = timing::clock_time_cs(data, is_classic);
            }
            0x17 if want_timing && timing_out.black_clock.is_none() && pos <= 0 => {
                timing_out.black_clock = timing::clock_time_cs(data, is_classic);
            }
            _ => {}
        },
    }
    Ok(())
}

#[cold]
fn push_training_into_arena(arena: &mut NativeAnnotationArena, pos: i32, t: &Training) {
    fn map_loc(src: &[cbvault_format::game::annotations::LocalizedText]) -> Vec<NativeLocalizedText<'_>> {
        src.iter().map(|e| NativeLocalizedText { language: e.language, text: e.text.as_str() }).collect()
    }
    let questions = map_loc(&t.questions);
    let hints1 = map_loc(&t.hints1);
    let hints2 = map_loc(&t.hints2);
    let mut choice_vecs: Vec<Vec<NativeLocalizedText<'_>>> = Vec::with_capacity(t.solutions.len());
    let mut feedback_vecs: Vec<Vec<NativeLocalizedText<'_>>> = Vec::with_capacity(t.solutions.len());
    let mut uci_strings: Vec<String> = Vec::with_capacity(t.solutions.len());
    for sol in &t.solutions {
        choice_vecs.push(map_loc(&sol.choices));
        feedback_vecs.push(map_loc(&sol.feedback));
        let mut s = String::new();
        if let Some(mv) = sol.move_bytes {
            mv.chessbase_uci_into(&mut s);
        }
        uci_strings.push(s);
    }
    let solutions: Vec<NativeTrainingSolution<'_>> = t
        .solutions
        .iter()
        .enumerate()
        .map(|(i, sol)| NativeTrainingSolution {
            choices: &choice_vecs[i],
            move_uci: uci_strings[i].as_str(),
            feedback: &feedback_vecs[i],
            points: u32::from(sol.points),
        })
        .collect();
    let spec = NativeTrainingSpec {
        is_multiple_choice: matches!(t.kind, TrainingKind::MultipleChoice),
        questions: &questions,
        hints1: &hints1,
        hints2: &hints2,
        solutions: &solutions,
    };
    arena.push_training(pos, &spec);
}

fn stage_classic_annotations(
    arena: &mut NativeAnnotationArena,
    anns: Option<&GameAnnotations<'_>>,
    want_timing: bool,
    page: cbvault_format::codepage::CodePage,
) -> StagedAnnotations {
    let mut timing_out = TimingGuiTags::default();
    let mut first_nonneg = None;
    let mut deferred_err = None;
    if let Some(a) = anns
        && !a.is_empty()
    {
        for item in a.iter() {
            let item = match item {
                Ok(it) => it,
                Err(e) => {
                    deferred_err = Some(e);
                    break;
                }
            };
            if item.position >= 0 && first_nonneg.is_none() {
                first_nonneg = Some((item.position, item.offset));
            }
            if let Err(e) = stage_one_annotation(
                arena,
                &mut timing_out,
                item.position,
                item.offset,
                item.annotation,
                AnnotationPolicy { is_classic: true, want_timing, page },
            ) {
                deferred_err = Some(e);
                break;
            }
        }
    }
    StagedAnnotations { timing: timing_out, first_nonneg, deferred_err }
}

fn stage_v2_annotations(
    arena: &mut NativeAnnotationArena,
    anns: Option<&cbvault_format::twocbh::Annotations<'_>>,
    want_timing: bool,
    page: cbvault_format::codepage::CodePage,
) -> StagedAnnotations {
    let mut timing_out = TimingGuiTags::default();
    let mut first_nonneg = None;
    let mut deferred_err = None;
    if let Some(a) = anns
        && !a.is_empty()
    {
        for item in a.iter_items() {
            let item = match item {
                Ok(it) => it,
                Err(e) => {
                    deferred_err = Some(e);
                    break;
                }
            };
            if item.position < GAME_POSITION {
                deferred_err = Some(Error::corrupt("<.2cba>", u64::from(item.offset), "negative position below -1"));
                break;
            }
            if item.position >= 0 && first_nonneg.is_none() {
                first_nonneg = Some((item.position, item.offset));
            }
            if let Err(e) = stage_one_annotation(
                arena,
                &mut timing_out,
                item.position,
                item.offset,
                item.annotation,
                AnnotationPolicy { is_classic: false, want_timing, page },
            ) {
                deferred_err = Some(e);
                break;
            }
        }
    }
    StagedAnnotations { timing: timing_out, first_nonneg, deferred_err }
}

/// Thin zero-cost `MoveSink` adapter forwarding directly to `FusedChessBaseSink`.
struct FusedMoveAdapter<'w, 'o>(FusedChessBaseSink<'w, 'o>);

impl MoveSink for FusedMoveAdapter<'_, '_> {
    #[inline(always)]
    fn play(&mut self, before: &Board, mv: u16, _main: bool) {
        self.0.on_move_before(before, Move::from_word(mv));
    }

    #[inline(always)]
    fn played(&mut self, after: &Board) {
        self.0.on_move_after(after);
    }

    #[inline(always)]
    fn branch(&mut self) {
        self.0.on_branch();
    }

    #[inline(always)]
    fn resume(&mut self) {
        self.0.on_resume();
    }

    #[inline(always)]
    fn wants_checkers(&self) -> bool {
        true
    }
}

/// Thin zero-cost `MoveSink` adapter forwarding directly to `TreeChessBaseSink`.
struct TreeMoveAdapter<'w>(TreeChessBaseSink<'w>);

impl MoveSink for TreeMoveAdapter<'_> {
    #[inline(always)]
    fn play(&mut self, before: &Board, mv: u16, _main: bool) {
        self.0.on_move_before(before, Move::from_word(mv));
    }

    #[inline(always)]
    fn played(&mut self, after: &Board) {
        self.0.on_move_after(after);
    }

    #[inline(always)]
    fn branch(&mut self) {
        self.0.on_branch();
    }

    #[inline(always)]
    fn resume(&mut self) {
        self.0.on_resume();
    }

    #[inline(always)]
    fn wants_checkers(&self) -> bool {
        true
    }
}

/// Reusable entity-name decode buffers kept per writer.
#[derive(Debug, Default)]
struct Names {
    native_entity_scratch: Vec<u8>,
    white_last: NameBuf,
    white_first: NameBuf,
    black_last: NameBuf,
    black_first: NameBuf,
    title: NameBuf,
    place: NameBuf,
}

fn push_team_gui_tags(
    tags: &mut ChessBaseTagWriter<'_>,
    team_head: &[u8],
    country_head: &[u8],
    team: &Team,
) -> io::Result<()> {
    if !team.name.is_empty() {
        tags.try_push_legacy_escaped_tag(team_head, &team.name).map_err(tag_as_io)?;
    }
    if let Some(cc) = team.country_code() {
        tags.push_raw_tag(country_head, cc);
    }
    Ok(())
}

fn push_tournament_gui_tags(tags: &mut ChessBaseTagWriter<'_>, t: &Tournament) {
    if t.start.0 != 0 {
        tags.push_raw_tag(b"[EventDate \"", str_from_bytes(&t.start.text()));
    }
    if let Some(et) = t.event_type_pgn() {
        tags.push_raw_tag(b"[EventType \"", &et);
    }
    if t.rounds > 0 {
        tags.push_u32_tag(b"[EventRounds \"", u32::from(t.rounds));
    }
    if t.event_category > 0 {
        tags.push_u32_tag(b"[EventCategory \"", u32::from(t.event_category));
    }
    if let Some(cc) = t.country_code() {
        tags.push_raw_tag(b"[EventCountry \"", cc);
    }
}

fn push_source_gui_tags(tags: &mut ChessBaseTagWriter<'_>, s: &Source) -> io::Result<()> {
    if !s.title.is_empty() {
        tags.try_push_legacy_escaped_tag(b"[SourceTitle \"", &s.title).map_err(tag_as_io)?;
    }
    if !s.publisher.is_empty() {
        tags.try_push_legacy_escaped_tag(b"[Source \"", &s.publisher).map_err(tag_as_io)?;
    }
    if s.date.0 != 0 {
        tags.push_raw_tag(b"[SourceDate \"", str_from_bytes(&s.date.text()));
    }
    if s.version > 0 {
        tags.push_u32_tag(b"[SourceVersion \"", u32::from(s.version));
    }
    if s.version_date.0 != 0 {
        tags.push_raw_tag(b"[SourceVersionDate \"", str_from_bytes(&s.version_date.text()));
    }
    if s.quality > 0 {
        tags.push_u32_tag(b"[SourceQuality \"", u32::from(s.quality));
    }
    Ok(())
}

fn push_timing_gui_tags(tags: &mut ChessBaseTagWriter<'_>, timing_tags: &TimingGuiTags) -> io::Result<()> {
    if let Some(ref tc) = timing_tags.time_control {
        tags.try_push_legacy_escaped_tag(b"[TimeControl \"", tc).map_err(tag_as_io)?;
    }
    if let Some(wc) = timing_tags.white_clock {
        let (h, m, s) = timing::clock_hms(wc);
        tags.push_clock_tag(b"[WhiteClock \"", h, m, s);
    }
    if let Some(bc) = timing_tags.black_clock {
        let (h, m, s) = timing::clock_hms(bc);
        tags.push_clock_tag(b"[BlackClock \"", h, m, s);
    }
    Ok(())
}

/// Write classic CBH tags directly into `out`. Returns the byte offset where
/// `[PlyCount "0"]\n` should be spliced if `total_plies` was not yet known
/// (`None`) and turns out to be 0.
#[allow(clippy::too_many_arguments)]
fn write_tags_classic<H: Head>(
    out: &mut Vec<u8>,
    header: &H,
    entities: &Entities,
    start: &Start,
    board: Option<&Board>,
    total_plies: Option<u32>,
    names: &mut Names,
    timing_tags: &TimingGuiTags,
    cbj: Option<&CbjEntry>,
    options: PgnOptions,
) -> io::Result<usize> {
    let mut tags = ChessBaseTagWriter::new(out);
    let id = |v: i64| -> Option<u32> { (v >= 0).then_some(v as u32) };
    let (event, place) = match id(header.tournament())
        .map(|id| entities.tournament_into(id, &mut names.title, &mut names.place))
        .transpose()
        .map_err(as_io)?
        .flatten()
    {
        Some((_start, title, place)) => {
            (if title.is_empty() { "?" } else { title }, if place.is_empty() { "?" } else { place })
        }
        None => ("?", "?"),
    };
    tags.try_push_legacy_escaped_tag(b"[Event \"", event).map_err(tag_as_io)?;
    tags.try_push_legacy_escaped_tag(b"[Site \"", place).map_err(tag_as_io)?;
    tags.push_raw_tag(b"[Date \"", str_from_bytes(&header.played_date().text()));
    let (r, sub) = header.round();
    tags.push_round_tag(r, sub);
    let white = id(header.white())
        .map(|id| entities.player_into(id, &mut names.white_last, &mut names.white_first))
        .transpose()
        .map_err(as_io)?
        .flatten();
    tags.try_push_legacy_player_tag(b"[White \"", white).map_err(tag_as_io)?;
    let black = id(header.black())
        .map(|id| entities.player_into(id, &mut names.black_last, &mut names.black_first))
        .transpose()
        .map_err(as_io)?
        .flatten();
    tags.try_push_legacy_player_tag(b"[Black \"", black).map_err(tag_as_io)?;
    tags.push_raw_tag(b"[Result \"", result_tag(header.result()));
    if let Some(eco) = header.eco().code_text() {
        tags.push_ascii_tag(b"[ECO \"", &eco);
    }
    let (white_elo, black_elo) = header.elo();
    if white_elo > 0 {
        tags.push_u32_tag(b"[WhiteElo \"", white_elo as u32);
    }
    if black_elo > 0 {
        tags.push_u32_tag(b"[BlackElo \"", black_elo as u32);
    }
    if options.gui_tags {
        if let Some(ann_id) = id(header.annotator())
            && let Some(ann) = entities.annotator(ann_id).map_err(as_io)?
            && !ann.is_empty()
        {
            tags.try_push_legacy_escaped_tag(b"[Annotator \"", &ann).map_err(tag_as_io)?;
        }
        if let Some(cbj) = cbj {
            if let Some(wt) = cbj.white_team
                && let Some(team) = entities.team_info(wt).map_err(as_io)?
            {
                push_team_gui_tags(&mut tags, b"[WhiteTeam \"", b"[WhiteTeamCountry \"", &team)?;
            }
            if let Some(bt) = cbj.black_team
                && let Some(team) = entities.team_info(bt).map_err(as_io)?
            {
                push_team_gui_tags(&mut tags, b"[BlackTeam \"", b"[BlackTeamCountry \"", &team)?;
            }
            if cbj.game_id > 0 {
                tags.push_u64_tag(b"[GameId \"", cbj.game_id);
            }
        }
        if let Some(wid) = id(header.white())
            && let Some(p) = entities.player(wid).map_err(as_io)?
            && p.fide_id > 0
        {
            tags.push_u32_tag(b"[WhiteFideId \"", p.fide_id);
        }
        if let Some(bid) = id(header.black())
            && let Some(p) = entities.player(bid).map_err(as_io)?
            && p.fide_id > 0
        {
            tags.push_u32_tag(b"[BlackFideId \"", p.fide_id);
        }
        if let Some(tid) = id(header.tournament())
            && let Some(t) = entities.tournament(tid).map_err(as_io)?
        {
            push_tournament_gui_tags(&mut tags, &t);
        }
        if let Some(sid) = id(header.source())
            && let Some(s) = entities.source_info(sid).map_err(as_io)?
        {
            push_source_gui_tags(&mut tags, &s)?;
        }
        push_timing_gui_tags(&mut tags, timing_tags)?;
    }
    let ply_insert_idx = tags.buffer().len();
    if let Some(plies) = total_plies
        && (options.gui_tags || plies == 0)
    {
        tags.push_u32_tag(b"[PlyCount \"", plies);
    }
    if *start != Start::Standard {
        if matches!(start, Start::Chess960(_)) || matches!(start, Start::Setup(s) if s.chess960) {
            tags.push_raw_tag(b"[Variant \"", "Chess960");
        }
        tags.push_raw_tag(b"[SetUp \"", "1");
        let fen = fen_tag(board.expect("validated custom start"), start);
        tags.push_raw_tag(b"[FEN \"", &fen);
    }
    tags.finish_tags();
    Ok(ply_insert_idx)
}

#[allow(clippy::too_many_arguments)]
fn write_tags_v2(
    out: &mut Vec<u8>,
    header: &cbvault_format::twocbh::GameHeader,
    entities: &cbvault_format::twocbh::Entities,
    start: &Start,
    board: Option<&Board>,
    total_plies: Option<u32>,
    names: &mut Names,
    timing_tags: &TimingGuiTags,
    options: PgnOptions,
) -> io::Result<usize> {
    let mut tags = ChessBaseTagWriter::new(out);
    let analysis = header.kind() == RecordKind::Analysis;
    let tournament = if !analysis && header.tournament() >= 0 {
        entities.tournament_name_into(header.tournament(), &mut names.native_entity_scratch).map_err(as_io)?
    } else {
        None
    };
    let (event, place) = tournament.as_ref().map_or(("?", "?"), |(title, place)| {
        (if title.is_empty() { "?" } else { title.as_ref() }, if place.is_empty() { "?" } else { place.as_ref() })
    });
    tags.try_push_legacy_escaped_tag(b"[Event \"", event).map_err(tag_as_io)?;
    tags.try_push_legacy_escaped_tag(b"[Site \"", place).map_err(tag_as_io)?;
    tags.push_raw_tag(b"[Date \"", str_from_bytes(&header.played_date().text()));
    tags.push_round_tag(i32::from(header.round()), i32::from(header.subround()));
    for (head, id) in [(&b"[White \""[..], header.white()), (&b"[Black \""[..], header.black())] {
        let player = if !analysis && id >= 0 {
            entities.player_name_into(id, &mut names.native_entity_scratch).map_err(as_io)?
        } else {
            None
        };
        tags.try_push_legacy_player_tag(head, player.as_ref().map(|(last, first)| (last.as_ref(), first.as_ref())))
            .map_err(tag_as_io)?;
    }
    tags.push_raw_tag(b"[Result \"", result_tag(header.result()));
    if let Some(eco) = header.eco().code_text() {
        tags.push_ascii_tag(b"[ECO \"", &eco);
    }
    let (white_elo, black_elo) = (header.white_elo(), header.black_elo());
    if white_elo > 0 {
        tags.push_u32_tag(b"[WhiteElo \"", white_elo as u32);
    }
    if black_elo > 0 {
        tags.push_u32_tag(b"[BlackElo \"", black_elo as u32);
    }
    if options.gui_tags {
        if header.annotator() >= 0
            && let Some((last, first)) = entities.player_name(header.annotator()).map_err(as_io)?
            && (!last.is_empty() || !first.is_empty())
        {
            tags.try_push_legacy_player_tag(b"[Annotator \"", Some((&last, &first))).map_err(tag_as_io)?;
        }
        if !analysis {
            if header.white_team() >= 0
                && let Some(team) = entities.team_info(header.white_team()).map_err(as_io)?
            {
                push_team_gui_tags(&mut tags, b"[WhiteTeam \"", b"[WhiteTeamCountry \"", &team)?;
            }
            if header.black_team() >= 0
                && let Some(team) = entities.team_info(header.black_team()).map_err(as_io)?
            {
                push_team_gui_tags(&mut tags, b"[BlackTeam \"", b"[BlackTeamCountry \"", &team)?;
            }
            if header.white() >= 0
                && let Some(p) = entities.player(header.white()).map_err(as_io)?
                && p.fide_id > 0
            {
                tags.push_u32_tag(b"[WhiteFideId \"", p.fide_id);
            }
            if header.black() >= 0
                && let Some(p) = entities.player(header.black()).map_err(as_io)?
                && p.fide_id > 0
            {
                tags.push_u32_tag(b"[BlackFideId \"", p.fide_id);
            }
            if header.tournament() >= 0
                && let Some(t) = entities.tournament(header.tournament()).map_err(as_io)?
            {
                push_tournament_gui_tags(&mut tags, &t);
            }
        }
        if header.source() >= 0
            && let Some(s) = entities.source_info(header.source()).map_err(as_io)?
        {
            push_source_gui_tags(&mut tags, &s)?;
        }
        if header.game_id() > 0 {
            tags.push_u64_tag(b"[GameId \"", header.game_id());
        }
        if header.beauty() > 0 {
            tags.push_u64_tag(b"[Beauty \"", header.beauty());
        }
        push_timing_gui_tags(&mut tags, timing_tags)?;
    }
    let ply_insert_idx = tags.buffer().len();
    if let Some(plies) = total_plies
        && (options.gui_tags || plies == 0)
    {
        tags.push_u32_tag(b"[PlyCount \"", plies);
    }
    if *start != Start::Standard {
        if matches!(start, Start::Chess960(_)) || matches!(start, Start::Setup(s) if s.chess960) {
            tags.push_raw_tag(b"[Variant \"", "Chess960");
        }
        tags.push_raw_tag(b"[SetUp \"", "1");
        let fen = fen_tag(board.expect("validated custom start"), start);
        tags.push_raw_tag(b"[FEN \"", &fen);
    }
    tags.finish_tags();
    Ok(ply_insert_idx)
}

/// Writes PGN into a caller's sink, reusing its buffers from game to game,
/// backed by `pgnvault-core`'s [`NativePgnWriter`].
pub struct PgnWriter {
    core: NativePgnWriter,
    walk_scratch: WalkScratch,
    names: Names,
    starts: StartCache,
    game_buf: Vec<u8>,
    legacy_codepage: cbvault_format::codepage::CodePage,
}

impl std::fmt::Debug for PgnWriter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PgnWriter").field("capacity", &self.capacity()).finish()
    }
}

impl Default for PgnWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl PgnWriter {
    /// A writer with empty buffers.
    pub fn new() -> PgnWriter {
        PgnWriter {
            core: NativePgnWriter::new(),
            walk_scratch: WalkScratch::new(),
            names: Names::default(),
            starts: StartCache::new(),
            game_buf: Vec::new(),
            legacy_codepage: cbvault_format::codepage::CodePage::WESTERN,
        }
    }

    pub(crate) fn set_legacy_codepage(&mut self, page: cbvault_format::codepage::CodePage) {
        self.legacy_codepage = page;
    }

    /// The bytes the writer keeps for reuse (its high-water mark): a caller
    /// exporting many games holds one game's worth, not a database's.
    pub fn capacity(&self) -> usize {
        self.core.capacity()
            + self.game_buf.capacity()
            + std::mem::size_of::<Names>()
            + self.names.native_entity_scratch.capacity()
            + self.starts.len() * std::mem::size_of::<(Start, Board)>()
    }

    /// Writes game `game` of `header` as PGN: the tags, the movetext with its
    /// variations and annotations, and the result.
    pub fn write_game<H: Head>(
        &mut self,
        out: &mut impl Write,
        header: &H,
        entities: &Entities,
        game: &GameMoves<'_>,
        anns: Option<&GameAnnotations<'_>>,
    ) -> io::Result<()> {
        self.write_game_with_options(out, header, entities, game, anns, None, PgnOptions::default())
    }

    /// Writes game `game` of `header` as PGN with explicit [`PgnOptions`] and
    /// optional `.cbj` metadata for GUI tags.
    #[allow(clippy::too_many_arguments)]
    pub fn write_game_with_options<H: Head>(
        &mut self,
        out: &mut impl Write,
        header: &H,
        entities: &Entities,
        game: &GameMoves<'_>,
        anns: Option<&GameAnnotations<'_>>,
        cbj: Option<&CbjEntry>,
        options: PgnOptions,
    ) -> io::Result<()> {
        let mut buf = std::mem::take(&mut self.game_buf);
        buf.clear();
        let res = self.write_game_into_vec(&mut buf, header, entities, game, anns, cbj, options);
        let write_res = if res.is_ok() { out.write_all(&buf) } else { Ok(()) };
        self.game_buf = buf;
        res?;
        write_res
    }

    /// Render a classic CBH game directly into `out: &mut Vec<u8>` with zero
    /// intermediate per-game copy and atomic rollback on error.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn write_game_into_vec<H: Head>(
        &mut self,
        out: &mut Vec<u8>,
        header: &H,
        entities: &Entities,
        game: &GameMoves<'_>,
        anns: Option<&GameAnnotations<'_>>,
        cbj: Option<&CbjEntry>,
        options: PgnOptions,
    ) -> io::Result<()> {
        if header.kind() != RecordKind::Game && header.kind() != RecordKind::Analysis {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("record {} is not a game or analysis", header.id()),
            ));
        }
        let start_len = out.len();
        let what = GameRef::new(header.id());
        let start = start_as_played(what, game).map_err(as_io)?;
        let (initial, custom_board) = if start == Start::Standard {
            (standard_board(), None)
        } else {
            let b = start_board_cached(&start, &mut self.starts).map_err(as_io)?;
            (b, Some(b))
        };

        let staged =
            stage_classic_annotations(self.core.clear_annotations(), anns, options.gui_tags, entities.codepage());
        let has_move_anns = self.core.annotations().has_move_annotations();

        let res = (|| -> io::Result<()> {
            if !has_move_anns && !options.gui_tags {
                // Fused direct fast path: tags -> game comment -> direct movetext -> result!
                let ply_insert_idx = write_tags_classic(
                    out,
                    header,
                    entities,
                    &start,
                    custom_board.as_ref(),
                    None,
                    &mut self.names,
                    &staged.timing,
                    cbj,
                    options,
                )?;
                if self.core.annotations().has_game_comment() {
                    self.core.annotations_mut().emit_game_comment(out);
                }
                let stats = {
                    let mut adapter = FusedMoveAdapter(self.core.begin_fused_movetext(out));
                    let stats = walk_from_board(what, game, &start, initial, &mut self.walk_scratch, &mut adapter)
                        .map_err(as_io)?;
                    adapter.0.finish().map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                    stats
                };
                if let Some(e) = staged.deferred_err {
                    return Err(as_io(e));
                }
                if stats.total_plies == 0 {
                    if let Some((pos, off)) = staged.first_nonneg {
                        let path = anns.map_or(Path::new("<.cba>"), GameAnnotations::path);
                        return Err(as_io(Error::corrupt(
                            path,
                            u64::from(off),
                            format!("annotations at position {pos}, in a game without moves"),
                        )));
                    }
                    NativePgnWriter::patch_zero_ply_tag(out, ply_insert_idx);
                }
                NativePgnWriter::finish_result_bytes(out, result_tag(header.result()));
                Ok(())
            } else if !has_move_anns {
                // Fused movetext into scratch (gui_tags needs total_plies before tags).
                let stats = {
                    let mut adapter = FusedMoveAdapter(self.core.begin_fused_into_scratch());
                    let stats = walk_from_board(what, game, &start, initial, &mut self.walk_scratch, &mut adapter)
                        .map_err(as_io)?;
                    adapter.0.finish().map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                    stats
                };
                if let Some(e) = staged.deferred_err {
                    return Err(as_io(e));
                }
                if stats.total_plies == 0
                    && let Some((pos, off)) = staged.first_nonneg
                {
                    let path = anns.map_or(Path::new("<.cba>"), GameAnnotations::path);
                    return Err(as_io(Error::corrupt(
                        path,
                        u64::from(off),
                        format!("annotations at position {pos}, in a game without moves"),
                    )));
                }
                write_tags_classic(
                    out,
                    header,
                    entities,
                    &start,
                    custom_board.as_ref(),
                    Some(stats.total_plies),
                    &mut self.names,
                    &staged.timing,
                    cbj,
                    options,
                )?;
                if self.core.annotations().has_game_comment() {
                    self.core.annotations_mut().emit_game_comment(out);
                }
                out.extend_from_slice(self.core.movetext_scratch());
                NativePgnWriter::finish_result_bytes(out, result_tag(header.result()));
                Ok(())
            } else {
                // Annotated move-tree path (O(1) single-pass annotation arena).
                let stats = {
                    let mut adapter = TreeMoveAdapter(self.core.begin_tree_capture());
                    let stats = walk_from_board(what, game, &start, initial, &mut self.walk_scratch, &mut adapter)
                        .map_err(as_io)?;
                    adapter.0.finish().map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                    stats
                };
                if let Some(e) = staged.deferred_err {
                    return Err(as_io(e));
                }
                if stats.total_plies == 0
                    && let Some((pos, off)) = staged.first_nonneg
                {
                    let path = anns.map_or(Path::new("<.cba>"), GameAnnotations::path);
                    return Err(as_io(Error::corrupt(
                        path,
                        u64::from(off),
                        format!("annotations at position {pos}, in a game without moves"),
                    )));
                }
                write_tags_classic(
                    out,
                    header,
                    entities,
                    &start,
                    custom_board.as_ref(),
                    Some(stats.total_plies),
                    &mut self.names,
                    &staged.timing,
                    cbj,
                    options,
                )?;
                self.core
                    .emit_captured_tree(out, stats.total_plies, AnnotationIndexMode::StoredOrder)
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                NativePgnWriter::finish_result_bytes(out, result_tag(header.result()));
                Ok(())
            }
        })();

        if res.is_err() {
            out.truncate(start_len);
        }
        res
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_game_with_options<H: Head>(
        &mut self,
        header: &H,
        entities: &Entities,
        game: &GameMoves<'_>,
        anns: Option<&GameAnnotations<'_>>,
        cbj: Option<&CbjEntry>,
        options: PgnOptions,
    ) -> io::Result<&str> {
        let mut buf = std::mem::take(&mut self.game_buf);
        buf.clear();
        let res = self.write_game_into_vec(&mut buf, header, entities, game, anns, cbj, options);
        self.game_buf = buf;
        res?;
        std::str::from_utf8(&self.game_buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    /// Writes a 2CBH game as PGN: tags, movetext with variations, and result.
    pub fn write_game_v2(
        &mut self,
        out: &mut impl Write,
        header: &cbvault_format::twocbh::GameHeader,
        entities: &cbvault_format::twocbh::Entities,
        game: &cbvault_format::twocbh::moves::GameMoves<'_>,
        anns: Option<&cbvault_format::twocbh::Annotations<'_>>,
    ) -> io::Result<()> {
        self.write_game_v2_with_options(out, header, entities, game, anns, PgnOptions::default())
    }

    /// Writes a 2CBH game as PGN with explicit [`PgnOptions`].
    pub fn write_game_v2_with_options(
        &mut self,
        out: &mut impl Write,
        header: &cbvault_format::twocbh::GameHeader,
        entities: &cbvault_format::twocbh::Entities,
        game: &cbvault_format::twocbh::moves::GameMoves<'_>,
        anns: Option<&cbvault_format::twocbh::Annotations<'_>>,
        options: PgnOptions,
    ) -> io::Result<()> {
        let mut buf = std::mem::take(&mut self.game_buf);
        buf.clear();
        let res = self.write_game_v2_into_vec(&mut buf, header, entities, game, anns, options);
        let write_res = if res.is_ok() { out.write_all(&buf) } else { Ok(()) };
        self.game_buf = buf;
        res?;
        write_res
    }

    /// Render a 2CBH game directly into `out: &mut Vec<u8>` with zero
    /// intermediate per-game copy and atomic rollback on error.
    pub(crate) fn write_game_v2_into_vec(
        &mut self,
        out: &mut Vec<u8>,
        header: &cbvault_format::twocbh::GameHeader,
        entities: &cbvault_format::twocbh::Entities,
        game: &cbvault_format::twocbh::moves::GameMoves<'_>,
        anns: Option<&cbvault_format::twocbh::Annotations<'_>>,
        options: PgnOptions,
    ) -> io::Result<()> {
        if header.kind() != RecordKind::Game && header.kind() != RecordKind::Analysis {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("record {} is not a game or analysis", header.id()),
            ));
        }
        let start_len = out.len();
        let what = GameRef::new(header.id());
        let start = cbvault_chess::v2::decode_v2_start(game).map_err(as_io)?;
        let (initial, custom_board) = if start == Start::Standard {
            (standard_board(), None)
        } else {
            let b = start_board_cached(&start, &mut self.starts).map_err(as_io)?;
            (b, Some(b))
        };

        let staged = stage_v2_annotations(self.core.clear_annotations(), anns, options.gui_tags, self.legacy_codepage);
        let has_move_anns = self.core.annotations().has_move_annotations();

        let res = (|| -> io::Result<()> {
            if !has_move_anns && !options.gui_tags {
                let ply_insert_idx = write_tags_v2(
                    out,
                    header,
                    entities,
                    &start,
                    custom_board.as_ref(),
                    None,
                    &mut self.names,
                    &staged.timing,
                    options,
                )?;
                if self.core.annotations().has_game_comment() {
                    self.core.annotations_mut().emit_game_comment(out);
                }
                let stats = {
                    let mut adapter = FusedMoveAdapter(self.core.begin_fused_movetext(out));
                    let stats = cbvault_chess::v2::walk_v2_from_board(
                        what,
                        game,
                        initial,
                        &mut self.walk_scratch,
                        &mut adapter,
                    )
                    .map_err(as_io)?;
                    adapter.0.finish().map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                    stats
                };
                if let Some(e) = staged.deferred_err {
                    return Err(as_io(e));
                }
                if stats.total_plies == 0 {
                    if let Some((_pos, off)) = staged.first_nonneg {
                        return Err(as_io(Error::corrupt(
                            "<.2cba>",
                            u64::from(off),
                            "move annotation in a game without moves",
                        )));
                    }
                    NativePgnWriter::patch_zero_ply_tag(out, ply_insert_idx);
                }
                NativePgnWriter::finish_result_bytes(out, result_tag(header.result()));
                Ok(())
            } else if !has_move_anns {
                let stats = {
                    let mut adapter = FusedMoveAdapter(self.core.begin_fused_into_scratch());
                    let stats = cbvault_chess::v2::walk_v2_from_board(
                        what,
                        game,
                        initial,
                        &mut self.walk_scratch,
                        &mut adapter,
                    )
                    .map_err(as_io)?;
                    adapter.0.finish().map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                    stats
                };
                if let Some(e) = staged.deferred_err {
                    return Err(as_io(e));
                }
                if stats.total_plies == 0
                    && let Some((_pos, off)) = staged.first_nonneg
                {
                    return Err(as_io(Error::corrupt(
                        "<.2cba>",
                        u64::from(off),
                        "move annotation in a game without moves",
                    )));
                }
                write_tags_v2(
                    out,
                    header,
                    entities,
                    &start,
                    custom_board.as_ref(),
                    Some(stats.total_plies),
                    &mut self.names,
                    &staged.timing,
                    options,
                )?;
                if self.core.annotations().has_game_comment() {
                    self.core.annotations_mut().emit_game_comment(out);
                }
                out.extend_from_slice(self.core.movetext_scratch());
                NativePgnWriter::finish_result_bytes(out, result_tag(header.result()));
                Ok(())
            } else {
                let stats = {
                    let mut adapter = TreeMoveAdapter(self.core.begin_tree_capture());
                    let stats = cbvault_chess::v2::walk_v2_from_board(
                        what,
                        game,
                        initial,
                        &mut self.walk_scratch,
                        &mut adapter,
                    )
                    .map_err(as_io)?;
                    adapter.0.finish().map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                    stats
                };
                if let Some(e) = staged.deferred_err {
                    return Err(as_io(e));
                }
                if stats.total_plies == 0
                    && let Some((_pos, off)) = staged.first_nonneg
                {
                    return Err(as_io(Error::corrupt(
                        "<.2cba>",
                        u64::from(off),
                        "move annotation in a game without moves",
                    )));
                }
                write_tags_v2(
                    out,
                    header,
                    entities,
                    &start,
                    custom_board.as_ref(),
                    Some(stats.total_plies),
                    &mut self.names,
                    &staged.timing,
                    options,
                )?;
                self.core
                    .emit_captured_tree(out, stats.total_plies, AnnotationIndexMode::EmissionOrder)
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                NativePgnWriter::finish_result_bytes(out, result_tag(header.result()));
                Ok(())
            }
        })();

        if res.is_err() {
            out.truncate(start_len);
        }
        res
    }

    pub(crate) fn render_game_v2_with_options(
        &mut self,
        header: &cbvault_format::twocbh::GameHeader,
        entities: &cbvault_format::twocbh::Entities,
        game: &cbvault_format::twocbh::moves::GameMoves<'_>,
        anns: Option<&cbvault_format::twocbh::Annotations<'_>>,
        options: PgnOptions,
    ) -> io::Result<&str> {
        let mut buf = std::mem::take(&mut self.game_buf);
        buf.clear();
        let res = self.write_game_v2_into_vec(&mut buf, header, entities, game, anns, options);
        self.game_buf = buf;
        res?;
        std::str::from_utf8(&self.game_buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }
}
