#!/usr/bin/env python3
"""Compare established CLI behavior against an immutable source baseline."""
import argparse
import json
import os
from pathlib import Path
import subprocess

p = argparse.ArgumentParser()
p.add_argument("--baseline", type=Path, required=True)
p.add_argument("--current", type=Path, required=True)
p.add_argument("--report", type=Path, required=True)
a = p.parse_args()
cargo = ["cargo", "+1.88.0"]
baseline, current = a.baseline.resolve(), a.current.resolve()
out = a.report.resolve()
out.parent.mkdir(parents=True, exist_ok=True)
def build(root, arm):
    target = out.parent / (arm + "-target")
    subprocess.run(cargo + ["build", "--locked", "-p", "cbvault-cli", "--target-dir", str(target)],
                   cwd=root, check=True)
    return target / "debug" / "cbvault"
base_bin, head_bin = build(baseline, "baseline"), build(current, "current")
fixtures = [subprocess.check_output(cargo + ["run", "--locked", "--quiet", "-p", "cbvault", "--example",
             "query_acceptance_fixture", "--", kind, "256"], cwd=baseline, text=True).strip()
             for kind in ("classic", "native")]
cases = [("usage", [], False, False), ("unknown", ["not-a-command"], False, False),
         ("search-help", ["search", "--help"], False, False)]
for i, fixture in enumerate(fixtures):
    for case, args, stdout_json, stderr_json in [
        ("info", ["info", fixture, "--json"], True, False),
        ("metadata", ["meta", fixture, "2", "--json"], True, False),
        ("date", ["search", fixture, "--year", "2025", "--ids-only", "--limit", "0", "--json"], True, False),
        ("rating", ["search", fixture, "--elo", "2200-", "--elo-mode", "both", "--ids-only", "--limit", "0", "--json"], True, False),
        ("position", ["search", fixture, "--look-for", "Pe4", "--ids-only", "--limit", "0", "--json"], True, False),
        ("search-page", ["search", fixture, "--limit", "3", "--json"], True, False),
        ("bad-option", ["search", fixture, "--elo-mode", "median"], False, False),
        ("verify", ["verify", fixture, "--threads", "1", "--json"], True, False),
        ("pgn", ["pgn", fixture, "--from", "2", "--to", "3", "--threads", "1", "--json"], False, True),
    ]:
        cases.append((f"{i}-{case}", args, stdout_json, stderr_json))

def normalize(data, as_json):
    if not as_json:
        return data
    value = json.loads(data)
    # The measured fields remain part of the schema, but their values vary.
    for key in ("seconds", "records_per_second", "index_seconds", "verify_seconds", "plies_per_second", "peak_writer_bytes"):
        if key in value:
            assert isinstance(value[key], (int, float)) and not isinstance(value[key], bool)
            value[key] = "number"
    return value

def observe(binary, args, stdout_json, stderr_json):
    result = subprocess.run([str(binary), *args], capture_output=True, text=True)
    return {"exit": result.returncode, "stdout": normalize(result.stdout, stdout_json),
            "stderr": normalize(result.stderr, stderr_json)}
observations = []
try:
    for name, args, stdout_json, stderr_json in cases:
        b = observe(base_bin, args, stdout_json, stderr_json)
        h = observe(head_bin, args, stdout_json, stderr_json)
        observations.append({"case": name, "baseline": b, "candidate": h, "equal": b == h})
finally:
    out.write_text(json.dumps(observations, indent=2) + "\n")
assert all(x["equal"] for x in observations), [x["case"] for x in observations if not x["equal"]]
assert len(observations) == len(cases)
