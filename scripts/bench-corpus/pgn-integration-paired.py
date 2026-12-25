#!/usr/bin/env python3
"""CBVault 0.7 vs 0.8 equal-output PGN qualification; no publishing."""
import argparse
import hashlib
import json
import math
import pathlib
import random
import shutil
import statistics
import subprocess
import tempfile
import time

P = argparse.ArgumentParser()
P.add_argument("--tier", required=True)
P.add_argument("--fixtures", type=pathlib.Path, required=True)
P.add_argument("--base-cli", type=pathlib.Path, required=True)
P.add_argument("--head-cli", type=pathlib.Path, required=True)
P.add_argument("--head-default-cli", type=pathlib.Path)
P.add_argument("--initial-cli", type=pathlib.Path, help="Registry-pinned 0.8 candidate before a measured optimization")
P.add_argument("--base-pipeline", type=pathlib.Path, required=True)
P.add_argument("--head-pipeline", type=pathlib.Path, required=True)
P.add_argument("--report", type=pathlib.Path, required=True)
P.add_argument("--repetitions", type=int, default=6)
P.add_argument("--skip-ingest", action="store_true")
args = P.parse_args()
assert args.repetitions >= 4
manifest = json.loads(pathlib.Path(__file__).with_name("native-manifest.json").read_text())["tiers"][args.tier]
stem, n = manifest["stem"], manifest["games"]
rows = []
rng = random.Random(25)
def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()
def save():
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(json.dumps({"tier": args.tier, "games": n, "rows": rows}, indent=2) + "\n")
def run(cmd):
    t = time.perf_counter()
    r = subprocess.run([str(x) for x in cmd], capture_output=True, text=True, check=True)
    return (time.perf_counter() - t) * 1000, r
def summarize(label, cases, call, expected=None, equal=True):
    vals = {k: [] for k in cases}
    meta = {k: [] for k in cases}
    for i in range(-1, args.repetitions):
        keys = list(cases)
        if i >= 0 and len(keys) > 2:
            shift = (i // 2) % len(keys)
            keys = keys[shift:] + keys[:shift]
        if i % 2: keys.reverse()
        for k in keys:
            ms, record = call(k)
            assert record["records"] == n, (label, k, record)
            if expected: assert record["output_sha256"] == expected, (label, k, record)
            if i >= 0:
                vals[k].append(ms)
                meta[k].append(record)
    hashes = {r["output_sha256"] for rs in meta.values() for r in rs}
    if label.startswith("Canonical"):
        loss = {json.dumps(r["canonical_loss"], sort_keys=True) for rs in meta.values() for r in rs}
        assert len(loss) == 1, (label, loss)
    if equal: assert len(hashes) == 1, (label, hashes)
    med = {k: statistics.median(v) for k, v in vals.items()}
    base = list(cases)[0]
    ratios = {}
    for k in list(cases)[1:]:
        logs = [math.log(b/h) for b,h in zip(vals[base],vals[k])]
        boots = sorted(math.exp(statistics.mean(rng.choices(logs,k=len(logs)))) for _ in range(5000))
        ratios[k] = {"median_ratio":med[base]/med[k],"paired_geometric_ratio":math.exp(statistics.mean(logs)), "bootstrap_95":[boots[125],boots[4874]]}
    row = {"workload":label,"raw_ms":vals,"median_ms":med,"relative_to_first":ratios,"outputs":meta,"identical_bytes":len(hashes)==1}
    rows.append(row); save()
    print(json.dumps({k:v for k,v in row.items() if k!="outputs"}), flush=True)

with tempfile.TemporaryDirectory(prefix="cbvault-pgn-paired-") as td:
    root = pathlib.Path(td)
    pgn = root/"source.pgn"
    # Every native companion must match the published manifest, no private inputs.
    for name, info in manifest["members"].items():
        path = args.fixtures/name
        assert path.stat().st_size == info["bytes"] and sha(path) == info["sha256"], name
    for ext in ("cbh", "2cbh"):
        db = args.fixtures/f"{stem}.{ext}"
        for threads in (1,4):
            for mapped in (True,False):
                def export(side):
                    out = root/"out.pgn"
                    cli = args.base_cli if side=="v0.7" else args.head_default_cli if side=="v0.8-default" else args.head_cli
                    cmd=[cli,"pgn",db,out,"--threads",str(threads),"--json"]
                    if not mapped: cmd.append("--no-mmap")
                    ms, r=run(cmd)
                    st=json.loads(r.stderr)
                    assert st["games"]==n and st["failures"]==0, st
                    receipt={"records":st["games"],"output_sha256":sha(out),"bytes":out.stat().st_size}
                    if ext=="cbh" and threads==1 and mapped and side=="v0.7" and not pgn.exists(): shutil.copyfile(out,pgn)
                    out.unlink()
                    return ms,receipt
                cases=["v0.7","v0.8-default","v0.8-pgnvault"] if args.head_default_cli else ["v0.7","v0.8-pgnvault"]
                summarize(f"ChessBase export {ext} workers={threads} {'mapped' if mapped else 'positioned'}",cases,export,manifest["export_sha256"][ext])
    if args.initial_cli:
        for ext in ("cbh", "2cbh"):
            db = args.fixtures/f"{stem}.{ext}"
            canonical_hashes = []
            for threads in (1,4):
                def canonical(side):
                    out = root/"canon.pgn"
                    cli = args.initial_cli if side=="initial-0.8" else args.head_cli
                    ms, r = run([cli,"pgn",db,out,"--threads",str(threads),"--profile","canonical","--json"])
                    st=json.loads(r.stderr)
                    assert st["games"]==n and st["failures"]==0, st
                    receipt={"records":st["games"],"output_sha256":sha(out),"bytes":out.stat().st_size,"canonical_loss":st["canonical_loss"]}
                    canonical_hashes.append((receipt["output_sha256"],json.dumps(receipt["canonical_loss"],sort_keys=True)))
                    out.unlink()
                    return ms,receipt
                summarize(f"Canonical export {ext} workers={threads}",["initial-0.8","optimized-0.8"],canonical)
            assert len(set(canonical_hashes))==1, (ext,canonical_hashes)
    def ranges(side):
        out=root/"ranges.bin"
        mode="native-scan" if side=="native" else "split"
        _,r=run([args.base_pipeline if side=="v0.7" else args.head_pipeline,mode,pgn,out])
        receipt=json.loads(r.stdout)
        receipt["output_sha256"]=sha(out)
        ms=receipt.pop("ms")
        out.unlink()
        return ms,receipt
    summarize("PGN boundary splitting (same exact byte ranges)",["v0.7","v0.8-legacy","native"],ranges)
    if not args.skip_ingest:
        def ingest(side):
            out=root/"workspace"
            _,r=run([args.head_pipeline,"ingest-"+side,pgn,out])
            receipt=json.loads(r.stdout)
            ms=receipt.pop("ms")
            receipt["output_sha256"]=sha(out/"reopened.pgn")
            shutil.rmtree(out)
            return ms,receipt
        summarize("Durable ingest, fresh workspace and reopened passthrough",["legacy","native"],ingest)
save()
