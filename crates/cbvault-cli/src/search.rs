//! `cbvault search <db> [options]`: the "Game data" and "Position" pages of
//! ChessBase's search dialog, as options. A thin shell over [`cbvault::query`]: it reads the
//! options into a [`GameDataQuery`], runs it, and prints the count, the first
//! matches, or their PGN.

use std::io::Write;
use std::time::Instant;

use cbvault::bridge::{Database, Entity, GameBuf, ReadMode};
use cbvault::query::{
    AnyText, EloDifference, EloMode, EloQuery, GameDataQuery, PlayerName, PositionQuery, PositionWindow, SearchOptions,
    TextMatch, TextsMatch, TimeControl, parse_fragment, parse_range,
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
  --time-control classical|rapid|blitz|correspondence

position (the \"Position\" page; replays the main line of the games kept above):
  --look-for BOARD   --or BOARD   --exclude BOARD
      BOARD is men and squares: KQRBNP White, kqrbnp Black, X/x any white/black man,
      e.g. \"Kg1 Rf1 Pf2g2h2 bh7\"; Or/Exclude may name a square more than once
  --mirror h|v|hv     also look for the fragment reflected top-bottom with the
                      colours swapped (h) or left-right (v)
  --first-move N   --length N   --last-move N   (defaults 1, 1, 40, as in ChessBase;
                      Length counts consecutive positions, i.e. plies;
                      as in ChessBase, the window runs from the start through
                      move max(Last, First+1), plus White's next move)
  --position-window chessbase|strict   strict counts only First through Last

The count and timings go to stderr; the matches (or --json) to stdout. --limit
caps the listed matches (default 50, 0 = all); --pgn writes every match as PGN.
--ids-only omits metadata; text output is one ID per line with JSON statistics on stderr.";

/// The query's "Position" page, created with the dialog's defaults.
fn position(query: &mut GameDataQuery) -> &mut PositionQuery {
    query.position.get_or_insert_with(PositionQuery::default)
}

/// Runs `cbvault search`.
pub(crate) fn run(mut args: impl Iterator<Item = String>) -> Result<bool, Box<dyn std::error::Error>> {
    let mut db_path: Option<String> = None;
    let mut query = GameDataQuery::default();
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
            "--position-window" => {
                position(&mut query).window = match value("--position-window")?.as_str() {
                    "chessbase" => PositionWindow::ChessBaseCompatible,
                    "strict" => PositionWindow::Strict,
                    other => return Err(format!("unknown --position-window {other:?}").into()),
                };
            }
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
        let pages = cbvault::query::QueryPlan::new(&db, &query)?.prepare_pages(&context, options)?;
        let mut found = pages.stats().clone();
        found.ids = pages.page(0, limit)?;
        (found, pages.count())
    } else {
        let found = cbvault::query::search_with(&db, &query, options)?;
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
    let kind = if header.kind() == cbvault_format::game::RecordKind::Text { "text" } else { "game" };
    Ok(Row {
        id,
        white: if kind == "game" { name(Entity::Player, header.white())? } else { String::new() },
        black: if kind == "game" { name(Entity::Player, header.black())? } else { String::new() },
        result: if kind == "game" { header.result().pgn() } else { "*" },
        date: header.played_date().pgn(),
        event: if kind == "game" {
            source.name(Entity::Tournament, header.tournament())?.last_text().into_owned()
        } else {
            String::new()
        },
        kind,
    })
}
