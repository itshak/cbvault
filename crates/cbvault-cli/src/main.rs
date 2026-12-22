//! The `cbvault` command line: a thin shell over the `cbvault` façade.
//!
//! Workflows:
//! `info`, `verify`, `pgn`, `games`, `archive`, `book` and `search`, with stable `--json` output.

mod annotations;
mod book;
mod search;

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use cbvault::replay::verify_parallel;
use cbvault_format::archive::{Archive, Member};
use cbvault_format::cbh::{Entities, Headers};

/// Applies the `--no-mmap` / `--no-wide` test switches by setting the env vars
/// the library checks (`CBVAULT_NO_MMAP`, `CBVAULT_NO_WIDE`). Env wins when both
/// are set: a flag can only disable more, never re-enable.
#[allow(unsafe_code)] // `set_var` is the only way to forward CLI flags to the library's env switches.
fn apply_mem_flags(no_mmap: bool, no_wide: bool) {
    // SAFETY: called before any database file is opened, on the single main
    // thread; no other thread reads these vars yet.
    if no_mmap {
        unsafe { std::env::set_var("CBVAULT_NO_MMAP", "1") };
    }
    if no_wide {
        unsafe { std::env::set_var("CBVAULT_NO_WIDE", "1") };
    }
}

const USAGE: &str = "usage:
  cbvault info   <db> [--games N] [--json]
  cbvault verify <db> [--threads N] [--batch-size N] [--limit-failures N] [--json] [--no-mmap] [--no-wide]
  cbvault pgn    <db> [out] [--profile chessbase|canonical] [--strict-canonical] [--from ID] [--to ID] [--gui-tags] [--threads N] [--batch-size N] [--json] [--no-mmap] [--no-wide]
  cbvault meta   <db> <id> [--json] [--no-mmap] [--no-wide]
  cbvault text   <db> <id> [--json] [--no-mmap] [--no-wide]
  cbvault archive list <archive> [--json] [--password P]
  cbvault archive extract <archive> <dir> [--only NAME] [--threads N] [--json] [--password P]
  cbvault book info   <book> [--json]
  cbvault book probe  <book> [--fen FEN] [--moves M...] [--json]
  cbvault book verify <book> [--children] [--native] [--bitmap] [--native-only] [--allow-overflow] [--json]
  cbvault search <db> [criteria] [--json]   (cbvault search --help for the criteria)

The PGN goes to `out`, or to stdout when no path is given, so it can be piped.
The export report always goes to stderr, so stdout stays pure PGN.

<book> is a ChessBase opening book: the .ctg file or its base name. Opening one
scans the .ctg once to build an index in memory (about 8 bytes per position).
--moves takes SAN (e4 Nf3) or UCI (e2e4) moves played from the start or from --fen.

<db> is a ChessBase database base path (e.g. 'Mega Database 2025/Mega Database 2025' or 'Mega.cbh').
--threads sets the number of worker threads. The default is 4: past two workers the
archive decode is memory-bandwidth-bound, and past four the write is, so more
threads do not help (1 = sequential).";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let cmd = match args.next() {
        Some(c) => c,
        None => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    let result = match cmd.as_str() {
        "info" => run_info(args),
        "verify" => run_verify(args),
        "pgn" => run_pgn(args),
        "meta" => run_meta(args),
        "text" => run_text(args),
        "archive" => run_archive(args),
        "book" => book::run(args),
        "search" => {
            let args: Vec<String> = args.collect();
            if args.iter().any(|a| a == "--help" || a == "-h") {
                // `search --help` stays byte-identical to the 0.6 contract; the
                // "Annotations" page has its own topic: `search --help annotations`.
                if matches!(args.as_slice(), [flag, topic] if (flag == "--help" || flag == "-h") && topic == "annotations")
                {
                    println!("{}", annotations::USAGE);
                } else {
                    println!("{}", search::USAGE);
                }
                return ExitCode::SUCCESS;
            }
            search::run(args.into_iter())
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run_info(mut args: impl Iterator<Item = String>) -> Result<bool, Box<dyn std::error::Error>> {
    let mut db_path: Option<String> = None;
    let mut json = false;

    for arg in args.by_ref() {
        match arg.as_str() {
            "--json" => json = true,
            other if !other.starts_with('-') && db_path.is_none() => db_path = Some(other.to_string()),
            _ => return Err(USAGE.into()),
        }
    }

    let db_path = db_path.ok_or(USAGE)?;
    let generation = cbvault::bridge::generation_of(Path::new(&db_path));
    let base = cbvault::stem_of(Path::new(&db_path));
    if generation == cbvault::bridge::Generation::Unknown
        && cbvault_format::twocbh::sibling(&base, ".cbh").exists()
        && cbvault_format::twocbh::sibling(&base, ".2cbh").exists()
    {
        return Err("both classic and 2CBH exist: pass an explicit .cbh or .2cbh path".into());
    }

    if generation == cbvault::bridge::Generation::TwoCbh {
        let headers = cbvault_format::twocbh::Headers::open(&base)?;
        let total = headers.records();
        let lid_path = cbvault_format::twocbh::sibling(&base, ".2lid");
        let entities = cbvault_format::twocbh::Entities::open(lid_path).ok();
        use cbvault_format::twocbh::entities::{GAME_TAG, PLAYER, SOURCE, TEAM, TOURNAMENT};
        let count = |typ| entities.as_ref().map_or(0, |e| e.count(typ).max(0));
        let (p, t, s, teams, tags) = (count(PLAYER), count(TOURNAMENT), count(SOURCE), count(TEAM), count(GAME_TAG));
        if json {
            println!(
                "{{\"format\":2,\"records\":{total},\"players\":{p},\"tournaments\":{t},\"sources\":{s},\"teams\":{teams},\"game_tags\":{tags}}}"
            );
        } else {
            println!("format version 2 (2CBH)");
            println!("records        {total}");
            if entities.is_some() {
                println!("players        {p} (includes annotators and authors)");
                println!("tournaments    {t}");
                println!("sources        {s}");
                println!("teams          {teams}");
                println!("game tags      {tags}");
            }
        }
        return Ok(true);
    }

    let headers = Headers::open(&base)?;
    let total = headers.records();

    let entities = Entities::open(&base).ok();
    let counts = entities.as_ref().map(|e| e.counts());
    let teams = entities.as_ref().map_or(0, |e| e.team_count());
    let has_ext = |ext: &str| cbvault_format::twocbh::sibling(&base, ext).exists();
    let (has_cbj, has_flags, has_cbl, has_cbtt) =
        (has_ext(".cbj"), has_ext(".flags"), has_ext(".cbl"), has_ext(".cbtt"));

    if json {
        let [p, t, a, s] = counts.unwrap_or([0, 0, 0, 0]);
        println!(
            "{{\"records\":{total},\"players\":{p},\"tournaments\":{t},\"annotators\":{a},\"sources\":{s},\"teams\":{teams},\"has_cbj\":{has_cbj},\"has_flags\":{has_flags},\"has_cbl\":{has_cbl},\"has_cbtt\":{has_cbtt}}}"
        );
    } else {
        println!("format version 0");
        println!("records        {total}");
        if let Some([p, t, a, s]) = counts {
            println!("players        {p}");
            println!("tournaments    {t}");
            println!("annotators     {a}");
            println!("sources        {s}");
            println!("teams          {teams}");
        }
        println!("companions     cbj={has_cbj} flags={has_flags} cbl={has_cbl} cbtt={has_cbtt}");
    }

    Ok(true)
}

fn run_verify(mut args: impl Iterator<Item = String>) -> Result<bool, Box<dyn std::error::Error>> {
    let mut db_path: Option<String> = None;
    let mut threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut batch_size = 0;
    let mut failure_limit = 50;
    let mut json = false;
    let mut no_mmap = false;
    let mut no_wide = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--threads" => {
                let v = args.next().ok_or("--threads requires a number")?;
                threads = v.parse()?;
            }
            "--batch-size" => {
                let v = args.next().ok_or("--batch-size requires a number")?;
                batch_size = v.parse()?;
            }
            "--limit-failures" => {
                let v = args.next().ok_or("--limit-failures requires a number")?;
                failure_limit = v.parse()?;
            }
            "--json" => json = true,
            "--no-mmap" => no_mmap = true,
            "--no-wide" => no_wide = true,
            other if !other.starts_with('-') && db_path.is_none() => db_path = Some(other.to_string()),
            _ => return Err(USAGE.into()),
        }
    }

    apply_mem_flags(no_mmap, no_wide);
    let db_path = db_path.ok_or(USAGE)?;
    let base = Path::new(&db_path);

    let t0 = Instant::now();
    let (stats, failures) = verify_parallel(base, threads, batch_size, failure_limit)?;
    let secs = t0.elapsed().as_secs_f64();

    let total = stats.games + stats.texts + stats.unknowns;
    let rps = total as f64 / secs;
    let pps = stats.total_plies as f64 / secs;

    if json {
        let items = failures.iter().map(|s| format!("{s:?}")).collect::<Vec<_>>().join(",");
        println!(
            concat!(
                "{{\"records\":{records},\"seconds\":{secs:.2},\"records_per_second\":{rps:.0},",
                "\"main_line_plies\":{main_plies},\"all_plies\":{total_plies},",
                "\"plies_per_second\":{pps:.0},\"games\":{games},\"guiding_texts\":{texts},",
                "\"unknown_kind\":{unknowns},\"deleted\":{deleted},\"chess960\":{chess960},",
                "\"setup_positions\":{setups},\"annotated_games\":{annotated},\"null_moves\":{nulls},",
                "\"en_passant\":{ep},\"promotion_captures\":{promo},\"failed\":{failed},",
                "\"failure_items\":[{items}]}}"
            ),
            records = total,
            secs = secs,
            rps = rps,
            main_plies = stats.main_plies,
            total_plies = stats.total_plies,
            pps = pps,
            games = stats.games,
            texts = stats.texts,
            unknowns = stats.unknowns,
            deleted = stats.deleted,
            chess960 = stats.chess960,
            setups = stats.setups,
            annotated = stats.annotated,
            nulls = stats.null_moves,
            ep = stats.en_passant,
            promo = stats.promo_captures,
            failed = stats.failures,
            items = items,
        );
    } else {
        println!("records verified   {total} in {secs:.1} s ({rps:.0} records/s)");
        println!("games              {}", stats.games);
        println!("guiding texts      {}", stats.texts);
        println!("unknown kind       {}", stats.unknowns);
        println!("deleted            {}", stats.deleted);
        println!("chess960           {}", stats.chess960);
        println!("set-up starts      {}", stats.setups);
        println!("main-line plies    {}", stats.main_plies);
        println!("all plies          {}", stats.total_plies);
        println!("null moves         {}", stats.null_moves);
        println!("en passant         {}", stats.en_passant);
        println!(
            "promotion captures {} ({} with captured != promoted piece)",
            stats.promo_captures, stats.promo_captures_distinct
        );
        println!("annotated          {}", stats.annotated);
        println!("failures           {}", stats.failures);
        for f in &failures {
            println!("  {f}");
        }
    }

    Ok(stats.failures == 0)
}

/// `cbvault pgn <db> [out]` — the database's PGN, in record order.
///
/// A thin wrapper over [`cbvault::pgn::parallel::export_range`]: it holds no logic of its own, so the CLI
/// and the library cannot disagree about what the export produces. Writing to a
/// path streams straight to the file; with no path (or `-`) the PGN goes to
/// stdout, which is what piping into another tool wants.
/// `cbvault archive list <archive> [--json]` — every member, with its sizes.
///
/// A thin wrapper over [`Archive::list`]: the sizes come from the table, not from
/// decoding, so listing a 1.7 GB archive is a table read and never touches the
/// data pool. That is worth stating, because it is the property that makes listing
/// usable on a database far larger than memory.
/// Opens an archive, with a password when one was given.
///
/// The two cases are the same call to the caller: a `.cbv` opens plainly and a
/// `.cbz` opens under its key, and the difference is entirely in the file.
fn open_archive(path: &str, password: Option<&str>) -> Result<Archive, Box<dyn std::error::Error>> {
    Ok(match password {
        Some(p) => Archive::open_with_password(path, p)?,
        None => Archive::open(path)?,
    })
}

fn run_archive_list(mut args: impl Iterator<Item = String>) -> Result<bool, Box<dyn std::error::Error>> {
    let mut path: Option<String> = None;
    let mut password: Option<String> = None;
    let mut json = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--json" => json = true,
            "--password" => password = Some(args.next().ok_or("--password requires a value")?),
            other if !other.starts_with('-') && path.is_none() => path = Some(other.to_string()),
            _ => return Err(USAGE.into()),
        }
    }
    let path = path.ok_or(USAGE)?;
    let archive = open_archive(&path, password.as_deref())?;

    if json {
        let members: Vec<String> = archive
            .list()
            .iter()
            .map(|m| {
                format!(
                    "{{\"name\":{},\"size\":{},\"packed\":{},\"offset\":{},\"decodable\":{}}}",
                    json_str(m.name()),
                    m.size(),
                    m.packed(),
                    m.offset(),
                    archive.can_decode(m).unwrap_or(false),
                )
            })
            .collect();
        println!(
            "{{\"archive\":{},\"members\":{},\"list\":[{}]}}",
            json_str(&path),
            archive.list().len(),
            members.join(",")
        );
    } else {
        let decodable = archive.list().iter().filter(|m| archive.can_decode(m).unwrap_or(false)).count();
        println!("archive        {path}");
        println!("members        {}", archive.list().len());
        println!("decodable      {decodable} (this build)");
        for m in archive.list() {
            // `?` marks a member this build cannot decode. It is marked rather
            // than hidden, so a listing never implies the archive is fully
            // readable when it is not.
            let flag = if archive.can_decode(m).unwrap_or(false) { " " } else { "?" };
            println!("{flag} {:>12} {:>12}  {}", m.size(), m.packed(), m.name());
        }
    }
    Ok(true)
}

/// Minimal JSON string escaping for the two fields that need it (a member name
/// and an error string). Written out rather than pulled in as a dependency: the
/// CLI's contract is a stable `--json` shape, not a general JSON library.
fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
/// `cbvault archive extract <archive> <dir> [--only NAME] [--threads N] [--json]`
///
/// Writes every member it decodes and **refuses the rest**, rather than writing
/// bytes it did not decode: a database that is silently three-fifths present is
/// worse than one that is visibly short. All four of the container's block
/// modes are decoded, so on the reference archive this writes **all 3,871
/// members** — every byte of the archive.
///
/// With `--only`, or with one thread, the members are handled one at a time so
/// that a failure names every member it affected; otherwise the fast parallel
/// path runs, which stops at the first failure. Exits non-zero when anything was
/// skipped, so a script cannot mistake a partial extraction for a whole one.
fn run_archive_extract(mut args: impl Iterator<Item = String>) -> Result<bool, Box<dyn std::error::Error>> {
    let mut path: Option<String> = None;
    let mut dir: Option<String> = None;
    let mut only: Option<String> = None;
    let mut password: Option<String> = None;
    let mut threads = default_threads();
    let mut json = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--only" => only = Some(args.next().ok_or("--only requires a member name")?),
            "--password" => password = Some(args.next().ok_or("--password requires a value")?),
            "--threads" => threads = args.next().ok_or("--threads requires a number")?.parse()?,
            "--json" => json = true,
            other if !other.starts_with('-') => {
                if path.is_none() {
                    path = Some(other.to_string());
                } else if dir.is_none() {
                    dir = Some(other.to_string());
                } else {
                    return Err(USAGE.into());
                }
            }
            _ => return Err(USAGE.into()),
        }
    }
    let (path, dir) = (path.ok_or(USAGE)?, dir.ok_or(USAGE)?);
    let archive = open_archive(&path, password.as_deref())?;
    let dir = std::path::Path::new(&dir);

    // A single member, or a single thread: the reporting path. It decodes one
    // member at a time so a failure can be named per member instead of ending
    // the run, which is what a partial archive needs to be useful.
    if only.is_some() || threads <= 1 {
        return extract_reporting(&archive, dir, only.as_deref(), json);
    }

    // The fast path: largest member first, one buffer per worker, every member
    // independent. Stops at the first failure and names it.
    let started = std::time::Instant::now();
    let written = archive.extract_parallel(dir, threads)?;
    let secs = started.elapsed().as_secs_f64();
    let bytes: u64 = archive.list().iter().map(|m| m.size()).sum();
    if json {
        println!("{{\"written\":{},\"bytes\":{},\"skipped\":[]}}", written.len(), bytes);
    } else {
        println!("wrote {} members ({bytes} bytes) in {secs:.2} s on {threads} thread(s)", written.len());
    }
    Ok(true)
}

/// The reporting extraction: every member is attempted and failures are named.
fn extract_reporting(
    archive: &Archive,
    dir: &std::path::Path,
    only: Option<&str>,
    json: bool,
) -> Result<bool, Box<dyn std::error::Error>> {
    let wanted: Vec<&Member> = match only {
        None => archive.list().iter().collect(),
        Some(name) => {
            let m = archive.find(name).ok_or_else(|| format!("no member named {name:?}"))?;
            vec![m]
        }
    };
    let mut written = 0u64;
    let mut bytes = 0u64;
    let mut skipped: Vec<String> = Vec::new();
    for m in &wanted {
        // Decode then write, rather than `Archive::extract`, so one undecodable
        // member does not stop the run: the point of reporting per member is to
        // say exactly which ones are missing.
        match archive.decode(m) {
            Ok(content) => match archive.write(dir, m, &content) {
                Ok(p) => {
                    written += 1;
                    bytes += m.size();
                    if !json {
                        println!("wrote {}", p.display());
                    }
                }
                Err(e) => skipped.push(format!("{}: {e}", m.name())),
            },
            Err(e) => skipped.push(format!("{}: {e}", m.name())),
        }
    }

    if json {
        let items: Vec<String> = skipped.iter().map(|s| json_str(s)).collect();
        println!("{{\"written\":{written},\"bytes\":{bytes},\"skipped\":[{}]}}", items.join(","));
    } else {
        println!("wrote {written} members ({bytes} bytes)");
        if !skipped.is_empty() {
            println!("skipped {} member(s):", skipped.len());
            for s in &skipped {
                println!("  {s}");
            }
        }
    }
    Ok(skipped.is_empty())
}

/// The worker count a run starts with when `--threads` is not given.
///
/// **Four, not the core count**, and that is a measured choice rather than a
/// round number. Decode-only scaling on the reference archive, with the work
/// handed out largest-first through a shared cursor, is 98 % efficient at two
/// workers and 54 % at four; past that a plain `memcpy` on the same machine
/// plateaus at the same place, so the limit is memory bandwidth and not the
/// decoder. Extraction writes 3.61 GB on top, which flattens it again by four.
///
/// The practical result: anything above four buys nothing here and costs
/// threads a caller may want for something else. Four leaves the headroom and
/// still gets essentially the whole speedup. `--threads` overrides it, and on a
/// machine with a different memory system the right answer may differ.
fn default_threads() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).clamp(1, 4)
}

fn run_archive(mut args: impl Iterator<Item = String>) -> Result<bool, Box<dyn std::error::Error>> {
    match args.next().as_deref() {
        Some("list") => run_archive_list(args),
        Some("extract") => run_archive_extract(args),
        _ => Err(USAGE.into()),
    }
}

fn run_pgn(mut args: impl Iterator<Item = String>) -> Result<bool, Box<dyn std::error::Error>> {
    let mut db_path: Option<String> = None;
    let mut out_path: Option<String> = None;
    let mut threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut batch_size = 8192;
    let mut failure_limit = 50;
    // The gold comparison exports a range, so the range is a first-class option
    // rather than something only the library can reach.
    let mut first: u32 = 1;
    let mut last: u32 = 0; // 0 means the whole database
    let mut profile = cbvault::pgn::PgnExportProfile::ChessBase;
    let mut strict_canonical = false;
    let mut gui_tags = false;
    let mut json = false;
    let mut no_mmap = false;
    let mut no_wide = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--threads" => {
                let v = args.next().ok_or("--threads requires a number")?;
                threads = v.parse()?;
            }
            "--batch-size" => {
                let v = args.next().ok_or("--batch-size requires a number")?;
                batch_size = v.parse()?;
            }
            "--limit-failures" => {
                let v = args.next().ok_or("--limit-failures requires a number")?;
                failure_limit = v.parse()?;
            }
            "--from" => {
                let v = args.next().ok_or("--from requires a record id")?;
                first = v.parse()?;
            }
            "--to" => {
                let v = args.next().ok_or("--to requires a record id")?;
                last = v.parse()?;
            }
            "--profile" => {
                let v = args.next().ok_or("--profile requires `chessbase` or `canonical`")?;
                profile = cbvault::pgn::PgnExportProfile::parse(&v)?;
            }
            "--strict-canonical" => strict_canonical = true,
            "--gui-tags" => gui_tags = true,
            "--json" => json = true,
            "--no-mmap" => no_mmap = true,
            "--no-wide" => no_wide = true,
            "-" => out_path = None,
            other if other.starts_with('-') => return Err(USAGE.into()),
            other => {
                if db_path.is_none() {
                    db_path = Some(other.to_string());
                } else if out_path.is_none() {
                    out_path = Some(other.to_string());
                } else {
                    return Err(USAGE.into());
                }
            }
        }
    }

    apply_mem_flags(no_mmap, no_wide);
    let db_path = db_path.ok_or(USAGE)?;
    let base = Path::new(&db_path);
    if last != 0 && last < first {
        return Err("--to must not be below --from".into());
    }

    let t0 = Instant::now();
    let config = cbvault::pgn::PgnExportConfig { profile, gui_tags, strict_canonical };
    config.validate()?;
    let (stats, failures) = match &out_path {
        Some(path) => {
            let file = std::fs::File::create(path)?;
            let mut w = std::io::BufWriter::with_capacity(1 << 20, file);
            let s = cbvault::pgn::parallel::export_span_report_with_profile(
                base,
                &mut w,
                threads,
                batch_size,
                failure_limit,
                first,
                last,
                config,
            )?;
            w.flush()?;
            s
        }
        None => {
            let stdout = std::io::stdout();
            let mut w = std::io::BufWriter::with_capacity(1 << 20, stdout.lock());
            let s = cbvault::pgn::parallel::export_span_report_with_profile(
                base,
                &mut w,
                threads,
                batch_size,
                failure_limit,
                first,
                last,
                config,
            )?;
            w.flush()?;
            s
        }
    };
    let secs = t0.elapsed().as_secs_f64();

    // The PGN itself went to the stream, so a report on stdout would corrupt it.
    // The report therefore always goes to stderr, and stdout stays pure PGN
    // whether or not `--json` was asked for.
    //
    // `peak_writer` is this library's own answer to "how much does it allocate?":
    // the high-water mark of one worker's writer buffers, so a database export
    // can be shown to hold one game's worth rather than a database's. Reported
    // because the spec budgets it, and a budget nobody can see is a budget
    // nobody can check.
    if json {
        let items = failures.iter().map(|s| json_str(s)).collect::<Vec<_>>().join(",");
        if profile == cbvault::pgn::PgnExportProfile::Canonical {
            let loss = stats.canonical_loss;
            eprintln!(
                "{{\"records\":{},\"games\":{},\"guiding_texts\":{},\"bytes\":{},\"seconds\":{secs:.2},\
                 \"failures\":{},\"peak_writer_bytes\":{},\"threads\":{threads},\"profile\":\"canonical\",\
                 \"canonical_loss\":{{\"affected_games\":{},\"unrepresented_items\":{},\"unresolved_attachments\":{}}},\
                 \"failure_items\":[{items}]}}",
                stats.records,
                stats.games,
                stats.texts,
                stats.bytes,
                stats.failures,
                stats.peak_writer,
                loss.affected_games,
                loss.unrepresented_items,
                loss.unresolved_attachments
            );
        } else {
            eprintln!(
                "{{\"records\":{},\"games\":{},\"guiding_texts\":{},\"bytes\":{},\"seconds\":{secs:.2},\
                 \"failures\":{},\"peak_writer_bytes\":{},\"threads\":{threads},\"failure_items\":[{items}]}}",
                stats.records, stats.games, stats.texts, stats.bytes, stats.failures, stats.peak_writer
            );
        }
    } else {
        eprintln!(
            "exported {} games ({} records, {} bytes) in {secs:.1} s, {} failures, \
             peak writer buffer {} MB",
            stats.games,
            stats.records,
            stats.bytes,
            stats.failures,
            stats.peak_writer / (1 << 20)
        );
        if profile == cbvault::pgn::PgnExportProfile::Canonical && !stats.canonical_loss.is_lossless() {
            let loss = stats.canonical_loss;
            eprintln!(
                "canonical annotation omissions: {} games affected, {} ChessBase-only non-PGN items omitted, {} unresolved attachments (use --strict-canonical to reject)",
                loss.affected_games, loss.unrepresented_items, loss.unresolved_attachments
            );
        }
        for f in &failures {
            eprintln!("  {f}");
        }
    }

    Ok(stats.failures == 0)
}

fn parse_record_args(args: impl Iterator<Item = String>) -> Result<(String, u32, bool), Box<dyn std::error::Error>> {
    let mut db_path: Option<String> = None;
    let mut id: Option<u32> = None;
    let mut json = false;
    let mut no_mmap = false;
    let mut no_wide = false;

    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            "--no-mmap" => no_mmap = true,
            "--no-wide" => no_wide = true,
            other if other.starts_with('-') => return Err(USAGE.into()),
            other => {
                if db_path.is_none() {
                    db_path = Some(other.to_string());
                } else if id.is_none() {
                    id = Some(other.parse()?);
                } else {
                    return Err(USAGE.into());
                }
            }
        }
    }
    apply_mem_flags(no_mmap, no_wide);
    Ok((db_path.ok_or(USAGE)?, id.ok_or(USAGE)?, json))
}

fn opt_json_str(s: Option<&str>) -> String {
    match s {
        Some(v) => json_str(v),
        None => "null".to_owned(),
    }
}

fn run_meta(args: impl Iterator<Item = String>) -> Result<bool, Box<dyn std::error::Error>> {
    let (db_path, id, json) = parse_record_args(args)?;
    let db = cbvault::bridge::Database::open(&db_path)?;
    let meta = db.metadata(id)?;

    let player_name = |p: &cbvault_format::game::Player| {
        if p.first.is_empty() { p.last.clone() } else { format!("{}, {}", p.last, p.first) }
    };

    if json {
        let author = meta.author.as_ref().map(player_name);
        let white = meta.white.as_ref().map(player_name);
        let black = meta.black.as_ref().map(player_name);
        let white_fide = meta.white.as_ref().and_then(|p| (p.fide_id > 0).then_some(p.fide_id));
        let black_fide = meta.black.as_ref().and_then(|p| (p.fide_id > 0).then_some(p.fide_id));
        let event = meta.tournament.as_ref().map(|t| t.title.as_str());
        let site = meta.tournament.as_ref().map(|t| t.place.as_str());
        let event_type = meta.tournament.as_ref().and_then(|t| t.event_type_pgn());
        let event_country = meta.tournament.as_ref().and_then(|t| t.country_code());
        let src_title = meta.source.as_ref().map(|s| s.title.as_str());
        let src_pub = meta.source.as_ref().map(|s| s.publisher.as_str());
        let wt = meta.white_team.as_ref().map(|t| t.name.as_str());
        let bt = meta.black_team.as_ref().map(|t| t.name.as_str());
        let tags_json = meta
            .game_tags
            .iter()
            .map(|t| format!("{{\"language\":{},\"title\":{}}}", t.language, json_str(&t.text)))
            .collect::<Vec<_>>()
            .join(",");
        println!(
            "{{\"id\":{},\"kind\":{},\"deleted\":{},\"date\":{},\"result\":{},\"eco\":{},\"round\":{},\"subround\":{},\"white\":{},\"black\":{},\"white_elo\":{},\"black_elo\":{},\"white_fide_id\":{},\"black_fide_id\":{},\"white_team\":{},\"black_team\":{},\"event\":{},\"site\":{},\"event_type\":{},\"event_country\":{},\"source_title\":{},\"source\":{},\"annotator\":{},\"author\":{},\"game_id\":{},\"beauty\":{},\"created_timestamp\":{},\"top_game\":{},\"moves_offset\":{},\"annotations_offset\":{},\"game_tags\":[{tags_json}]}}",
            meta.id,
            json_str(&format!("{:?}", meta.kind)),
            meta.is_deleted,
            json_str(&meta.played_date.pgn()),
            json_str(meta.result.pgn()),
            opt_json_str(meta.eco.pgn().as_deref()),
            meta.round.0,
            meta.round.1,
            opt_json_str(white.as_deref()),
            opt_json_str(black.as_deref()),
            meta.white_elo,
            meta.black_elo,
            white_fide.map_or_else(|| "null".into(), |v| v.to_string()),
            black_fide.map_or_else(|| "null".into(), |v| v.to_string()),
            opt_json_str(wt),
            opt_json_str(bt),
            opt_json_str(event),
            opt_json_str(site),
            opt_json_str(event_type.as_deref()),
            opt_json_str(event_country),
            opt_json_str(src_title),
            opt_json_str(src_pub),
            opt_json_str(meta.annotator.as_deref()),
            opt_json_str(author.as_deref()),
            meta.game_id.map_or_else(|| "null".into(), |v| v.to_string()),
            meta.beauty.map_or_else(|| "null".into(), |v| v.to_string()),
            meta.created_timestamp.map_or_else(|| "null".into(), |v| v.to_string()),
            meta.top_game.map_or_else(|| "null".into(), |v| v.to_string()),
            meta.moves_offset,
            meta.annotations_offset,
        );
    } else {
        println!("id             {}", meta.id);
        println!("kind           {:?}{}", meta.kind, if meta.is_deleted { " (deleted)" } else { "" });
        println!("date           {}", meta.played_date.pgn());
        println!("result         {}", meta.result.pgn());
        if let Some(eco) = meta.eco.pgn() {
            println!("eco            {eco}");
        }
        if let Some(p) = &meta.white {
            println!("white          {} (elo {}, fide {})", player_name(p), meta.white_elo, p.fide_id);
        }
        if let Some(p) = &meta.black {
            println!("black          {} (elo {}, fide {})", player_name(p), meta.black_elo, p.fide_id);
        }
        if let Some(t) = &meta.white_team {
            println!("white team     {} ({})", t.name, t.country_code().unwrap_or("-"));
        }
        if let Some(t) = &meta.black_team {
            println!("black team     {} ({})", t.name, t.country_code().unwrap_or("-"));
        }
        if let Some(t) = &meta.tournament {
            println!("event          {} ({})", t.title, t.place);
        }
        if let Some(s) = &meta.source {
            println!("source         {} / {}", s.title, s.publisher);
        }
        if let Some(a) = &meta.annotator {
            println!("annotator      {a}");
        }
        if let Some(a) = &meta.author {
            println!("author         {}", player_name(a));
        }
        if let Some(gid) = meta.game_id {
            println!("game_id        {gid}");
        }
        if let Some(b) = meta.beauty {
            println!("beauty         {b}");
        }
        if let Some(tg) = meta.top_game {
            println!("top_game       {tg}");
        }
        for tag in &meta.game_tags {
            println!("tag[{}]        {}", tag.language, tag.text);
        }
    }

    Ok(true)
}

fn run_text(args: impl Iterator<Item = String>) -> Result<bool, Box<dyn std::error::Error>> {
    let (db_path, id, json) = parse_record_args(args)?;
    let db = cbvault::bridge::Database::open(&db_path)?;
    let gt = db.guiding_text(id)?;

    if json {
        let titles_json = gt
            .titles
            .iter()
            .map(|t| format!("{{\"language\":{},\"text\":{}}}", t.language, json_str(&t.text)))
            .collect::<Vec<_>>()
            .join(",");
        let sections_json = gt
            .sections
            .iter()
            .map(|s| {
                format!(
                    "{{\"language\":{},\"raw_language\":{},\"is_html\":{},\"text\":{}}}",
                    s.language,
                    s.raw_language,
                    s.is_html,
                    json_str(&s.text)
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        println!(
            "{{\"id\":{id},\"version\":{},\"titles\":[{titles_json}],\"sections\":[{sections_json}]}}",
            gt.version
        );
    } else {
        println!("id             {id}");
        println!("version        {}", gt.version);
        for t in &gt.titles {
            println!("title[{}]      {}", t.language, t.text);
        }
        for s in &gt.sections {
            println!("--- section lang={} raw={} html={} ---", s.language, s.raw_language, s.is_html);
            println!("{}", s.text);
        }
    }

    Ok(true)
}
