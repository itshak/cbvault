#!/usr/bin/env python3
"""Paired end-to-end native PGN export qualification: CBVault 0.7.0 vs PgnVault-core candidate.

Measures actual file-backed PGN export (`cbvault pgn`), verifying exact SHA-256
output equality, game/failure counts, wall time (median + p95 + 95% bootstrap CI),
CPU time, and peak RSS across >= 7 interleaved alternating pairs per cell.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import pathlib
import random
import statistics
import tempfile
import time


def sha256_file(path: pathlib.Path) -> str:
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def run_measured(cli: pathlib.Path, db: pathlib.Path, out_file: pathlib.Path, threads: int, mapped: bool) -> dict:
    if out_file.exists():
        out_file.unlink()
    cmd = [str(cli), "pgn", str(db), str(out_file), "--threads", str(threads), "--json"]
    if not mapped:
        cmd.append("--no-mmap")
    r_err, w_err = os.pipe()
    t0 = time.perf_counter()
    pid = os.fork()
    if pid == 0:
        os.close(r_err)
        os.dup2(w_err, 2)
        devnull = os.open(os.devnull, os.O_WRONLY)
        os.dup2(devnull, 1)
        os.close(devnull)
        os.close(w_err)
        os.execv(str(cli), cmd)
    os.close(w_err)
    chunks = []
    while True:
        b = os.read(r_err, 65536)
        if not b:
            break
        chunks.append(b)
    os.close(r_err)
    _, status, ru = os.wait4(pid, 0)
    wall_ms = (time.perf_counter() - t0) * 1000.0
    stderr = b"".join(chunks).decode(errors="replace")
    if not (os.WIFEXITED(status) and os.WEXITSTATUS(status) == 0):
        raise RuntimeError(f"command failed ({status}): {cmd}\n{stderr}")
    st = json.loads(stderr)
    h = sha256_file(out_file)
    sz = out_file.stat().st_size
    out_file.unlink()
    return {
        "wall_ms": wall_ms,
        "user_ms": ru.ru_utime * 1000.0,
        "sys_ms": ru.ru_stime * 1000.0,
        "cpu_ms": (ru.ru_utime + ru.ru_stime) * 1000.0,
        "peak_rss_kib": ru.ru_maxrss,
        "games": st["games"],
        "failures": st["failures"],
        "bytes": sz,
        "sha256": h,
    }


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--tier", required=True, choices=["smoke", "rich", "standard"])
    ap.add_argument("--fixtures", type=pathlib.Path, required=True)
    ap.add_argument("--base-cli", type=pathlib.Path, required=True)
    ap.add_argument("--cand-cli", type=pathlib.Path, required=True)
    ap.add_argument("--report", type=pathlib.Path, required=True)
    ap.add_argument("--repetitions", type=int, default=7)
    ap.add_argument("--out-dir", type=pathlib.Path, default=None)
    args = ap.parse_args()
    assert args.repetitions >= 7, "minimum 7 paired repetitions required"

    manifest_path = pathlib.Path(__file__).with_name("native-manifest.json")
    manifest = json.loads(manifest_path.read_text())["tiers"][args.tier]
    stem = manifest["stem"]
    n_games = manifest["games"]
    rng = random.Random(20261225)

    for name, info in manifest["members"].items():
        p = args.fixtures / name
        assert p.exists(), f"missing fixture member {p}"
        assert p.stat().st_size == info["bytes"], f"size mismatch for {name}"
        assert sha256_file(p) == info["sha256"], f"sha mismatch for {name}"

    if args.tier == "standard":
        cells = [
            ("1M cbh T=1 mmap", "cbh", 1, True, True),
            ("1M cbh T=4 mmap", "cbh", 4, True, True),
            ("1M 2cbh T=1 mmap", "2cbh", 1, True, True),
            ("1M 2cbh T=4 mmap", "2cbh", 4, True, True),
            ("1M cbh T=8 mmap", "cbh", 8, True, False),
            ("1M 2cbh T=8 mmap", "2cbh", 8, True, False),
            ("1M cbh T=4 pos", "cbh", 4, False, False),
            ("1M 2cbh T=4 pos", "2cbh", 4, False, False),
        ]
    else:
        cells = [
            (f"{args.tier} cbh T=1 mmap", "cbh", 1, True, False),
            (f"{args.tier} cbh T=4 mmap", "cbh", 4, True, False),
            (f"{args.tier} cbh T=4 pos", "cbh", 4, False, False),
            (f"{args.tier} 2cbh T=1 mmap", "2cbh", 1, True, False),
            (f"{args.tier} 2cbh T=4 mmap", "2cbh", 4, True, False),
            (f"{args.tier} 2cbh T=4 pos", "2cbh", 4, False, False),
        ]

    args.report.parent.mkdir(parents=True, exist_ok=True)
    rows: list[dict] = []

    def save_report() -> dict:
        prim = [r for r in rows if r["primary"]]
        summary: dict = {
            "tier": args.tier,
            "stem": stem,
            "games": n_games,
            "repetitions": args.repetitions,
            "cells": rows,
        }
        if prim:
            geo = math.exp(statistics.mean(math.log(r["geo_wall_ratio_cand_over_base"]) for r in prim))
            ci5 = sum(1 for r in prim if r["wall_reduction_ci95_pct"][0] >= 5.0)
            summary["primary_gate"] = {
                "primary_4cell_geo_wall_ratio": geo,
                "primary_4cell_wall_reduction_pct": (1.0 - geo) * 100.0,
                "primary_4cell_speedup_x": 1.0 / geo,
                "primary_cells_ci95_ge_5pct": ci5,
                "gate_ge_10pct_geo_met": (1.0 - geo) * 100.0 >= 10.0,
                "gate_ge_2_cells_ci95_5pct_met": ci5 >= 2,
            }
        max_wall_reg = max(((r["geo_wall_ratio_cand_over_base"] - 1.0) * 100.0 for r in rows), default=0.0)
        max_p95_reg = max(
            (((r["cand_p95_wall_ms"] / r["base_p95_wall_ms"]) - 1.0) * 100.0 for r in rows),
            default=0.0,
        )
        max_rss_reg = max(((r["rss_ratio_cand_over_base"] - 1.0) * 100.0 for r in rows), default=0.0)
        summary["no_regression_check"] = {
            "max_wall_regression_pct": max_wall_reg,
            "max_p95_regression_pct": max_p95_reg,
            "max_rss_regression_pct": max_rss_reg,
            "all_identical_bytes": all(r["identical_bytes"] for r in rows),
        }
        args.report.write_text(json.dumps(summary, indent=2) + "\n")
        return summary

    with tempfile.TemporaryDirectory(prefix="cbv-native-emit-", dir=args.out_dir) as td:
        out_file = pathlib.Path(td) / "out.pgn"
        for label, ext, threads, mapped, primary in cells:
            db = args.fixtures / f"{stem}.{ext}"
            expected_sha = manifest["export_sha256"][ext]
            b_runs, c_runs = [], []
            for i in range(-1, args.repetitions):
                order = ("base", "cand") if (i % 2 == 0) else ("cand", "base")
                pair = {}
                for side in order:
                    cli = args.base_cli if side == "base" else args.cand_cli
                    pair[side] = run_measured(cli, db, out_file, threads, mapped)
                assert pair["base"]["sha256"] == pair["cand"]["sha256"] == expected_sha, (
                    label,
                    pair["base"]["sha256"],
                    pair["cand"]["sha256"],
                    expected_sha,
                )
                assert pair["base"]["games"] == pair["cand"]["games"] == n_games
                assert pair["base"]["failures"] == pair["cand"]["failures"] == 0
                if i >= 0:
                    b_runs.append(pair["base"])
                    c_runs.append(pair["cand"])
            b_w = [r["wall_ms"] for r in b_runs]
            c_w = [r["wall_ms"] for r in c_runs]
            logs = [math.log(c / b) for b, c in zip(b_w, c_w)]
            geo = math.exp(statistics.mean(logs))
            boots = sorted(math.exp(statistics.mean(rng.choices(logs, k=len(logs)))) for _ in range(5000))
            ci95 = [boots[125], boots[4874]]
            red_pct = (1.0 - geo) * 100.0
            ci_red_pct = [(1.0 - ci95[1]) * 100.0, (1.0 - ci95[0]) * 100.0]
            b_rss = statistics.median(r["peak_rss_kib"] for r in b_runs)
            c_rss = statistics.median(r["peak_rss_kib"] for r in c_runs)
            b_cpu = statistics.median(r["cpu_ms"] for r in b_runs)
            c_cpu = statistics.median(r["cpu_ms"] for r in c_runs)
            row = {
                "label": label,
                "format": ext,
                "threads": threads,
                "mapped": mapped,
                "primary": primary,
                "reps": args.repetitions,
                "games": n_games,
                "bytes": c_runs[0]["bytes"],
                "sha256": c_runs[0]["sha256"],
                "identical_bytes": True,
                "base_median_wall_ms": statistics.median(b_w),
                "cand_median_wall_ms": statistics.median(c_w),
                "base_p95_wall_ms": sorted(b_w)[int(math.ceil(0.95 * len(b_w))) - 1],
                "cand_p95_wall_ms": sorted(c_w)[int(math.ceil(0.95 * len(c_w))) - 1],
                "geo_wall_ratio_cand_over_base": geo,
                "wall_reduction_pct": red_pct,
                "wall_reduction_ci95_pct": ci_red_pct,
                "speedup_x": 1.0 / geo,
                "base_median_cpu_ms": b_cpu,
                "cand_median_cpu_ms": c_cpu,
                "base_median_rss_kib": b_rss,
                "cand_median_rss_kib": c_rss,
                "rss_ratio_cand_over_base": c_rss / b_rss,
                "raw_base": b_runs,
                "raw_cand": c_runs,
            }
            rows.append(row)
            save_report()
            print(
                f"{label:24s} | med {row['base_median_wall_ms']:8.1f}->{row['cand_median_wall_ms']:8.1f}ms "
                f"p95 {row['base_p95_wall_ms']:8.1f}->{row['cand_p95_wall_ms']:8.1f}ms "
                f"| {row['speedup_x']:.2f}x ({red_pct:+5.1f}%, CI95 [{ci_red_pct[0]:+.1f}%, {ci_red_pct[1]:+.1f}%]) "
                f"| cpu {b_cpu:8.0f}->{c_cpu:8.0f}ms | rss {b_rss/1024:5.1f}->{c_rss/1024:5.1f}MiB ({c_rss/b_rss:.2f}x) "
                f"| sha={row['sha256'][:12]}",
                flush=True,
            )

    summary = save_report()
    print("\nSUMMARY:", json.dumps({k: v for k, v in summary.items() if k != "cells"}, indent=2), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
