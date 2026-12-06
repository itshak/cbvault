#!/usr/bin/env python3
"""Independent python-chess replay and coordinate material oracle.

Contiguous verified PGN ranges only for CLI comparisons. For private sparse
record mapping, call evaluate(game, args) for each explicitly mapped record.
Never infer private native IDs from PGN ordinal.
"""
import argparse
import json
from pathlib import Path
import runpy
import subprocess
import hashlib
import tempfile

import chess
import chess.pgn

HERE = Path(__file__).resolve().parent
MATERIAL = runpy.run_path(str(HERE / "material-bench.py"))["MATERIAL"]
POSITION = runpy.run_path(str(HERE.parent / "position-audit.py"))
CASES = {
    **MATERIAL,
    "doubled": ["--white-pawns", "doubled"],
    "connected": ["--black-pawns", "connected,!isolated"],
    "isolated": ["--white-pawns", "isolated"],
    "black_backward": ["--black-pawns", "backward"],
    "opposite_bishops": ["--material-flags", "opposite-bishops"],
    "even_bishops": ["--material-flags", "even-bishops"],
    "good_bishop": ["--material-flags", "good-bishop"],
    "bad_bishop": ["--material-flags", "bad-bishop"],
    "both_bishops": ["--material-flags", "good-bishop,bad-bishop"],
    "one_wing": ["--material-flags", "one-wing"],
    "not_symmetric": ["--material-flags", "not-symmetric"],
    "total_swapped": ["--white-material", "P4..12", "--white-pawns", "doubled",
                      "--material-flags", "total,ignore-colours"],
    "relative": ["--white-material", "P8", "--move-numbering", "relative",
                 "--material-length", "3", "--material-last", "1"],
    "range_inclusive": ["--white-material", "Q0..1 R1..2 B0..2 N0..2 P2..5 M1..3 T3..6",
                        "--black-material", "P2..6", "--material-length", "2"],
    "absolute_swapped": ["--white-material", "Q0 R1 P1..3", "--black-material", "R0..2 P2..6",
                         "--material-flags", "ignore-colours"],
    "difference_signed": ["--black-material", "R-1..-1 P1..3", "--material-flags", "difference"],
    "open_ranges": ["--white-material", "P..4 R1.."],
    **{f"not_{name}": ["--white-pawns", f"!{name}", "--white-material", "P1..5",
                       "--material-length", "2"]
       for name in ("doubled", "passed", "connected", "isolated", "backward")},
}

def ranges(text):
    out = {}
    for token in text.split():
        role, value = token[0].upper(), token[1:]
        if ".." in value:
            a, b = value.split("..")
            out[role] = (int(a) if a else -128, int(b) if b else 127)
        else:
            out[role] = (int(value), int(value))
    return out

def pawn_shape(own, enemy, direction):
    # Input is a list of coordinates, not a bitboard or a span.
    result = set()
    for f, r in own:
        if sum(x == f for x, _ in own) >= 2:
            result.add("doubled")
        if not any(abs(x-f) <= 1 and direction*(y-r) > 0 for x,y in enemy):
            result.add("passed")
        if any(abs(x-f) == 1 for x,_ in own):
            result.add("connected")
        else:
            result.add("isolated")
        if (not any(abs(x-f) == 1 and direction*(y-r) <= 0 for x,y in own)
            and any(abs(x-f) == 1 and y == r+2*direction for x,y in enemy)):
            result.add("backward")
    return result

def compile_material(args):
    q = dict(zip(args[::2], args[1::2]))
    allowed = {"--white-material","--black-material","--white-pawns","--black-pawns",
               "--material-flags","--material-length","--material-last",
               "--move-numbering","--look-for"}
    if len(args) != len(q)*2 or not q.keys() <= allowed:
        raise ValueError("unsupported or duplicate oracle option")
    flags = set(q.get("--material-flags", "").split(",")) - {""}
    supported = {"ignore-colours","total","difference","opposite-bishops","even-bishops",
                 "good-bishop","bad-bishop","symmetric","not-symmetric","both-wings","one-wing"}
    if not flags <= supported or {"total","difference"} <= flags:
        raise ValueError("unsupported material mode")
    count_boxes = [ranges(q.get("--"+s+"-material", "")) for s in ("white","black")]
    pawn_boxes = [q.get("--"+s+"-pawns", "").split(",") for s in ("white","black")]
    return q, flags, count_boxes, pawn_boxes

def holds(board, compiled):
    _, flags, count_boxes, pawn_boxes = compiled
    sides = (chess.WHITE, chess.BLACK)
    counts, pawns, bishops = [], [], []
    for color in sides:
        pieces = [(chess.square_file(s), chess.square_rank(s), p.symbol().upper())
                  for s, p in board.piece_map().items() if p.color == color]
        c = {r: sum(role == r for _,_,role in pieces) for r in "QRBNP"}
        c["M"] = c["B"]+c["N"]
        c["T"] = sum(role != "P" for _,_,role in pieces)
        counts.append(c)
        pawns.append([(f,r) for f,r,role in pieces if role == "P"])
        bishops.append([(f,r) for f,r,role in pieces if role == "B"])
    def fits(spec, actual):
        return all(lo <= actual[r] <= hi for r,(lo,hi) in spec.items())
    def counts_fit(us):
        them = 1-us
        if "total" in flags:
            return fits(count_boxes[0], {r: counts[0][r]+counts[1][r] for r in counts[0]})
        if not fits(count_boxes[0], counts[us]):
            return False
        values = ({r: counts[them][r]-counts[us][r] for r in counts[0]}
                  if "difference" in flags else counts[them])
        return fits(count_boxes[1], values)
    candidates = [us for us in ([0,1] if "ignore-colours" in flags else [0]) if counts_fit(us)]
    if not candidates:
        return False
    if any(any(boxes) for boxes in pawn_boxes):
        shapes = [pawn_shape(pawns[0],pawns[1],1), pawn_shape(pawns[1],pawns[0],-1)]
        def fits_pawns(boxes, shape):
            return all((box[1:] not in shape if box.startswith("!") else box in shape)
                       for box in boxes if box)
        if not any(fits_pawns(pawn_boxes[0],shapes[us])
                   and fits_pawns(pawn_boxes[1],shapes[1-us]) for us in candidates):
            return False
    def parity(s): return sum(s)%2
    if "opposite-bishops" in flags or "even-bishops" in flags:
        if any(len(b) != 1 for b in bishops): return False
        same = parity(bishops[0][0]) == parity(bishops[1][0])
        if same != ("even-bishops" in flags): return False
    if "good-bishop" in flags or "bad-bishop" in flags:
        kinds = []
        for us in (0,1):
            good = bad = False
            for b in bishops[us]:
                own_same = sum(parity(p)==parity(b) for p in pawns[us])
                opp_same = sum(parity(p)==parity(b) for p in pawns[1-us])
                good |= 2*own_same < len(pawns[us]) and 2*opp_same > len(pawns[1-us])
                bad |= 2*own_same > len(pawns[us]) and 2*opp_same < len(pawns[1-us])
            kinds.append((good,bad))
        if {"good-bishop","bad-bishop"} <= flags:
            if not ((kinds[0][0] and kinds[1][1]) or (kinds[0][1] and kinds[1][0])): return False
        elif "good-bishop" in flags:
            if not any(g for g,_ in kinds): return False
        elif not any(b for _,b in kinds): return False
    if "symmetric" in flags or "not-symmetric" in flags:
        symmetric = all(sum(x==f for x,_ in pawns[0])==sum(x==f for x,_ in pawns[1]) for f in range(8))
        if symmetric != ("symmetric" in flags): return False
    wings = {f//4 for f,_ in pawns[0]+pawns[1]}
    if "both-wings" in flags and len(wings)!=2: return False
    if "one-wing" in flags and len(wings)!=1: return False
    return True

def evaluate(game, args):
    compiled = compile_material(args)
    q = compiled[0]
    board = game.board()
    if game.errors or not board.is_valid():
        raise ValueError(f"invalid PGN/start: {game.errors}")
    last = int(q.get("--material-last", 999))
    length = int(q.get("--material-length", 1))
    number = 1 if q.get("--move-numbering") == "relative" else board.fullmove_number
    run = 0
    def advance(ply, label):
        nonlocal run
        run = run+1 if label <= last and holds(board,compiled) else 0
        if run >= length:
            return dict(first_ply=ply-length+1,last_ply=ply,fen=board.fen())
    witness = advance(0,number)
    for ply, move in enumerate(game.mainline_moves(),1):
        if witness or number > last:
            break
        if move not in board.legal_moves and move != chess.Move.null():
            raise ValueError(f"illegal move at {ply}")
        white = board.turn
        board.push(move)
        witness = advance(ply,number)
        number += not white
    if witness and "--look-for" in q:
        frag = ["--look-for",q["--look-for"]]
        if "--move-numbering" in q:
            frag += ["--move-numbering",q["--move-numbering"]]
        if not POSITION["evaluate"](game,POSITION["compile_query"](frag))["match"]:
            return None
    return witness

def backward_delta(candidate, contributor, db, report):
    """Prove every changed public ID has an independent canonical witness.

    This is deliberately separate from timing: export one explicitly mapped
    native record at a time, never infer identity from an arbitrary PGN slice.
    """
    args = CASES["backward"]
    def query(cli):
        cmd = [str(cli), "search", str(db), *args, "--threads", "1",
               "--ids-only", "--limit", "0", "--json"]
        row = json.loads(subprocess.check_output(cmd, text=True))
        ids = row["ids"]
        if not row["complete"] or row["failed"] or row["matches"] != len(ids) or ids != sorted(set(ids)):
            raise ValueError(f"invalid backward search: {cli}")
        return set(ids)
    old, new = query(contributor), query(candidate)
    removed, added = sorted(old-new), sorted(new-old)
    if removed:
        raise ValueError(f"backward geometry correction cannot remove positive matches: {removed[:20]}")
    witnesses = []
    with tempfile.TemporaryDirectory(prefix="material-delta-") as scratch:
        for native_id in added:
            pgn = Path(scratch) / "record.pgn"
            pgn.unlink(missing_ok=True)
            cmd = [str(candidate), "pgn", str(db), str(pgn), "--from", str(native_id),
                   "--to", str(native_id), "--threads", "1"]
            subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
            with pgn.open(encoding="utf-8-sig") as f:
                game = chess.pgn.read_game(f)
                if game is None or chess.pgn.read_game(f) is not None:
                    raise ValueError(f"expected one PGN for native ID {native_id}")
            witness = evaluate(game, args)
            if witness is None:
                raise ValueError(f"new backward match lacks independent witness: {native_id}")
            witnesses.append(dict(id=native_id, **witness))
    fingerprint = lambda ids: hashlib.sha256(b"".join(i.to_bytes(4,"little") for i in sorted(ids))).hexdigest()
    result = dict(original=len(old), corrected=len(new), added=len(added), removed=len(removed),
                  original_sha256=fingerprint(old), corrected_sha256=fingerprint(new),
                  added_sha256=fingerprint(added), removed_sha256=fingerprint(removed),
                  witnesses=witnesses)
    report.parent.mkdir(parents=True, exist_ok=True)
    report.write_text(json.dumps(result, indent=2)+"\n")
    print(f"Backward delta: {len(added)} additions, {len(removed)} removals, all additions independently witnessed")

def main():
    p = argparse.ArgumentParser(description=__doc__)
    for x in ("cli","db","report"):
        p.add_argument("--"+x,type=Path,required=True)
    p.add_argument("--pgn",type=Path)
    p.add_argument("--first-id",type=int)
    p.add_argument("--expected-games",type=int)
    p.add_argument("--contributor",type=Path,help="Audit all backward-pawn membership differences")
    a=p.parse_args()
    if a.contributor is not None:
        backward_delta(a.cli, a.contributor, a.db, a.report)
        return
    if a.pgn is None or a.first_id is None or a.expected_games is None:
        p.error("PGN, first-id and expected-games are required for contiguous oracle mode")
    matches={name:[] for name in CASES}
    count=0
    with a.pgn.open(encoding="utf-8-sig") as f:
        while (game:=chess.pgn.read_game(f)) is not None:
            for name,args in CASES.items():
                if evaluate(game,args):
                    matches[name].append(a.first_id+count)
            count+=1
    if count != a.expected_games:
        raise ValueError(f"contiguous PGN count mismatch: {count}")
    report={}
    for name,args in CASES.items():
        cmd=[str(a.cli),"search",str(a.db),*args,"--from",str(a.first_id),
             "--to",str(a.first_id+count-1),"--threads","1","--ids-only","--limit","0","--json"]
        row=json.loads(subprocess.check_output(cmd,text=True))
        ids=row.pop("ids")
        if not row["complete"] or row["failed"] or row["records"] != count or ids!=matches[name]:
            raise ValueError(f"{name}: independent mismatch missing={sorted(set(matches[name])-set(ids))[:20]} extra={sorted(set(ids)-set(matches[name]))[:20]}; {row}")
        report[name]=row
    a.report.parent.mkdir(parents=True,exist_ok=True)
    a.report.write_text(json.dumps(report,indent=2)+"\n")
    print(f"Independent material replay: {len(CASES)} cases x {count} records passed")

if __name__=="__main__":
    main()
