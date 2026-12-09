#!/usr/bin/env python3
"""Paired stage attribution; intentionally not an acceptance gate."""
import argparse
import hashlib
import json
import os
import pathlib
import random
import statistics
import subprocess
import tempfile

p = argparse.ArgumentParser()
p.add_argument("--tier", required=True)
p.add_argument("--fixtures", type=pathlib.Path, required=True)
p.add_argument("--bins", type=pathlib.Path, required=True)
p.add_argument("--seed", type=int, required=True)
p.add_argument("--report", type=pathlib.Path, required=True)
a = p.parse_args()
manifest = json.loads(pathlib.Path(__file__).with_name("native-manifest.json").read_text())["tiers"][a.tier]
db = a.fixtures / (manifest["stem"] + ".cbh")
want = manifest["workloads"]["random-moves"]
keys = ("count", "units", "fingerprint")
stages = ("header_ns", "frame_ns", "replay_ns", "decode_ns", "full_ns")
arms = {"A":"A", "A2":"A", "P":"P", "B":"B", "C":"C", "D":"D"}
cpu = min(os.sched_getaffinity(0))
rng = random.Random(a.seed)
rows = {arm: [] for arm in arms}
orders = []
metadata = None
with tempfile.TemporaryDirectory(prefix="classic-stage-") as d:
    slot = pathlib.Path(d) / "probe"
    for i in range(-1, 30):
        order = list(arms)
        rng.shuffle(order)
        if i >= 0:
            orders.append(order)
        for arm in order:
            slot.symlink_to((a.bins / arms[arm]).resolve())
            try:
                proc = subprocess.run(["taskset", "-c", str(cpu), str(slot), str(db), str(manifest["games"])],
                                      check=True, capture_output=True, text=True)
                row = json.loads(proc.stdout)
            finally:
                slot.unlink()
            assert tuple(row[k] for k in keys) == tuple(want[k] for k in keys)
            if metadata is None: metadata = row["metadata"]
            assert row["metadata"] == metadata, (arm, "metadata parity")
            assert all(row[k] > 0 for k in stages)
            if i >= 0:
                rows[arm].append(row)

def estimate(arm, ref, stage):
    ratios = [b[stage] / x[stage] for x,b in zip(rows[ref], rows[arm])]
    boot = random.Random(96401)
    samples = sorted(statistics.median(boot.choices(ratios, k=len(ratios))) for _ in range(5000))
    return {"ratio":statistics.median(ratios), "ci95":[samples[125], samples[4875]]}

summary = {stage: {"median_ns":{k:statistics.median(r[stage] for r in v) for k,v in rows.items()},
                   **{k:estimate(k,"A",stage) for k in ("A2","P","B","C","D")},
                   **{k+"_vs_P":estimate(k,"P",stage) for k in ("B","C","D")}} for stage in stages}
receipt = {"status":"diagnostic only; full gate separate", "tier":a.tier, "cpu":cpu, "seed":a.seed,
           "repetitions":30, "fixture_signature":{k:want[k] for k in keys},
           "binary_sha256":{k:hashlib.sha256((a.bins / v).read_bytes()).hexdigest() for k,v in arms.items()},
           "metadata_fingerprint":metadata,"orders":orders,"samples":rows,"summary":summary}
a.report.write_text(json.dumps(receipt, indent=2) + "\n")
print(json.dumps(summary, indent=2))
