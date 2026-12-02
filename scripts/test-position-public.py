#!/usr/bin/env python3
"""Exercise the local audit tools on verified, public native fixtures only."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import subprocess

import chess
import chess.pgn
import chess.polyglot

spec = importlib.util.spec_from_file_location("audit", Path(__file__).with_name("position-audit.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


def run(*args, env=None):
    result = subprocess.run([str(a) for a in args], capture_output=True, text=True, env=env)
    if result.returncode:
        raise RuntimeError(f"{args}: {result.stderr[-4000:]}")
    return result


def require(ok, message):
    if not ok:
        raise ValueError(message)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--cli", type=Path, required=True)
    p.add_argument("--exact", type=Path, required=True)
    p.add_argument("--fixtures", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--contributor", type=Path)
    a = p.parse_args()
    a.out.mkdir(parents=True, exist_ok=False)
    manifest = json.loads((Path(__file__).parent / "bench-corpus/native-manifest.json").read_text())["tiers"]["smoke"]
    dbs = [a.fixtures / (manifest["stem"] + "." + ext) for ext in ("cbh", "2cbh")]
    pgn = a.out / "verified-public.pgn"
    run(a.cli, "pgn", dbs[0], pgn, "--threads", 2)
    require(audit.digest(pgn) == manifest["export_sha256"]["cbh"] == manifest["export_sha256"]["2cbh"],
            "public PGN does not match pinned cross-generation export")
    fens = {}
    for name, moves in (("start", ""), ("e4", "e2e4"), ("sicilian", "e2e4 c7c5 g1f3")):
        board = chess.Board()
        for move in moves.split():
            board.push_uci(move)
        fens[name] = board.fen()
    keys = {name: chess.polyglot.zobrist_hash(chess.Board(fen)) for name, fen in fens.items()}
    expected = {name: [] for name in keys}
    pe2 = []
    count = 0
    fragment = audit.compile_query(audit.CASES["pe2-last1"])
    with pgn.open(encoding="utf-8") as source:
        while (game := chess.pgn.read_game(source)) is not None:
            count += 1
            board = game.board()
            require(not game.errors and board.is_valid(), f"invalid public PGN record {count}")
            seen = set()
            # An exact-key search includes the initial board and all mainline
            # plies, not just the fragment search window.
            for move in [None, *game.mainline_moves()]:
                if move is not None:
                    require(move in board.legal_moves or move == chess.Move.null(), f"illegal move {count}")
                    board.push(move)
                key = chess.polyglot.zobrist_hash(board)
                seen.add(key)
            for name, key in keys.items():
                if key in seen:
                    expected[name].append(count)
            initial = game.board().piece_at(chess.E2)
            if initial == chess.Piece(chess.PAWN, chess.WHITE) or audit.evaluate(game, fragment)["match"]:
                pe2.append(count)
    require(count == manifest["games"], "public game count differs")
    pgn.unlink()
    require(all(expected.values()) and pe2, "public test needs nonempty memberships")
    summary = {"source_games": count, "formats": {}}
    for db in dbs:
        ext = db.suffix[1:]
        row = summary["formats"][ext] = {}
        for name, fen in fens.items():
            for threads, positioned in ((1, False), (4, False), (1, True), (4, True)):
                env = os.environ.copy()
                env.pop("CBVAULT_NO_MMAP", None)
                env.pop("CBVAULT_MMAP", None)
                if positioned:
                    env["CBVAULT_NO_MMAP"] = "1"
                path = a.out / f"{ext}-{name}-{threads}-{positioned}.ids"
                result = run(a.exact, db, fen, threads, path, env=env)
                stats = json.loads(result.stderr)
                with path.open() as f:
                    ids = list(audit.checked_ids(f, count))
                require(stats["complete"] and stats["failures"] == 0 and stats["records"] == count
                        and stats["unique_ids"] == len(ids) and int(stats["key"], 16) == keys[name]
                        and ids == expected[name], f"exact-key parity failed: {ext}/{name}/{threads}/{positioned}: {stats}")
                row[f"{name}-{threads}-{positioned}"] = stats
        # Run the real collector against the public source. Its output format,
        # source fingerprinting, contributor comparison, and inspection must
        # work before entrusting the scripts with licensed data.
        out = a.out / f"{ext}-collect"
        args = [a.cli, "search", db, *audit.CASES["pe2-last1"], "--ids-only", "--limit", "0", "--json"]
        result = json.loads(run(*args).stdout)
        require(result["ids"] == pe2 and result["failed"] == 0 and result["complete"],
                f"full corpus independent initial-position membership differs: {ext}")
        import sys
        script = Path(__file__).with_name("position-audit.py")
        contributor = ["--contributor", a.contributor] if a.contributor else []
        run(sys.executable, script, "collect", "--db", db, "--candidate", a.cli,
            *contributor, "--case", "pe2-last1", "--out", out)
        collected = json.loads((out / "collection.json").read_text())
        case = collected["cases"]["pe2-last1"]
        require(collected["completed"] and collected["source_stable"] and case["candidate"]["failed"] == 0,
                f"collector incomplete: {ext}")
        with (out / "pe2-last1.candidate.ids").open() as f:
            require(list(audit.checked_ids(f, count)) == pe2, f"collector membership differs: {ext}")
        if contributor:
            require(case["versus_contributor"]["missing"] == case["versus_contributor"]["extra"] == 0,
                    f"contributor membership differs: {ext}")
        one = a.out / f"{ext}-sample.ids"
        one.write_text(str(pe2[0]) + "\n")
        inspected = a.out / f"{ext}-inspect"
        run(sys.executable, script, "inspect", "--db", db, "--candidate", a.cli,
            *contributor, "--case", "pe2-last1", "--ids", one, "--direction", "extra", "--out", inspected)
        evidence = json.loads((inspected / "evidence.jsonl").read_text())
        require(evidence["id"] == pe2[0] and evidence["metadata"]["kind"] == "Game"
                and evidence["candidate"]["matches"] == 1 and evidence["cbvault_export_replay"]["match"]
                and evidence["classification"] == "independent-export-required",
                f"inspection failed or overclaimed independence: {ext}")
        row["collector_and_inspector"] = "passed"
    (a.out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(f"Independent exact Polyglot oracle: {count} games, 3 keys, 2 generations, 4 modes each; collector/inspector passed")


if __name__ == "__main__":
    main()
