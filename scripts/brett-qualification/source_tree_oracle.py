#!/usr/bin/env python3
"""Independent public-source adjudication of the pinned modern tree mismatches.

Uses python-chess only in this research harness; never in the CBVault reader.
The model uses original PGN move identities and native line/marker topology,
not CBVault's decoder or Brett's decoder. This deliberately tests ordering,
not independent native move-token translation.
"""
import argparse
from collections import Counter
import hashlib
import io
import json
from pathlib import Path
import re
import struct
import subprocess

import chess
import chess.pgn


def digest(data):
    return hashlib.sha256(data).hexdigest()


def source_lines(game):
    lines = {}

    def line(node, path, first=None):
        board = node.board()
        moves = []
        if first is not None:
            moves.append(board.uci(first.move, chess960=True))
            board.push(first.move)
            node = first
        while node.variations:
            for ordinal, alternate in enumerate(node.variations[1:]):
                line(node, path + (len(moves), ordinal), alternate)
            node = node.variations[0]
            moves.append(board.uci(node.move, chess960=True))
            board.push(node.move)
        lines[path] = moves

    line(game, ())
    return lines


def tree_hash(lines):
    projection = ";".join(".".join(map(str, path)) + ":" + ",".join(moves)
                          for path, moves in sorted(lines.items()))
    return digest(projection.encode())


def native_words(headers, frames, slot):
    offset = struct.unpack_from("<Q", headers, slot * 192 + 8)[0]
    assert frames[offset:offset + 8] == bytes.fromhex("8877665544332211")
    a, b = struct.unpack_from("<II", frames, offset + 8)
    assert a % 2 == 0
    assert struct.unpack_from("<Q", frames, offset + 26 + a + b)[0] == 34 + a + b
    words = struct.unpack_from("<" + "H" * (a // 2), frames, offset + 26)
    assert words and words[0] == 0xfffc, "this corpus uses standard starts"
    return words, offset


def model(words, source, reverse_siblings):
    """Consume physical lines in LIFO marker order, attach source move identities.

    A branch at the first move of an alternative is another sibling.
    Repeated insertion at index 1 (Brett) reverses the sibling chain.
    Appending in physical traversal order preserves it.
    """
    index = 1
    children, moves = [[]], [None]
    seen = set()
    sibling_insertions = 0

    def parse(path, parent, variation):
        nonlocal index, sibling_insertions
        current, marks, nodes, used = parent, [], [], 0
        assert path in source and path not in seen
        seen.add(path)
        while True:
            token = words[index]
            index += 1
            if token == 0xffff:
                break
            if token == 0xfffd:
                assert nodes
                marks.append((used - 1, nodes[-1][0]))
            else:
                assert used < len(source[path])
                node = len(children)
                children.append([])
                moves.append(source[path][used])
                if variation and used == 0 and children[current]:
                    if len(children[current]) > 1:
                        sibling_insertions += 1
                    if reverse_siblings:
                        children[current].insert(1, node)
                    else:
                        children[current].append(node)
                else:
                    children[current].append(node)
                nodes.append((current, node))
                current = node
                used += 1
        assert used == len(source[path])
        for anchor, attach in reversed(marks):
            child = (path[:-1] + (path[-1] + 1,) if anchor == 0 and path
                     else path + (anchor, 0))
            parse(child, attach, True)

    parse((), 0, False)
    assert index == len(words) and seen == set(source)
    result = {}

    def project(node, path, first=None):
        seq = []
        if first is not None:
            seq.append(moves[first])
            node = first
        while children[node]:
            for ordinal, alt in enumerate(children[node][1:]):
                project(node, path + (len(seq), ordinal), alt)
            node = children[node][0]
            seq.append(moves[node])
        result[path] = seq

    project(0, ())
    return result, sibling_insertions


def self_test():
    # Independently specified three-sibling PGN tree and native line markers.
    game = chess.pgn.read_game(io.StringIO("1. e4 (1. d4 d5) (1. c4 e5) *"))
    expected = source_lines(game)
    assert expected == {(): ["e2e4"], (0, 0): ["d2d4", "d7d5"],
                        (0, 1): ["c2c4", "e7e5"]}
    # Placeholder move tokens only: the ordering model deliberately does not
    # translate native move words. Each fffd marks a saved pre-move position.
    words = (0xfffc, 1, 0xfffd, 0xffff, 2, 0xfffd, 3, 0xffff,
             4, 5, 0xffff)
    ordered, count = model(words, expected, False)
    reversed_tree, _ = model(words, expected, True)
    assert count == 1 and ordered == expected
    assert reversed_tree == {(): ["e2e4"], (0, 0): ["c2c4", "e7e5"],
                             (0, 1): ["d2d4", "d7d5"]}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--source", type=Path, required=True, help="original public realistic-25000.pgn.zst")
    parser.add_argument("--native", type=Path, required=True, help="verified public native fixture directory")
    parser.add_argument("--comparison", type=Path, required=True, help="public 2cbh.json from run 47931138136")
    parser.add_argument("--report", type=Path, required=True)
    args = parser.parse_args()
    assert chess.__version__ == "1.11.2", "use pinned python-chess engine 1.11.2"
    self_test()
    root = Path(__file__).resolve().parents[1] / "bench-corpus"
    source_pin = next(c for c in json.loads((root / "corpus-manifest.json").read_text())["corpora"]
                      if c["tier"] == "smoke")
    native_pin = json.loads((root / "native-manifest.json").read_text())["tiers"]["smoke"]
    assert digest(args.source.read_bytes()) == source_pin["sha256_zst"]
    raw = subprocess.check_output(["zstd", "-dc", str(args.source)])
    assert digest(raw) == source_pin["sha256_pgn"]
    games = [g for g in re.split(rb"(?m)(?=^\[Event )", raw) if g.strip()]
    assert len(games) == source_pin["games"] == 25000
    for name, expected in native_pin["members"].items():
        data = (args.native / name).read_bytes()
        assert len(data) == expected["bytes"] and digest(data) == expected["sha256"], name
    header_name = native_pin["stem"] + ".2cbh"
    move_name = native_pin["stem"] + ".2cbg"
    headers = (args.native / header_name).read_bytes()
    frames = (args.native / move_name).read_bytes()
    comparison = args.comparison.read_bytes()
    cells = json.loads(comparison)["cells"]
    ledger = next(c for c in cells if c["operation"] == "tree")["parity"]["candidate_brett"]["discrepancy_ledger"]
    assert len(ledger) == 276 and len({r["slot"] for r in ledger}) == 276
    counts = Counter()
    results = []
    for row in ledger:
        slot = row["slot"]
        game = chess.pgn.read_game(io.StringIO(games[slot - 1].decode("utf-8")))
        assert game is not None and not game.errors
        expected = source_lines(game)
        source_hash = tree_hash(expected)
        words, offset = native_words(headers, frames, slot)
        reversed_tree, sibling_insertions = model(words, expected, True)
        ordered_tree, _ = model(words, expected, False)
        verdict = dict(slot=slot, observed_class=row["class"], native_offset=offset,
                       source_sha256=source_hash, cbvault_sha256=row["left_sha256"],
                       brett_sha256=row["right_sha256"], reverse_model_sha256=tree_hash(reversed_tree),
                       append_model_sha256=tree_hash(ordered_tree), sibling_insertions=sibling_insertions)
        assert source_hash == row["left_sha256"] != row["right_sha256"], verdict
        assert verdict["reverse_model_sha256"] == row["right_sha256"], verdict
        assert verdict["append_model_sha256"] == source_hash and sibling_insertions > 0, verdict
        verdict["disposition"] = "brett_sibling_order"
        counts[row["class"]] += 1
        results.append(verdict)
    result = dict(source_sha256=source_pin["sha256_pgn"], source_compressed_sha256=source_pin["sha256_zst"],
                  native_members=native_pin["members"], comparison_sha256=digest(comparison),
                  source_games=len(games), checked_discrepancies=len(results),
                  exact_cbvault_source=len(results), exact_brett_source=0,
                  exact_reverse_model_brett=len(results), exact_append_model_source=len(results),
                  classes=dict(counts), records=results)
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps({k: v for k, v in result.items() if k not in ("records", "native_members")}, indent=2))


if __name__ == "__main__":
    main()
