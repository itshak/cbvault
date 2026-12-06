//! `cbvault search <db> [options]`: the "Game data", "Position" and "Material" pages of
//! ChessBase's search dialog, as options. A thin shell over [`cbvault::query`]: it reads the
//! options into a [`GameDataQuery`], runs it, and prints the count, the first
//! matches, or their PGN.

use std::io::Write;
use std::time::Instant;

use cbvault::bridge::{Database, Entity, GameBuf, ReadMode};
use cbvault::query::{
    AnyText, EloDifference, EloMode, EloQuery, GameDataQuery, MaterialPage, MoveNumbering, PlayerName, PositionQuery,
    RecordScope, SearchOptions, TextMatch, TextsMatch, TimeControl, parse_fragment, parse_material_side,
    parse_pawn_flags, parse_range,
};

use crate::json_str;

pub(crate) const USAGE: &str = "usage:
  cbvault search <db> [criteria] [--from ID] [--to ID] [--threads N] [--limit N] [--pgn OUT] [--json] [--ids-only] [--no-mmap]

criteria (the \"Game data\" page of ChessBase's search dialog; all must hold):
  --white \"Last, First\"   --black \"Last, First\"   --ignore-colours   --wins-only
  --names prefix|contains|exact        how player names match (default prefix)
  --tournament TEXT   --annotator TEXT   --any-text TEXT [--not]
  --texts prefix|contains|exact        how those three match (default contains)
  --year 2020-2026.11   --eco A00-E99/99   --moves 0-22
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

/// The query's "Position" page, created with the dialog's defaults.
fn position(query: &mut GameDataQuery) -> &mut PositionQuery {
    query.position.get_or_insert_with(PositionQuery::default)
}

/// The query's "Material" page, created with the dialog's defaults.
fn material(page: &mut Option<MaterialPage>) -> &mut MaterialPage {
    page.get_or_insert_with(MaterialPage::default)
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
    let mut query = GameDataQuery::default();
    let mut material_page = None;
    let mut numbering: Option<MoveNumbering> = None;
    let mut options = SearchOptions {
        threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
        ..SearchOptions::default()
    };
    let mut limit = 50usize;
    let mut pgn: Option<String> = None;
    let mut json = false;
    let mut ids_only = false;
    let mut read_mode = ReadMode::from_environment();
    let mut elo_mode = None;

    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} requires a value"));
        match arg.as_str() {
            "--white" => query.white = PlayerName::parse(&value("--white")?),
            "--black" => query.black = PlayerName::parse(&value("--black")?),
            "--ignore-colours" | "--ignore-colors" => query.ignore_colours = true,
            "--wins-only" => query.wins_only = true,
            "--names" => query.names_match = text_match(&value("--names")?)?,
            "--texts" => query.texts_match = TextsMatch(text_match(&value("--texts")?)?),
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
                query.record_scope = match value("--records")?.as_str() {
                    "games" => RecordScope::Games,
                    "analysis" => RecordScope::Analysis,
                    "all" => RecordScope::GamesAndAnalysis,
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
            "--include-variations" => position(&mut query).include_variations = true,
            "--sacrifice" => position(&mut query).sacrifice = true,
            "--from" => options.first = value("--from")?.parse()?,
            "--to" => options.last = value("--to")?.parse()?,
            "--threads" => options.threads = value("--threads")?.parse()?,
            "--limit" => limit = value("--limit")?.parse()?,
            "--pgn" => pgn = Some(value("--pgn")?),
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
    if options.last != 0 && options.first > options.last {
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
    let (found, count) = if pgn.is_none() && limit != 0 {
        let context = cbvault::bridge::SearchContext::new(options.threads)?;
        let plan = match &material_page {
            Some(m) => cbvault::query::QueryPlan::new_with_material(&db, &query, m)?,
            None => cbvault::query::QueryPlan::new(&db, &query)?,
        };
        let pages = plan.prepare_pages(&context, options)?;
        let mut found = pages.stats().clone();
        found.ids = pages.page(0, limit)?;
        (found, pages.count())
    } else {
        let found = if let Some(m) = &material_page {
            let context = cbvault::bridge::SearchContext::new(options.threads)?;
            cbvault::query::QueryPlan::new_with_material(&db, &query, m)?.execute(&context, options)?
        } else {
            cbvault::query::search_with(&db, &query, options)?
        };
        let count = found.ids.len() as u64;
        (found, count)
    };
    let seconds = t0.elapsed().as_secs_f64();

    let mut export_ok = true;
    if let Some(path) = &pgn {
        // Never truncate an existing file, including a database member or symlink.
        let mut out = std::io::BufWriter::new(std::fs::OpenOptions::new().write(true).create_new(true).open(path)?);
        let mut buf = GameBuf::new();
        for &id in &found.ids {
            match db.game_pgn_with(id, &mut buf, true) {
                Ok(text) => {
                    out.write_all(text.as_bytes())?;
                    out.write_all(b"\n")?;
                }
                Err(e) => {
                    export_ok = false;
                    eprintln!("game {id}: {e}");
                }
            }
        }
        out.flush()?;
    }

    let shown = if limit == 0 { found.ids.len() } else { limit.min(found.ids.len()) };
    if ids_only {
        let stats = format!(
            "{{\"matches\":{count},\"records\":{},\"replayed\":{},\"failed\":{},\"complete\":{},\"seconds\":{seconds:.6}}}",
            found.records, found.replayed, found.failed, found.complete
        );
        let mut out = std::io::BufWriter::new(std::io::stdout().lock());
        if json {
            write!(out, "{},\"ids\":[", &stats[..stats.len() - 1])?;
            for (i, id) in found.ids[..shown].iter().enumerate() {
                if i != 0 {
                    write!(out, ",")?;
                }
                write!(out, "{id}")?;
            }
            writeln!(out, "]}}")?;
        } else {
            for id in &found.ids[..shown] {
                writeln!(out, "{id}")?;
            }
            eprintln!("{stats}");
        }
        out.flush()?;
        return Ok(found.complete);
    }
    let rows: Vec<Row> = found.ids[..shown].iter().map(|&id| row(&db, id)).collect::<Result<_, _>>()?;
    if json {
        let items: Vec<String> = rows.iter().map(Row::json).collect();
        println!(
            "{{\"matches\":{},\"records\":{},\"replayed\":{},\"failed\":{},\"complete\":{},\"seconds\":{seconds:.3},\"games\":[{}]}}",
            count,
            found.records,
            found.replayed,
            found.failed,
            found.complete,
            items.join(",")
        );
    } else {
        for r in &rows {
            println!("{}\t{}\t{}\t{}\t{}\t{}", r.id, r.white, r.black, r.result, r.date, r.event);
        }
        eprintln!(
            "{} matches in {} records ({:.3} s){}{}",
            count,
            found.records,
            seconds,
            if found.replayed > 0 { format!(", {} replayed", found.replayed) } else { String::new() },
            if found.failed > 0 { format!(", {} unreadable", found.failed) } else { String::new() },
        );
        if (shown as u64) < count {
            eprintln!("(listed the first {shown}; --limit 0 lists all)");
        }
    }
    Ok(found.complete && export_ok)
}

/// The boxes of `--result`, comma-separated.
fn results(text: &str, query: &mut GameDataQuery) -> Result<(), String> {
    for item in text.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        match item {
            "1-0" => query.results.white_wins = true,
            "0-1" => query.results.black_wins = true,
            "1/2" | "½" | "draw" | "1/2-1/2" => query.results.draw = true,
            "0-0" => query.results.both_lost = true,
            "mate" => query.endings.mate = true,
            "stalemate" => query.endings.stalemate = true,
            "check" => query.endings.check = true,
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
