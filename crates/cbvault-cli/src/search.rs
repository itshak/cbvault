//! `cbvault search <db> [options]`: the "Game data", "Position", "Material" and "Annotations" pages of
//! ChessBase's search dialog, as options. A thin shell over [`cbvault::query`]: it reads the
//! options into a canonical ChessDB expression, runs it, and prints the count, the first
//! matches, or their PGN.

use std::io::Write;
use std::time::Instant;

use cbvault::bridge::{Database, Entity, GameBuf, ReadMode};
use cbvault::query::{
    MoveNumbering, NativeQuerySession, TextMatch, TimeControl, contracts as q, parse_fragment, parse_material_side,
    parse_pawn_flags, parse_range,
};
use q::{Eligibility, Expr, Field, MetadataAtom, RatingRelation, RecordAtom, Score, TextField};

use crate::annotations::AnnotationArgs;
use crate::json_str;

pub(crate) const USAGE: &str = "usage:
  cbvault search <db> [criteria] [--from ID] [--to ID] [--threads N] [--limit N] [--pgn OUT] [--json] [--ids-only] [--no-mmap]

criteria (the \"Game data\" page of ChessBase's search dialog; all must hold):
  --white \"Last, First\"   --black \"Last, First\"   --ignore-colours   --wins-only
  --names prefix|contains|exact        how player names match (default prefix)
  --tournament TEXT   --annotator TEXT   --any-text TEXT [--not]
  --texts prefix|contains|exact        how those three match (default contains)
  --year 2020-2026.11   --eco A00-E99/99   --moves 0-22
  --moves uses provable full-move bounds; unspecified counts cannot prove a bound.
  --elo 2500-3500 [--elo-mode one|both|avg]   --elo-diff-max N   --elo-diff-min N
  --result 1-0,0-1,1/2,0-0,mate,stalemate,check   (OR within score or ending groups; AND across groups)
  --text                                search guiding texts instead of games
  --records games|analysis|all          playable record scope (default games; all = games + analysis)
  --time-control classical|rapid|blitz|correspondence

position (the \"Position\" page; replays the games kept above):
  --look-for BOARD   --or BOARD   --exclude BOARD
      BOARD is men and squares: KQRBNP White, kqrbnp Black, X/x any white/black man,
      e.g. \"Kg1 Rf1 Pf2g2h2 bh7\"; Or/Exclude may name a square more than once
  --mirror h|v|hv     also look for the fragment reflected top-bottom with the
                      colours swapped (h) or left-right (v)
  --first-move N   --length N   --last-move N   (defaults 1, 1, 40;
                      bounded inclusive window First..=Last; Length counts
                      consecutive counted positions, i.e. plies)
  --move-numbering fen|relative         FEN fullmove numbers (default) or record-relative (start = 1)
  --include-variations                  also search variation branches (default mainline only)

material (the \"Material\" page; replays the games kept above, main line only):
  --white-material SIDE   --black-material SIDE
      SIDE is a letter and a count per box: Q R B N P, M minor pieces, T total
      (king and pieces, not pawns); a count is n, n..m, n.. or ..m, e.g. \"Q0 R1 M0 P0..8\"
  --white-pawns BOXES   --black-pawns BOXES
      doubled, passed, connected, isolated, backward, each maybe negated with !,
      e.g. \"isolated,!passed\"
  --material-flags FLAGS   comma-separated: ignore-colours, difference (Black's
      boxes are Black minus White), total (White's boxes are both sides),
      opposite-bishops, even-bishops, good-bishop, bad-bishop,
      symmetric, not-symmetric, both-wings, one-wing
  --material-length N   --material-last N   (defaults 1 and 999)
  --material-from-fen FEN               exactly the material of FEN (\"Position Setup\")

The count and timings go to stderr; the matches (or --json) to stdout. --limit
caps the listed matches (default 50, 0 = all); --pgn writes every match as PGN.
--ids-only omits metadata; text output is one ID per line with JSON statistics on stderr.";

// Parser-local state only. No second database query API or evaluator.
#[derive(Default)]
struct PlayerPattern {
    last: String,
    first: String,
}
impl PlayerPattern {
    fn parse(text: &str) -> Self {
        let (last, first) = text.split_once(',').unwrap_or((text, ""));
        Self { last: last.trim().into(), first: first.trim().into() }
    }
    fn blank(&self) -> bool {
        self.last.is_empty() && self.first.is_empty()
    }
    fn expression(&self, black: bool, mode: TextMatch) -> Expr<RecordAtom> {
        let (last, first) = if black {
            (TextField::BlackLastName, TextField::BlackFirstName)
        } else {
            (TextField::WhiteLastName, TextField::WhiteFirstName)
        };
        let mut terms = Vec::new();
        if !self.last.is_empty() {
            terms.push(text_atom(last, mode, &self.last));
        }
        if !self.first.is_empty() {
            terms.push(text_atom(first, mode, &self.first));
        }
        all(terms)
    }
}
struct PositionArgs {
    look_for: cbvault::query::Fragment,
    or: cbvault::query::Fragment,
    exclude: cbvault::query::Fragment,
    mirror_horizontal: bool,
    mirror_vertical: bool,
    first: u16,
    last: u16,
    length: u16,
    numbering: MoveNumbering,
    include_variations: bool,
    sacrifice: bool,
}
impl Default for PositionArgs {
    fn default() -> Self {
        Self {
            look_for: Default::default(),
            or: Default::default(),
            exclude: Default::default(),
            mirror_horizontal: false,
            mirror_vertical: false,
            first: 1,
            last: 40,
            length: 1,
            numbering: MoveNumbering::Fen,
            include_variations: false,
            sacrifice: false,
        }
    }
}
struct MaterialArgs {
    condition: q::MaterialCondition,
    length: u16,
    last: u16,
    numbering: MoveNumbering,
}
impl Default for MaterialArgs {
    fn default() -> Self {
        Self { condition: Default::default(), length: 1, last: 999, numbering: MoveNumbering::Fen }
    }
}
#[derive(Clone, Copy)]
enum EloMode {
    One,
    Both,
    Average,
}
struct EloQuery {
    range: q::Range,
    mode: EloMode,
}
enum EloDifference {
    AtMost(i32),
    AtLeast(i32),
}
struct AnyText {
    text: String,
    negate: bool,
}
struct Criteria {
    white: PlayerPattern,
    black: PlayerPattern,
    ignore_colours: bool,
    wins_only: bool,
    names_match: TextMatch,
    texts_match: TextMatch,
    tournament: Option<String>,
    annotator: Option<String>,
    date: q::DateRange,
    eco: Option<q::EcoRange>,
    moves: Option<q::Range>,
    elo: Option<EloQuery>,
    elo_difference: Option<EloDifference>,
    results: Vec<Score>,
    endings: Vec<cbvault::query::Ending>,
    text_records: bool,
    eligibility: Eligibility,
    any_text: Option<AnyText>,
    time_control: Option<TimeControl>,
    position: Option<PositionArgs>,
    annotations: AnnotationArgs,
}
impl Default for Criteria {
    fn default() -> Self {
        Self {
            white: Default::default(),
            black: Default::default(),
            ignore_colours: false,
            wins_only: false,
            names_match: TextMatch::Prefix,
            texts_match: TextMatch::Contains,
            tournament: None,
            annotator: None,
            date: Default::default(),
            eco: None,
            moves: None,
            elo: None,
            elo_difference: None,
            results: Vec::new(),
            endings: Vec::new(),
            text_records: false,
            eligibility: Eligibility::Games,
            any_text: None,
            time_control: None,
            position: None,
            annotations: AnnotationArgs::default(),
        }
    }
}
fn all(mut v: Vec<Expr<RecordAtom>>) -> Expr<RecordAtom> {
    match v.len() {
        0 => Expr::True,
        1 => v.pop().unwrap(),
        _ => Expr::All(v),
    }
}
fn meta(a: MetadataAtom) -> Expr<RecordAtom> {
    Expr::atom(RecordAtom::Metadata(a))
}
fn text_atom(field: TextField, mode: TextMatch, value: &str) -> Expr<RecordAtom> {
    meta(MetadataAtom::Text { field, mode, value: value.to_owned() })
}
fn known_text(field: TextField, mode: TextMatch, value: &str) -> Expr<RecordAtom> {
    // CLI "not any text" explicitly includes missing fields as nonmatches.
    meta(MetadataAtom::Present(Field::Text(field))).and(text_atom(field, mode, value))
}
fn numeric(field: Field, range: q::Range) -> Result<Expr<RecordAtom>, q::QueryError> {
    let bound =
        |x: Option<i32>| x.map(u32::try_from).transpose().map_err(|_| q::QueryError::Invalid("negative numeric bound"));
    let (min, max) = (bound(range.from)?, bound(range.to)?);
    Ok(meta(match field {
        Field::Rating(side, kind) => MetadataAtom::Rating { side, kind, min, max },
        Field::ReportedCount(unit) => MetadataAtom::ReportedCount { unit, min, max },
        _ => return Err(q::QueryError::Invalid("numeric field")),
    }))
}
impl Criteria {
    fn compile(self, material: Option<MaterialArgs>) -> Result<q::Query, q::QueryError> {
        if self.wins_only && self.white.blank() {
            return Err(q::QueryError::Invalid("wins only needs a White player"));
        }
        let mut terms = Vec::new();
        let scope = if self.text_records {
            if self.eligibility != Eligibility::Games
                || !self.white.blank()
                || !self.black.blank()
                || self.ignore_colours
                || self.wins_only
                || self.tournament.is_some()
                || self.annotator.is_some()
                || self.eco.is_some()
                || self.moves.is_some()
                || self.elo.is_some()
                || self.elo_difference.is_some()
                || !self.results.is_empty()
                || !self.endings.is_empty()
                || self.any_text.is_some()
                || self.time_control.is_some()
                || self.position.is_some()
                || material.is_some()
                || !self.annotations.is_empty()
            {
                return Err(q::QueryError::Invalid("guiding-text CLI search supports date only"));
            }
            Eligibility::GuidingTexts
        } else {
            self.eligibility
        };
        if !self.white.blank() || !self.black.blank() {
            let side = |swap| {
                let mut e =
                    self.white.expression(swap, self.names_match).and(self.black.expression(!swap, self.names_match));
                if self.wins_only {
                    e = e.and(meta(MetadataAtom::Score(if swap { Score::BlackWin } else { Score::WhiteWin })));
                }
                e
            };
            let direct = side(false);
            terms.push(if self.ignore_colours { direct.or(side(true)) } else { direct });
        }
        if let Some(t) = self.tournament {
            terms.push(text_atom(TextField::Event, self.texts_match, &t).or(text_atom(
                TextField::Site,
                self.texts_match,
                &t,
            )));
        }
        if let Some(t) = self.annotator {
            terms.push(text_atom(TextField::Annotator, self.texts_match, &t));
        }
        if self.date.from.is_some() || self.date.to.is_some() {
            terms.push(meta(MetadataAtom::Date(self.date)));
        }
        if let Some(r) = self.eco {
            terms.push(meta(MetadataAtom::EcoRange(r)));
        }
        if let Some(r) = self.moves {
            terms.push(numeric(Field::ReportedCount(q::CountUnit::FullMoves), r)?);
        }
        if let Some(elo) = self.elo {
            let w = numeric(Field::Rating(q::PlayerSide::White, q::RatingKind::ELO), elo.range)?;
            let b = numeric(Field::Rating(q::PlayerSide::Black, q::RatingKind::ELO), elo.range)?;
            terms.push(match elo.mode {
                EloMode::One => w.or(b),
                EloMode::Both => w.and(b),
                EloMode::Average => meta(MetadataAtom::RatingPair { relation: RatingRelation::Mean, range: elo.range }),
            });
        }
        if let Some(d) = self.elo_difference {
            let range = match d {
                EloDifference::AtMost(v) => q::Range::at_most(v),
                EloDifference::AtLeast(v) => q::Range::at_least(v),
            };
            terms.push(meta(MetadataAtom::RatingPair { relation: RatingRelation::AbsoluteDifference, range }));
        }
        if !self.results.is_empty() {
            terms.push(Expr::Any(self.results.into_iter().map(|r| meta(MetadataAtom::Score(r))).collect()));
        }
        if !self.endings.is_empty() {
            terms.push(Expr::Any(self.endings.into_iter().map(|e| Expr::atom(RecordAtom::Terminal(e))).collect()));
        }
        if let Some(t) = self.any_text {
            let e = Expr::Any(
                [
                    TextField::White,
                    TextField::Black,
                    TextField::Event,
                    TextField::Site,
                    TextField::Annotator,
                    TextField::Source,
                ]
                .into_iter()
                .map(|f| known_text(f, self.texts_match, &t.text))
                .collect(),
            );
            terms.push(if t.negate { e.negate() } else { e });
        }
        if let Some(t) = self.time_control {
            terms.push(meta(MetadataAtom::TimeControl(t)));
        }
        if let Some(p) = self.position {
            if p.sacrifice {
                return Err(q::QueryError::Unsupported("unqualified sacrifice semantics"));
            }
            let mut fragment = q::FragmentCondition::new(p.look_for);
            fragment.alternatives = p.or;
            fragment.exclude = p.exclude;
            fragment.mirror_horizontal = p.mirror_horizontal;
            fragment.mirror_vertical = p.mirror_vertical;
            let window = q::Window::new(
                p.first,
                p.last,
                p.length,
                p.numbering,
                if p.include_variations { q::VariationScope::AllVariations } else { q::VariationScope::Mainline },
            )?;
            terms.push(Expr::atom(RecordAtom::Exists(q::PositionSearch::new(
                Expr::atom(q::BoardAtom::Fragment(fragment)),
                window,
            )?)));
        }
        if let Some(m) = material {
            let window = q::Window::new(1, m.last, m.length, m.numbering, q::VariationScope::Mainline)?;
            terms.push(Expr::atom(RecordAtom::Exists(q::PositionSearch::new(
                Expr::atom(q::BoardAtom::Material(m.condition)),
                window,
            )?)));
        }
        if !self.annotations.is_empty() {
            terms.push(self.annotations.compile()?);
        }
        let q = q::Query::new(all(terms)).with_eligibility(scope);
        q.validate()?;
        Ok(q)
    }
}

/// The query's "Position" page, created with the dialog's defaults.
fn position(query: &mut Criteria) -> &mut PositionArgs {
    query.position.get_or_insert_with(PositionArgs::default)
}

/// The query's "Material" page, created with the dialog's defaults.
fn material(page: &mut Option<MaterialArgs>) -> &mut MaterialArgs {
    page.get_or_insert_with(MaterialArgs::default)
}

/// Ticks the comma-separated right-column boxes of the "Material" page.
fn material_flags(text: &str, m: &mut cbvault::query::MaterialCondition) -> Result<(), String> {
    for flag in text.split(',').map(str::trim).filter(|f| !f.is_empty()) {
        let slot = match flag {
            "ignore-colours" => &mut m.ignore_colours,
            "difference" => &mut m.difference,
            "total" => &mut m.total,
            "tablebases" => &mut m.tablebases,
            "opposite-bishops" => &mut m.opposite_bishops,
            "even-bishops" => &mut m.even_bishops,
            "good-bishop" => &mut m.good_bishop,
            "bad-bishop" => &mut m.bad_bishop,
            "blocked" => &mut m.blocked,
            "not-blocked" => &mut m.not_blocked,
            "symmetric" => &mut m.symmetric,
            "not-symmetric" => &mut m.not_symmetric,
            "both-wings" => &mut m.both_wings,
            "one-wing" => &mut m.one_wing,
            other => return Err(format!("unknown --material-flags {other:?}")),
        };
        *slot = true;
    }
    Ok(())
}

/// Runs `cbvault search`.
pub(crate) fn run(mut args: impl Iterator<Item = String>) -> Result<bool, Box<dyn std::error::Error>> {
    let mut db_path: Option<String> = None;
    let mut query = Criteria::default();
    let mut material_page = None;
    let mut numbering: Option<MoveNumbering> = None;
    let mut first = 1u32;
    let mut last = 0u32;
    let mut threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut limit = 50usize;
    let mut pgn: Option<String> = None;
    let mut profile = cbvault::pgn::PgnExportProfile::ChessBase;
    let mut strict_canonical = false;
    let mut json = false;
    let mut ids_only = false;
    let mut read_mode = ReadMode::from_environment();
    let mut elo_mode = None;

    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} requires a value"));
        match arg.as_str() {
            "--white" => query.white = PlayerPattern::parse(&value("--white")?),
            "--black" => query.black = PlayerPattern::parse(&value("--black")?),
            "--ignore-colours" | "--ignore-colors" => query.ignore_colours = true,
            "--wins-only" => query.wins_only = true,
            "--names" => query.names_match = text_match(&value("--names")?)?,
            "--texts" => query.texts_match = text_match(&value("--texts")?)?,
            "--tournament" => query.tournament = Some(value("--tournament")?),
            "--annotator" => query.annotator = Some(value("--annotator")?),
            "--any-text" => {
                let negate = query.any_text.as_ref().is_some_and(|a| a.negate);
                query.any_text = Some(AnyText { text: value("--any-text")?, negate });
            }
            "--not" => match &mut query.any_text {
                Some(any) => any.negate = true,
                None => query.any_text = Some(AnyText { text: String::new(), negate: true }),
            },
            "--year" => query.date = value("--year")?.parse()?,
            "--eco" => query.eco = Some(value("--eco")?.parse()?),
            "--moves" => query.moves = Some(parse_range(&value("--moves")?)?),
            "--elo" => query.elo = Some(EloQuery { range: parse_range(&value("--elo")?)?, mode: EloMode::One }),
            "--elo-mode" => {
                elo_mode = Some(match value("--elo-mode")?.as_str() {
                    "one" => EloMode::One,
                    "both" => EloMode::Both,
                    "avg" | "average" => EloMode::Average,
                    other => return Err(format!("unknown --elo-mode {other:?}").into()),
                });
            }
            "--elo-diff-max" | "--elo-diff-min" => {
                if query.elo_difference.is_some() {
                    return Err("only one Elo difference bound is supported".into());
                }
                let bound = value(&arg)?.parse()?;
                query.elo_difference = Some(if arg == "--elo-diff-max" {
                    EloDifference::AtMost(bound)
                } else {
                    EloDifference::AtLeast(bound)
                });
            }
            "--result" => results(&value("--result")?, &mut query)?,
            "--text" => query.text_records = true,
            "--records" => {
                query.eligibility = match value("--records")?.as_str() {
                    "games" => Eligibility::Games,
                    "analysis" => Eligibility::Analysis,
                    "all" => Eligibility::GamesAndAnalysis,
                    other => return Err(format!("unknown --records {other:?}: use games, analysis or all").into()),
                };
            }
            "--time-control" => {
                query.time_control = Some(match value("--time-control")?.as_str() {
                    "classical" => TimeControl::Classical,
                    "rapid" => TimeControl::Rapid,
                    "blitz" => TimeControl::Blitz,
                    "correspondence" => TimeControl::Correspondence,
                    other => return Err(format!("unknown --time-control {other:?}").into()),
                })
            }
            "--look-for" => position(&mut query).look_for = parse_fragment(&value("--look-for")?)?,
            "--or" => position(&mut query).or = parse_fragment(&value("--or")?)?,
            "--exclude" => position(&mut query).exclude = parse_fragment(&value("--exclude")?)?,
            "--mirror" => {
                let axes = value("--mirror")?;
                if axes.is_empty() || !axes.chars().all(|c| c == 'h' || c == 'v') {
                    return Err(format!("unknown --mirror {axes:?}: use h, v or hv").into());
                }
                let p = position(&mut query);
                p.mirror_horizontal |= axes.contains('h');
                p.mirror_vertical |= axes.contains('v');
            }
            "--first-move" => position(&mut query).first = value("--first-move")?.parse()?,
            "--length" => position(&mut query).length = value("--length")?.parse()?,
            "--last-move" => position(&mut query).last = value("--last-move")?.parse()?,
            "--move-numbering" => {
                numbering = Some(match value("--move-numbering")?.as_str() {
                    "fen" => MoveNumbering::Fen,
                    "relative" => MoveNumbering::Relative,
                    other => return Err(format!("unknown --move-numbering {other:?}: use fen or relative").into()),
                });
            }
            "--white-material" => {
                let flags = material(&mut material_page).condition.white.pawn_flags;
                material(&mut material_page).condition.white = parse_material_side(&value("--white-material")?)?;
                material(&mut material_page).condition.white.pawn_flags = flags;
            }
            "--black-material" => {
                let flags = material(&mut material_page).condition.black.pawn_flags;
                material(&mut material_page).condition.black = parse_material_side(&value("--black-material")?)?;
                material(&mut material_page).condition.black.pawn_flags = flags;
            }
            "--white-pawns" => {
                material(&mut material_page).condition.white.pawn_flags = parse_pawn_flags(&value("--white-pawns")?)?
            }
            "--black-pawns" => {
                material(&mut material_page).condition.black.pawn_flags = parse_pawn_flags(&value("--black-pawns")?)?
            }
            "--material-flags" => {
                material_flags(&value("--material-flags")?, &mut material(&mut material_page).condition)?
            }
            "--material-length" => material(&mut material_page).length = value("--material-length")?.parse()?,
            "--material-last" => material(&mut material_page).last = value("--material-last")?.parse()?,
            "--material-from-fen" => {
                let fen = value("--material-from-fen")?;
                let board = gigachess::fen::parse_fen(&fen).map_err(|e| format!("bad FEN: {}", e.0))?;
                let from = cbvault::query::MaterialCondition::from_board(&board);
                let m = material(&mut material_page);
                m.condition.white =
                    cbvault::query::SideMaterial { pawn_flags: m.condition.white.pawn_flags, ..from.white };
                m.condition.black =
                    cbvault::query::SideMaterial { pawn_flags: m.condition.black.pawn_flags, ..from.black };
            }
            "--annotation-text" => query.annotations.add_text(value("--annotation-text")?)?,
            "--whole-word" => query.annotations.whole_word(),
            "--symbols" => query.annotations.symbols(&value("--symbols")?)?,
            "--annotations" => query.annotations.boxes(&value("--annotations")?)?,
            "--include-variations" => position(&mut query).include_variations = true,
            "--sacrifice" => position(&mut query).sacrifice = true,
            "--from" => first = value("--from")?.parse()?,
            "--to" => last = value("--to")?.parse()?,
            "--threads" => threads = value("--threads")?.parse()?,
            "--limit" => limit = value("--limit")?.parse()?,
            "--pgn" => pgn = Some(value("--pgn")?),
            "--profile" => profile = cbvault::pgn::PgnExportProfile::parse(&value("--profile")?)?,
            "--strict-canonical" => strict_canonical = true,
            "--json" => json = true,
            "--ids-only" => ids_only = true,
            "--no-mmap" => read_mode = ReadMode::Positioned,
            other if other.starts_with('-') => return Err(format!("unknown option {other:?}\n\n{USAGE}").into()),
            other if db_path.is_none() => db_path = Some(other.to_owned()),
            _ => return Err(USAGE.into()),
        }
    }
    if let Some(numbering) = numbering {
        if let Some(p) = &mut query.position {
            p.numbering = numbering;
        }
        if let Some(m) = &mut material_page {
            m.numbering = numbering;
        }
    }
    if let Some(mode) = elo_mode {
        query.elo.as_mut().ok_or("--elo-mode requires --elo")?.mode = mode;
    }
    if last != 0 && first > last {
        return Err("--from must not exceed --to".into());
    }
    if query.any_text.as_ref().is_some_and(|a| a.text.trim().is_empty()) {
        return Err("--not needs --any-text".into());
    }

    if ids_only && pgn.is_some() {
        return Err("--ids-only cannot be combined with --pgn".into());
    }
    let db = Database::open_with_mode(db_path.ok_or(USAGE)?, read_mode)?;
    let t0 = Instant::now();
    let query = query.compile(material_page)?;
    let context = cbvault::bridge::SearchContext::new(threads)?;
    let session = NativeQuerySession::new(&db)?;
    let retain = (pgn.is_none() && limit != 0).then_some(limit);
    let (ids, diagnostics) =
        session.search_range_u32(&query, &context, first, last, retain, q::Cancellation::default())?;
    let count = diagnostics.matches;
    let last = if last == 0 { db.records() } else { last.min(db.records()) };
    let records = if first.max(1) <= last { u64::from(last - first.max(1) + 1) } else { 0 };
    let replayed = diagnostics.replayed_records;
    let seconds = t0.elapsed().as_secs_f64();

    let mut export_ok = true;
    let export_cfg = cbvault::pgn::PgnExportConfig { profile, gui_tags: false, strict_canonical };
    export_cfg.validate()?;
    let mut export_json_suffix = String::new();
    if let Some(path) = &pgn {
        // Never truncate an existing file, including a database member or symlink.
        let mut out = std::io::BufWriter::new(std::fs::OpenOptions::new().write(true).create_new(true).open(path)?);
        let mut buf = GameBuf::new();
        let mut loss_total = cbvault::pgn::CanonicalLossReport::default();
        let export_attempted = ids.len() as u64;
        let mut export_written = 0u64;
        let mut export_failed = 0u64;
        for &id in &ids {
            match db.game_pgn_with_profile_report(id, &mut buf, true, export_cfg) {
                Ok((text, loss)) => {
                    if profile == cbvault::pgn::PgnExportProfile::Canonical && export_written > 0 {
                        out.write_all(b"\n")?;
                    }
                    out.write_all(text.as_bytes())?;
                    if profile == cbvault::pgn::PgnExportProfile::ChessBase {
                        out.write_all(b"\n")?;
                    }
                    export_written += 1;
                    loss_total.merge(loss);
                }
                Err(e) => {
                    export_ok = false;
                    export_failed += 1;
                    eprintln!("game {id}: {e}");
                }
            }
        }
        out.flush()?;
        let export_complete = export_failed == 0 && export_written == export_attempted;
        if profile == cbvault::pgn::PgnExportProfile::Canonical {
            if !json && !loss_total.is_lossless() {
                eprintln!(
                    "canonical annotation omissions: {} games affected, {} ChessBase-only non-PGN items omitted, {} unresolved attachments (use --strict-canonical to reject)",
                    loss_total.affected_games, loss_total.unrepresented_items, loss_total.unresolved_attachments
                );
            }
            export_json_suffix = format!(
                ",\"export\":{{\"profile\":\"canonical\",\"strict_canonical\":{strict_canonical},\"attempted\":{export_attempted},\"written\":{export_written},\"failed\":{export_failed},\"complete\":{export_complete},\"canonical_loss\":{{\"affected_games\":{},\"unrepresented_items\":{},\"unresolved_attachments\":{}}}}}",
                loss_total.affected_games, loss_total.unrepresented_items, loss_total.unresolved_attachments
            );
        } else {
            export_json_suffix = format!(
                ",\"export\":{{\"profile\":\"chessbase\",\"attempted\":{export_attempted},\"written\":{export_written},\"failed\":{export_failed},\"complete\":{export_complete}}}"
            );
        }
    }

    let shown = if limit == 0 { ids.len() } else { limit.min(ids.len()) };
    if ids_only {
        let stats = format!(
            "{{\"matches\":{count},\"records\":{},\"replayed\":{},\"failed\":0,\"complete\":true,\"seconds\":{seconds:.6}}}",
            records, replayed
        );
        let mut out = std::io::BufWriter::new(std::io::stdout().lock());
        if json {
            write!(out, "{}{export_json_suffix},\"ids\":[", &stats[..stats.len() - 1])?;
            for (i, id) in ids[..shown].iter().enumerate() {
                if i != 0 {
                    write!(out, ",")?;
                }
                write!(out, "{id}")?;
            }
            writeln!(out, "]}}")?;
        } else {
            for id in &ids[..shown] {
                writeln!(out, "{id}")?;
            }
            eprintln!("{stats}");
        }
        out.flush()?;
        return Ok(export_ok);
    }
    let rows: Vec<Row> = ids[..shown]
        .iter()
        .map(|&id| -> Result<Row, Box<dyn std::error::Error>> { Ok(row(&db, id)?) })
        .collect::<Result<_, _>>()?;
    if json {
        let items: Vec<String> = rows.iter().map(Row::json).collect();
        println!(
            "{{\"matches\":{},\"records\":{},\"replayed\":{},\"failed\":0,\"complete\":true,\"seconds\":{seconds:.3}{export_json_suffix},\"games\":[{}]}}",
            count,
            records,
            replayed,
            items.join(",")
        );
    } else {
        for r in &rows {
            println!("{}\t{}\t{}\t{}\t{}\t{}", r.id, r.white, r.black, r.result, r.date, r.event);
        }
        eprintln!(
            "{} matches in {} records ({:.3} s){}",
            count,
            records,
            seconds,
            if replayed > 0 { format!(", {} replayed", replayed) } else { String::new() },
        );
        if (shown as u64) < count {
            eprintln!("(listed the first {shown}; --limit 0 lists all)");
        }
    }
    Ok(export_ok)
}

/// The boxes of `--result`, comma-separated.
fn results(text: &str, query: &mut Criteria) -> Result<(), String> {
    for item in text.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        match item {
            "1-0" => query.results.push(Score::WhiteWin),
            "0-1" => query.results.push(Score::BlackWin),
            "1/2" | "½" | "draw" | "1/2-1/2" => query.results.push(Score::Draw),
            "0-0" => query.results.push(Score::BothLost),
            "mate" => query.endings.push(cbvault::query::Ending::Mate),
            "stalemate" => query.endings.push(cbvault::query::Ending::Stalemate),
            "check" => query.endings.push(cbvault::query::Ending::Check),
            other => return Err(format!("unknown result {other:?}")),
        }
    }
    Ok(())
}

fn text_match(text: &str) -> Result<TextMatch, String> {
    match text {
        "prefix" => Ok(TextMatch::Prefix),
        "contains" => Ok(TextMatch::Contains),
        "exact" => Ok(TextMatch::Exact),
        other => Err(format!("unknown match mode {other:?}")),
    }
}

/// One listed match.
struct Row {
    id: u32,
    white: String,
    black: String,
    result: &'static str,
    date: String,
    event: String,
    kind: &'static str,
}

impl Row {
    fn json(&self) -> String {
        format!(
            "{{\"id\":{},\"white\":{},\"black\":{},\"result\":{},\"date\":{},\"event\":{},\"kind\":{}}}",
            self.id,
            json_str(&self.white),
            json_str(&self.black),
            json_str(self.result),
            json_str(&self.date),
            json_str(&self.event),
            json_str(self.kind)
        )
    }
}

/// Resolve only header and entity fields: listing does not open move files.
fn row(db: &Database, id: u32) -> cbvault::bridge::Result<Row> {
    let header = db.header_ref(id)?;
    let source = db.entity_source();
    let name = |entity, id| -> cbvault::bridge::Result<String> {
        if id < 0 {
            return Ok(String::new());
        }
        let value = source.name(entity, id)?;
        let mut out = String::new();
        value.push_text(&mut out);
        Ok(out)
    };
    let kind = match header.kind() {
        cbvault_format::game::RecordKind::Text => "text",
        cbvault_format::game::RecordKind::Analysis => "analysis",
        _ => "game",
    };
    let playable = kind != "text";
    Ok(Row {
        id,
        white: if playable { name(Entity::Player, header.white())? } else { String::new() },
        black: if playable { name(Entity::Player, header.black())? } else { String::new() },
        result: if playable { header.result().pgn() } else { "*" },
        date: header.played_date().pgn(),
        event: if playable && header.tournament() >= 0 {
            source.name(Entity::Tournament, header.tournament())?.last_text().into_owned()
        } else {
            String::new()
        },
        kind,
    })
}
