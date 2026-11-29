#!/usr/bin/env python3
"""Private local-only search oracle. Requires independent ChessBase ID manifests.
Never use this script in public CI. Source files and all case IDs stay local.
"""
import argparse
import hashlib
import itertools
import json
import os
from pathlib import Path
import subprocess
import tempfile

REQUIRED = {
    "all", "empty", "player_last", "player_first", "prefix", "contains", "exact",
    "both_players", "ignore_colours", "wins_only", "accent", "tournament", "place",
    "annotator", "source", "any_text", "negation", "date", "eco", "moves",
    "elo_one", "elo_both", "elo_average", "elo_missing", "elo_difference",
    "results", "mixed_result", "mate", "stalemate", "check", "guiding_text", "combined",
}
NATIVE = {"time_classical", "time_rapid", "time_blitz", "time_correspondence"}
ALLOWED_VALUES = {"--white", "--black", "--names", "--texts", "--tournament", "--annotator",
                  "--any-text", "--year", "--eco", "--moves", "--elo", "--elo-mode",
                  "--elo-diff-min", "--elo-diff-max", "--result", "--time-control"}
ALLOWED_FLAGS = {"--ignore-colours", "--ignore-colors", "--wins-only", "--not", "--text"}


def sha256(path):
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def validate_args(flags):
    i = 0
    while i < len(flags):
        if flags[i] in ALLOWED_FLAGS:
            i += 1
        elif flags[i] in ALLOWED_VALUES and i + 1 < len(flags):
            i += 2
        else:
            raise ValueError("manifest contains unsupported or execution-related arguments")


def run_case(cli, db, case, manifest_dir, threads, mode, expected_records):
    flags = case["args"]
    validate_args(flags)
    reference = (manifest_dir / case["ids_file"]).resolve()
    if sha256(reference) != case["ids_sha256"]:
        raise ValueError("reference ID fingerprint mismatch")
    command = [str(cli), "search", str(db), *flags, "--threads", str(threads), "--ids-only", "--limit", "0"]
    if mode == "positioned":
        command += ["--no-mmap"]
    env = dict(os.environ)
    env.pop("CBVAULT_NO_MMAP", None)
    env.pop("CBVAULT_MMAP", None)
    with tempfile.TemporaryFile(mode="w+t", encoding="utf-8") as err, reference.open(encoding="utf-8") as gold:
        proc = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=err, text=True, env=env)
        count = 0
        previous = 0
        mismatch = False
        try:
            for actual, expected in itertools.zip_longest(proc.stdout, gold):
                if actual is None or expected is None:
                    mismatch = True
                    continue
                aid, eid = int(actual.strip()), int(expected.strip())
                if aid != eid or eid <= previous or eid > expected_records:
                    mismatch = True
                previous = eid
                count += 1
        except BaseException:
            proc.kill()
            proc.wait()
            raise
        finally:
            proc.stdout.close()
        code = proc.wait()
        err.seek(0)
        stats = json.loads(err.read())
    passed = (code == 0 and not mismatch and stats["complete"] is True
              and count == case["expected_count"] == stats["matches"]
              and stats["records"] == expected_records
              and stats["failed"] == case.get("expected_failed", 0))
    return dict(case=case["name"], mode=mode, threads=threads, count=count, stats=stats, passed=passed)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--manifest", required=True, type=Path)
    p.add_argument("--cli", required=True, type=Path)
    p.add_argument("--report", required=True, type=Path)
    args = p.parse_args()
    if not args.manifest.is_absolute() or not args.report.is_absolute():
        p.error("use absolute private paths")
    m = json.loads(args.manifest.read_text())
    if m.get("schema") != 1 or m.get("oracle") != "independent-chessbase":
        p.error("manifest must declare independent ChessBase reference provenance")
    datasets = m["datasets"]
    by_role = {d["role"]: d for d in datasets}
    if len(by_role) != len(datasets) or not {"classic", "native", "special"}.issubset(by_role):
        p.error("manifest requires classic, native and special source sets")
    # Existing private acceptance and query acceptance must use identical main databases.
    for role, variable in [("classic", "CBVAULT_TEST_DB"), ("native", "CBVAULT_TEST_DB_2CBH")]:
        path = Path(os.environ[variable]).resolve()
        suffix = ".cbh" if role == "classic" else ".2cbh"
        header = path if path.suffix.lower() == suffix else Path(str(path) + suffix)
        if Path(by_role[role]["db"]).resolve() != header.resolve():
            p.error("query manifest source does not match existing private acceptance")
    results = []
    report = {"schema": 1, "scope": "private membership gate (not performance gate)", "passed": False, "results": results}
    try:
        for dataset in datasets:
            db = Path(dataset["db"])
            if not db.is_absolute() or not db.is_file():
                raise ValueError("missing private database header")
            suffixes = {".cbh", ".cbg", ".cbp", ".cbt", ".cbc", ".cbs"} if db.suffix.lower() == ".cbh" else {".2cbh", ".2cbg", ".2lid"}
            members = dataset["members"]
            if not suffixes.issubset({Path(x["path"]).suffix.lower() for x in members}):
                raise ValueError("missing mandatory source member fingerprint")
            for member in members:
                member_path = Path(member["path"])
                if not member_path.is_absolute() or member_path.parent != db.parent or sha256(member_path) != member["sha256"]:
                    raise ValueError("source member missing, outside dataset or changed")
            cases = dataset["cases"]
            names = {c["name"] for c in cases}
            if len(names) != len(cases):
                raise ValueError("duplicate case names")
            coverage = {k for c in cases for k in c["covers"]}
            required = REQUIRED | (NATIVE if dataset["role"] == "native" else set()) if dataset["role"] != "special" else {"mate","stalemate","check","chess960","custom_setup","corrupt"}
            if not required.issubset(coverage):
                raise ValueError(f"missing cases for {dataset['role']}: {sorted(required-coverage)}")
            if not dataset.get("reference_revision") or not dataset.get("id_mapping"):
                raise ValueError("missing independent oracle revision/ID mapping")
            n = int(dataset["records"])
            if n <= 0:
                raise ValueError("invalid record count")
            for mode in ("mapped", "positioned"):
                for threads in sorted({1,4,min(10,os.cpu_count() or 1)}):
                    for case in cases:
                        row = run_case(args.cli.resolve(), db, case, args.manifest.parent, threads, mode, n)
                        row["dataset"] = dataset["role"]
                        results.append(row)
                        print(f"{dataset['role']} {case['name']} {mode} {threads}: {'PASS' if row['passed'] else 'FAIL'}", flush=True)
        report["passed"] = bool(results) and all(row["passed"] for row in results)
    except Exception as e:
        report["error"] = str(e)
        raise
    finally:
        args.report.parent.mkdir(parents=True, exist_ok=True)
        args.report.write_text(json.dumps(report, indent=2)+"\n")
    if not report["passed"]:
        raise SystemExit("private search membership gate failed")


if __name__ == "__main__":
    main()
