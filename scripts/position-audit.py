#!/usr/bin/env python3
"""Local position-search audit. Independent PGN replay uses python-chess.
All outputs from licensed data stay local. No result is assumed independent
merely because it came from a different CBVault executable.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

# Exact contributor settings. Names also identify the expected ChessBase ID files.
CASES = {
    "bh7-horizontal": ["--look-for", "Bh7", "--mirror", "h"],
    "bh7-vertical": ["--look-for", "Bh7", "--mirror", "v"],
    "bc4-or-nf5": ["--look-for", "Bc4", "--or", "Nf5"],
    "pe2-last1": ["--look-for", "Pe2", "--last-move", "1"],
    "opening-last1": ["--look-for", "Pe4 pe5 Nf3", "--last-move", "1"],
    "opening-last2": ["--look-for", "Pe4 pe5 Nf3", "--last-move", "2"],
    "kg1-last5": ["--look-for", "Kg1", "--last-move", "5"],
    "kg1-last10": ["--look-for", "Kg1", "--last-move", "10"],
    "black-kg8-last10": ["--look-for", "kg8", "--last-move", "10"],
    "kg1-first10-last10": ["--look-for", "Kg1", "--first-move", "10", "--last-move", "10"],
    "kg1-first10-last40": ["--look-for", "Kg1", "--first-move", "10", "--last-move", "40"],
}
CONTROL = {
    "mirror-switch": ["--look-for", "Ke1", "--mirror", "v", "--length", "2", "--last-move", "5"],
    "length2": ["--look-for", "Bc4", "--length", "2", "--last-move", "10"],
    "length3": ["--look-for", "Bc4", "--length", "3", "--last-move", "10"],
    "bounded-last2": ["--look-for", "Pe4", "--last-move", "2"],
    "relative-last2": ["--look-for", "Pe4", "--last-move", "2", "--move-numbering", "relative"],
    "fen-exact3": ["--look-for", "Pe4", "--first-move", "3", "--last-move", "3"],
    "ep": ["--look-for", "Pd6", "--exclude", "Xd5 xd5"],
    "promotion": ["--look-for", "Na8 nh1"],
    "variation": ["--look-for", "Bc4"],
    "variation-incl": ["--look-for", "Bc4", "--include-variations"],
    "exclude-only": ["--exclude", "Xd5 xd5", "--length", "2"],
    "joker": ["--look-for", "Xf3", "--exclude", "Nf3", "--mirror", "v"],
}


def chess_module():
    import chess
    import chess.pgn
    return chess


def parse_board(text):
    chess = chess_module()
    pieces = []
    for word in text.replace(",", " ").replace(";", " ").split():
        role = word[0].lower()
        if role not in "kqrbnpx" or len(word) < 3 or len(word) % 2 != 1:
            raise ValueError(f"invalid fragment: {word}")
        for i in range(1, len(word), 2):
            pieces.append((chess.parse_square(word[i:i+2].lower()),
                           word[0].isupper(), role))
    return pieces


def compile_query(args):
    # Only position predicates: never silently ignore a metadata condition.
    allowed_values = {"--look-for", "--or", "--exclude", "--mirror", "--length",
                      "--first-move", "--last-move", "--move-numbering"}
    allowed_flags = {"--include-variations"}
    q = {}
    include_variations = False
    i = 0
    while i < len(args):
        flag = args[i]
        if flag in allowed_flags:
            if include_variations:
                raise ValueError("duplicate query option")
            include_variations = True
            i += 1
        elif flag in allowed_values and i + 1 < len(args):
            if flag in q:
                raise ValueError("duplicate query option")
            q[flag] = args[i + 1]
            i += 2
        else:
            raise ValueError("oracle supports only fragment query flags")
    first, last, length = (int(q.get(k, d)) for k, d in
                           [("--first-move", 1), ("--last-move", 40), ("--length", 1)])
    if not 1 <= first <= last <= 65535 or not 1 <= length <= 65535:
        raise ValueError("invalid window")
    numbering = q.get("--move-numbering", "fen")
    mirror = q.get("--mirror", "")
    if numbering not in ("fen", "relative") or mirror not in ("", "h", "v", "hv"):
        raise ValueError("invalid mode")
    boards = [parse_board(q.get(k, "")) for k in ("--look-for", "--or", "--exclude")]
    if not any(boards) or len({s for s, _, _ in boards[0]}) != len(boards[0]):
        raise ValueError("empty or conflicting Look for")
    orientations = []
    for h, v in ((False, False), (True, False), (False, True), (True, True)):
        if (h and "h" not in mirror) or (v and "v" not in mirror):
            continue
        orientations.append([[(sq ^ (56 if h else 0) ^ (7 if v else 0),
                               color ^ h, role) for sq, color, role in fragment]
                             for fragment in boards])
    return first, last, length, numbering, include_variations, orientations


def evaluate(game, compiled):
    """Independent canonical square-by-square replay using python-chess.
    Evaluates the bounded inclusive window first..=last under fen or relative
    move numbering, optionally traversing variations with branch-local state.
    """
    if game.errors or not game.board().is_valid():
        raise ValueError("invalid PGN or initial position: " + str(game.errors))
    chess = chess_module()
    first, last, length, numbering, include_variations, orientations = compiled
    witness = fixed = None

    def holds(board, man):
        sq, color, role = man
        piece = board.piece_at(sq)
        return piece is not None and piece.color == color and (role == "x" or piece.symbol().lower() == role)

    def check(board, ply, number, union, runs):
        nonlocal witness, fixed
        if number < first or number > last:
            return 0, [0] * len(runs)
        matched = [all(holds(board, m) for m in look)
                   and (not either or any(holds(board, m) for m in either))
                   and not any(holds(board, m) for m in exclude)
                   for look, either, exclude in orientations]
        union = union + 1 if any(matched) else 0
        runs = [r + 1 if hit else 0 for r, hit in zip(runs, matched)]
        if witness is None and union >= length:
            witness = {"first_ply": ply - length + 1, "last_ply": ply, "fen": board.fen()}
        if fixed is None and max(runs) >= length:
            fixed = {"first_ply": ply - length + 1, "last_ply": ply, "fen": board.fen()}
        return union, runs

    def walk(node, board, ply, next_move, union, runs):
        children = node.variations if include_variations else node.variations[:1]
        for child in children:
            move = child.move
            if move not in board.legal_moves and move != chess.Move.null():
                raise ValueError(f"illegal move at ply {ply + 1}")
            was_white = board.turn == chess.WHITE
            move_num = next_move
            child_board = board.copy(stack=False)
            child_board.push(move)
            child_next = next_move if was_white else min(65535, next_move + 1)
            c_union, c_runs = check(child_board, ply + 1, move_num, union, runs)
            walk(child, child_board, ply + 1, child_next, c_union, c_runs)

    start_board = game.board()
    start_move = start_board.fullmove_number if numbering == "fen" else 1
    u0, r0 = check(start_board, 0, start_move, 0, [0] * len(orientations))
    walk(game, start_board, 0, start_move, u0, r0)
    return {"match": witness is not None, "witness": witness,
            "fixed_orientation_match": fixed is not None, "fixed_witness": fixed}


def fixture(out):
    chess = chess_module()
    # Unique Event tags survive an import/export roundtrip and identify each
    # controlled game without trusting a result-list row number.
    entries = [
        ("empty", None, "", None),
        ("bishop-end", None, "e2e4 e7e5 g1f3 b8c6 f1c4", None),
        ("bishop-stays", None, "e2e4 e7e5 g1f3 b8c6 f1c4 f8c5 d2d3", None),
        ("variation-only", None, "e2e4 e7e5 g1f3", "f1c4"),
        ("mirror-switch", "4k3/8/8/8/8/8/8/4K3 w - - 0 1", "e1d1", None),
        ("custom-white3", "4k3/8/8/8/8/8/4P3/4K3 w - - 0 3", "e2e4", None),
        ("custom-black3", "4k3/8/8/8/8/8/4P3/4K3 b - - 0 3", "e8d8 e2e4", None),
        ("custom-black10", "4k3/8/8/8/8/8/4P3/4K3 b - - 0 10", "e8d8 e2e4", None),
        ("ep", None, "e2e4 a7a6 e4e5 d7d5 e5d6", None),
        ("castle", None, "e2e4 e7e5 g1f3 b8c6 f1c4 g8f6 e1g1 f8c5 d2d3 e8g8", None),
        ("joker-pawn", None, "f2f3 e7e5", None),
    ]
    for role in "qrbn":
        entries.append(("promotion-" + role, None,
                        f"a2a4 h7h5 a4a5 h5h4 a5a6 h4h3 a6b7 h3g2 b7a8{role} g2h1{role}", None))
    out.mkdir(parents=True, exist_ok=False)
    games = []
    with (out / "controlled.pgn").open("x") as f:
        for name, fen, line, alt in entries:
            game = chess.pgn.Game()
            game.headers["Event"] = "CBV-audit-" + name
            game.headers["White"] = "Audit, White"
            game.headers["Black"] = "Audit, Black"
            if fen:
                game.setup(chess.Board(fen))
            node = game
            for uci in line.split():
                move = node.board().parse_uci(uci)
                node = node.add_variation(move)
            if alt:
                node.parent.add_variation(node.parent.board().parse_uci(alt))
            print(game, end="\n\n", file=f)
            games.append(game)
    expected = {}
    for name, args in {**CASES, **CONTROL}.items():
        compiled = compile_query(args)
        expected[name] = {"args": args, "matches": [], "fixed_orientation_matches": []}
        for game in games:
            result = evaluate(game, compiled)
            if result["match"]:
                expected[name]["matches"].append(game.headers["Event"])
            if result["fixed_orientation_match"]:
                expected[name]["fixed_orientation_matches"].append(game.headers["Event"])
    (out / "expected.json").write_text(json.dumps(expected, indent=2) + "\n")


def checked_ids(lines, records):
    previous = 0
    for line in lines:
        value = int(line.strip())
        if not previous < value <= records:
            raise ValueError(f"invalid or unordered ID: {value}")
        previous = value
        yield value


def diff(left, right, records, missing, extra):
    """All missing/extra IDs, not just bounded samples; O(1) working memory."""
    a, b = iter(checked_ids(left, records)), iter(checked_ids(right, records))
    x, y = next(a, None), next(b, None)
    counts = {"actual": 0, "reference": 0, "missing": 0, "extra": 0}
    while x is not None or y is not None:
        if x is not None and (y is None or x < y):
            print(x, file=extra)
            counts["actual"] += 1
            counts["extra"] += 1
            x = next(a, None)
        elif y is not None and (x is None or y < x):
            print(y, file=missing)
            counts["reference"] += 1
            counts["missing"] += 1
            y = next(b, None)
        else:
            counts["actual"] += 1
            counts["reference"] += 1
            x, y = next(a, None), next(b, None)
    return counts


def compare_files(actual, reference, records, stem):
    with actual.open() as a, reference.open() as b, Path(str(stem)+".missing.ids").open("x") as m, Path(str(stem)+".extra.ids").open("x") as e:
        return diff(a, b, records, m, e)


def invoke(cli, *args):
    return subprocess.run([str(cli.resolve()), *map(str, args)], capture_output=True, encoding="utf-8")


def identity(cli, db):
    p = invoke(cli, "info", db, "--json")
    p.check_returncode()
    info = json.loads(p.stdout)
    # info counts the native slot 0, search does not.
    records = info["records"] - (db.suffix.lower() == ".2cbh")
    return records, info


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def collect(a):
    a.out.mkdir(parents=True, exist_ok=False)
    records, info = identity(a.candidate, a.db)
    if a.db.suffix.lower() not in (".cbh", ".2cbh"):
        raise ValueError("use explicit .cbh or .2cbh header")
    # Same-stem reader files only; reject ambiguous case-insensitive names.
    import importlib.util
    spec = importlib.util.spec_from_file_location("private_gate", Path(__file__).with_name("query-private-acceptance.py"))
    gate = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(gate)
    required, optional = gate.MEMBERS[a.db.suffix.lower()]
    members = [p for p in a.db.parent.iterdir() if p.stem.lower() == a.db.stem.lower()
               and p.suffix.lower() in required | optional]
    if len({p.suffix.lower() for p in members}) != len(members) or not required.issubset({p.suffix.lower() for p in members}):
        raise ValueError("missing or ambiguous reader members")
    def snapshot():
        return {str(p.resolve()): (p.stat().st_size, p.stat().st_mtime_ns) for p in members}
    before = snapshot()
    fingerprints = {str(p.resolve()): digest(p) for p in sorted(members)}
    if snapshot() != before:
        raise ValueError("source modified during fingerprinting")
    if a.contributor and identity(a.contributor, a.db)[0] != records:
        raise ValueError("different record ranges")
    report = {"records": records, "info": info, "candidate_sha256": digest(a.candidate),
              "contributor_sha256": digest(a.contributor) if a.contributor else None,
              "independent_chessbase_ids": str(a.chessbase_ids) if a.chessbase_ids else None,
              "source_sha256": fingerprints, "source_stable": False,
              "id_mapping": a.id_mapping, "completed": False, "cases": {}}
    try:
        for name in a.case or ["pe2-last1", *(n for n in CASES if n != "pe2-last1")]:
            args = CASES[name]
            row = report["cases"][name] = {"args": args}
            for side, cli in (("candidate", a.candidate), ("contributor", a.contributor)):
                if cli is None:
                    continue
                path = a.out / f"{name}.{side}.ids"
                with path.open("x") as f:
                    p = subprocess.run([str(cli.resolve()), "search", str(a.db), *args, "--threads", str(a.threads),
                                        "--limit", "0", "--ids-only"], stdout=f, stderr=subprocess.PIPE, encoding="utf-8")
                p.check_returncode()
                stats = json.loads(p.stderr)
                with path.open() as f:
                    count = sum(1 for _ in checked_ids(f, records))
                if not stats["complete"] or stats["records"] != records or stats["matches"] != count:
                    raise ValueError(f"incomplete or inconsistent {name}/{side}")
                row[side] = {**stats, "ids_sha256": digest(path)}
            candidate = a.out / f"{name}.candidate.ids"
            if a.contributor:
                row["versus_contributor"] = compare_files(candidate, a.out / f"{name}.contributor.ids", records,
                                                           a.out / f"{name}.vs-contributor")
            if a.chessbase_ids:
                reference = a.chessbase_ids / f"{name}.ids"
                reference_hash = digest(reference)
                row["versus_chessbase"] = compare_files(candidate, reference, records, a.out / f"{name}.vs-chessbase")
                if a.contributor:
                    row["contributor_versus_chessbase"] = compare_files(a.out / f"{name}.contributor.ids", reference, records,
                                                                        a.out / f"{name}.contributor-vs-chessbase")
                if digest(reference) != reference_hash:
                    raise ValueError(f"reference IDs changed during comparison: {name}")
                row["chessbase_ids_sha256"] = reference_hash
            print(name, json.dumps(row), flush=True)
        report["source_stable"] = snapshot() == before
        if not report["source_stable"]:
            raise ValueError("source modified during audit")
        report["completed"] = True
    finally:
        (a.out / "collection.json").write_text(json.dumps(report, indent=2) + "\n")


def read_one_pgn(text):
    import io
    chess = chess_module()
    stream = io.StringIO(text)
    game = chess.pgn.read_game(stream)
    if game is None or game.errors or chess.pgn.read_game(stream) is not None:
        raise ValueError("expected exactly one valid PGN game")
    return game


def compare_pgns(candidate, reference):
    """Identify a first mainline board divergence, not just a search witness.
    Matching tags are a plausibility check, never proof of physical-ID mapping.
    Normalize only case, Unicode composition and spacing; do not guess names.
    Legal en passant normalization avoids exporter-specific FEN conventions.
    """
    import unicodedata
    from itertools import zip_longest
    def normalize(value):
        return " ".join(unicodedata.normalize("NFKC", value).casefold().split())
    unknown = {"", "?", "????.??.??", "*", "-"}
    tags = {}
    for tag in ("White", "Black", "Event", "Site", "Date", "Round", "Result"):
        a, b = candidate.headers.get(tag, ""), reference.headers.get(tag, "")
        x, y = normalize(a), normalize(b)
        # Partial dates and unknown fields are not evidence against identity.
        if x in unknown or y in unknown or (tag == "Date" and ("?" in x or "?" in y)):
            status = "unknown"
        else:
            status = "equal" if x == y else "different"
        tags[tag] = {"candidate": a, "reference": b, "status": status}
    conflicts = [k for k, v in tags.items() if v["status"] == "different"]
    equal = [k for k, v in tags.items() if v["status"] == "equal"]
    identity = "tag-conflict" if conflicts else ("plausible" if {"White", "Black"}.issubset(equal) and
                                                  any(k in equal for k in ("Event", "Date", "Round")) else "insufficient-tags")
    def positions(game):
        board = game.board()
        yield {"ply": 0, "move": None, "fen": board.fen(en_passant="legal"), "chess960": board.chess960}
        for ply, move in enumerate(game.mainline_moves(), 1):
            uci = board.uci(move)
            board.push(move)
            yield {"ply": ply, "move": uci, "fen": board.fen(en_passant="legal"), "chess960": board.chess960}
    first = None
    lengths = [0, 0]
    for left, right in zip_longest(positions(candidate), positions(reference)):
        for i, value in enumerate((left, right)):
            if value is not None:
                lengths[i] = value["ply"]
        if first is None and left != right:
            # FEN includes move numbers, side to move, castling, legal EP
            # and halfmove clock; distinguish counter-only differences.
            if left is None or right is None:
                kind = "mainline-length"
            elif left["chess960"] != right["chess960"]:
                kind = "variant"
            elif left["fen"].split()[:4] != right["fen"].split()[:4]:
                kind = "board-state"
            elif left["fen"] != right["fen"]:
                kind = "move-counters"
            else:
                kind = "move-encoding"
            first = {"kind": kind, "candidate": left, "reference": right}
    return {"identity": identity, "tags": tags, "conflicting_tags": conflicts,
            "candidate_plies": lengths[0], "reference_plies": lengths[1],
            "mainline_equal": first is None, "first_divergence": first}


def inspect(a):
    records, _ = identity(a.candidate, a.db)
    query = compile_query(CASES[a.case])
    a.out.mkdir(parents=True, exist_ok=False)
    # Separate private evidence per record. Failures are retained, never treated as nonmatches.
    with a.ids.open() as ids, (a.out / "evidence.jsonl").open("x") as out:
        for record in checked_ids(ids, records):
            row = {"id": record}
            meta = invoke(a.candidate, "meta", a.db, record, "--json")
            row["metadata"] = json.loads(meta.stdout) if meta.returncode == 0 else {"error": meta.stderr}
            for side, cli in (("candidate", a.candidate), ("contributor", a.contributor)):
                if cli:
                    p = invoke(cli, "search", a.db, *CASES[a.case], "--from", record, "--to", record,
                               "--threads", 1, "--ids-only", "--limit", 0, "--json")
                    row[side] = json.loads(p.stdout) if p.returncode == 0 else {"error": p.stderr}
            own_game = independent_game = None
            p = invoke(a.candidate, "pgn", a.db, "--from", record, "--to", record, "--threads", 1)
            if p.returncode == 0:
                (a.out / f"{record}.cbvault.pgn").write_text(p.stdout, encoding="utf-8")
                try:
                    game = read_one_pgn(p.stdout)
                    row["cbvault_export_replay"] = evaluate(game, query)
                    own_game = game
                except ValueError as e:
                    row["cbvault_export_replay"] = {"error": str(e)}
            else:
                row["cbvault_export_replay"] = {"error": p.stderr}
            if a.chessbase_pgn_dir:
                path = a.chessbase_pgn_dir / f"{record}.pgn"
                try:
                    game = read_one_pgn(path.read_text(encoding="utf-8-sig"))
                    row["chessbase_export_replay"] = evaluate(game, query)
                    independent_game = game
                except (OSError, ValueError) as e:
                    row["chessbase_export_replay"] = {"error": str(e)}
            if own_game is not None and independent_game is not None:
                row["export_comparison"] = compare_pgns(own_game, independent_game)
            row["classification"] = classify(row, a.direction)
            print(json.dumps(row), file=out, flush=True)


def classify(row, direction):
    """Diagnostic leads, not automatic adjudication of either engine."""
    meta = row["metadata"]
    stats = row.get("candidate", {})
    if "error" in meta or "error" in stats or not stats.get("complete"):
        return "unreadable-or-incomplete"
    if meta.get("deleted"):
        return "deleted-record-policy"
    if meta.get("kind") != "Game":
        return "record-kind-policy:" + str(meta.get("kind"))
    independent = row.get("chessbase_export_replay", {})
    own = row.get("cbvault_export_replay", {})
    if stats.get("failed"):
        return "candidate-replay-failure"
    if "match" not in independent:
        return "independent-export-required"
    candidate_match = bool(stats.get("matches"))
    reference_match = direction == "missing"
    if candidate_match == reference_match:
        return "membership-input-inconsistent"
    if "match" not in own:
        return "candidate-export-unreadable"
    comparison = row.get("export_comparison", {})
    if comparison.get("identity") != "plausible":
        return "source-identity-review-required"
    if not comparison.get("mainline_equal"):
        return "decoded-position-or-source-mapping-discrepancy"
    if own["match"] != independent["match"]:
        return "oracle-inconsistent-for-equal-mainlines"
    if independent["match"] == candidate_match:
        return "chessbase-search-semantics-or-index-discrepancy"
    return "candidate-fragment-matcher-or-eligibility-discrepancy"


def oracle(a):
    chess = chess_module()
    cases = {**CASES, **CONTROL} if a.controlled else CASES
    compiled = {name: compile_query(args) for name, args in cases.items()}
    matches = {name: [] for name in cases}
    count = 0
    # Public verified contiguous corpus only; private exports must use explicit
    # record mappings, or inspect per-ID exports instead.
    with a.pgn.open(encoding="utf-8-sig") as f:
        while (game := chess.pgn.read_game(f)) is not None:
            count += 1
            for name, q in compiled.items():
                if evaluate(game, q)["match"]:
                    matches[name].append(a.first_id + count - 1)
    if count != a.expected_games:
        raise ValueError(f"PGN count {count} != {a.expected_games}")
    a.out.mkdir(parents=True, exist_ok=False)
    for name, values in matches.items():
        with (a.out / (name + ".ids")).open("x") as f:
            for v in values:
                print(v, file=f)
    if a.cli:
        records, _ = identity(a.cli, a.db)
        last = a.first_id + count - 1
        if last > records:
            raise ValueError("public PGN range exceeds source records")
        summary = {}
        for name, args in cases.items():
            p = invoke(a.cli, "search", a.db, *args, "--from", a.first_id, "--to", last,
                       "--threads", 1, "--ids-only", "--limit", 0, "--json")
            p.check_returncode()
            stats = json.loads(p.stdout)
            ids = stats.pop("ids")
            if not stats["complete"] or stats["failed"] or stats["records"] != count or ids != matches[name]:
                raise ValueError(f"independent replay mismatch for {name}: {stats}")
            summary[name] = stats
        (a.out / "public-verification.json").write_text(json.dumps(summary, indent=2) + "\n")
        print(f"Independent PGN matcher: {len(cases)} cases over {count} games agree", flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    sub = p.add_subparsers(dest="command", required=True)
    f = sub.add_parser("fixture")
    f.add_argument("--out", type=Path, required=True)
    o = sub.add_parser("oracle", help="replay a verified contiguous public PGN export")
    o.add_argument("--pgn", type=Path, required=True)
    o.add_argument("--out", type=Path, required=True)
    o.add_argument("--first-id", type=int, required=True)
    o.add_argument("--expected-games", type=int, required=True)
    o.add_argument("--controlled", action="store_true")
    o.add_argument("--cli", type=Path)
    o.add_argument("--db", type=Path)
    for name in ("collect", "inspect"):
        c = sub.add_parser(name)
        c.add_argument("--db", type=Path, required=True)
        c.add_argument("--candidate", type=Path, required=True)
        c.add_argument("--contributor", type=Path)
        c.add_argument("--out", type=Path, required=True)
        c.add_argument("--case", choices=CASES, required=name=="inspect", action="append" if name=="collect" else "store")
        if name == "collect":
            c.add_argument("--threads", type=int, default=4)
            c.add_argument("--chessbase-ids", type=Path)
            c.add_argument("--id-mapping", help="Describe independently verified source-ID mapping")
        else:
            c.add_argument("--ids", type=Path, required=True)
            c.add_argument("--direction", choices=["missing", "extra"], required=True)
            c.add_argument("--chessbase-pgn-dir", type=Path)
    c = sub.add_parser("compare", help="compare any independently verified ordered ID lists")
    c.add_argument("--actual", type=Path, required=True)
    c.add_argument("--reference", type=Path, required=True)
    c.add_argument("--records", type=int, required=True)
    c.add_argument("--out", type=Path, required=True)
    a = p.parse_args()
    if a.command == "compare":
        if a.records < 1:
            p.error("positive searchable record count required")
        a.out.mkdir(parents=True, exist_ok=False)
        stats = compare_files(a.actual, a.reference, a.records, a.out / "comparison")
        (a.out / "comparison.json").write_text(json.dumps(stats, indent=2) + "\n")
        print(json.dumps(stats))
    elif a.command == "fixture":
        fixture(a.out)
    elif a.command == "collect":
        if a.chessbase_ids and not (a.id_mapping or "").strip():
            p.error("independent ChessBase ID comparison requires --id-mapping")
        if a.threads < 1:
            p.error("positive worker count required")
        collect(a)
    elif a.command == "inspect":
        inspect(a)
    else:
        if bool(a.cli) != bool(a.db):
            p.error("--cli and --db must be supplied together")
        if a.first_id < 1 or a.expected_games < 1:
            p.error("positive first-id and expected-games required")
        oracle(a)


if __name__ == "__main__":
    main()
