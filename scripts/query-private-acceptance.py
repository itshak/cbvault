#!/usr/bin/env python3
"""Private local-only search oracle. Requires independent ChessBase ID manifests.
Never use this script in public CI. Source files and all case IDs stay local.
"""
import argparse
import hashlib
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
                  "--elo-diff-min", "--elo-diff-max", "--result", "--time-control",
                  "--look-for", "--or", "--exclude", "--mirror", "--first-move", "--length",
                  "--last-move", "--move-numbering", "--records"}
ALLOWED_FLAGS = {"--ignore-colours", "--ignore-colors", "--wins-only", "--not", "--text",
                 "--include-variations"}

# Match the actual reader's mandatory/optional members, not merely suffixes
# occurring somewhere in the same directory. Include annotations and optional
# wide offsets: a different file of the same extension is not the same source.
MEMBERS = {
    ".cbh": (
        {".cbh", ".cbg", ".cba", ".cbp", ".cbt", ".cbc", ".cbs"},
        {".cbj", ".cbe", ".flags", ".cbtt", ".cbl"},
    ),
    ".2cbh": (
        {".2cbh", ".2cbg", ".2lid"},
        {".2cba", ".2lgd", ".2lcd"},
    ),
}


def validate_members(dataset):
    db = Path(dataset["db"])
    suffix = db.suffix.lower()
    role = dataset["role"]
    if suffix not in MEMBERS or (role == "classic" and suffix != ".cbh") or (role == "native" and suffix != ".2cbh"):
        raise ValueError("database generation does not match manifest role")
    if not db.is_absolute() or not db.is_file():
        raise ValueError("missing private database header")
    mandatory, optional = MEMBERS[suffix]
    stem = db.stem.lower()
    siblings = {}
    for entry in db.parent.iterdir():
        ext = entry.suffix.lower()
        if entry.stem.lower() == stem and ext in mandatory | optional:
            if ext in siblings:
                raise ValueError("ambiguous case-insensitive database members")
            siblings[ext] = entry
    if not mandatory.issubset(siblings):
        raise ValueError("missing mandatory database member")
    declared = {}
    for member in dataset["members"]:
        path = Path(member["path"])
        ext = path.suffix.lower()
        if not path.is_absolute() or path.parent != db.parent or path.stem.lower() != stem:
            raise ValueError("source member is not a sibling of the selected database")
        if ext in declared:
            raise ValueError("duplicate source member extension")
        if ext in mandatory | optional and path != siblings.get(ext):
            raise ValueError("manifest source member does not match reader member")
        if not path.is_file() or sha256(path) != member["sha256"]:
            raise ValueError("source member missing or changed")
        declared[ext] = path
    if not set(siblings).issubset(declared) or declared.get(suffix) != db:
        raise ValueError("missing fingerprint for an actual mandatory or present optional member")



def sha256(path):
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def validate_args(flags):
    if not isinstance(flags, list) or not all(isinstance(flag, str) for flag in flags):
        raise ValueError("manifest arguments must be a list of strings")
    i = 0
    while i < len(flags):
        if flags[i] in ALLOWED_FLAGS:
            i += 1
        elif flags[i] in ALLOWED_VALUES and i + 1 < len(flags) and not flags[i + 1].startswith("--"):
            i += 2
        else:
            raise ValueError("manifest contains unsupported or execution-related arguments")


def compare_membership(actual, expected, records, sample_limit=32):
    """Merge two ordered ID streams in bounded memory; stream SHA-256 of exact
    missing and extra physical-ID streams alongside bounded samples."""
    valid = True

    def ordered(lines):
        nonlocal valid
        previous = 0
        for line in lines:
            value = int(line.strip())
            if not previous < value <= records:
                valid = False
            previous = value
            yield value

    left, right = iter(ordered(actual)), iter(ordered(expected))
    a, e = next(left, None), next(right, None)
    count = reference_count = missing = extra = 0
    missing_sample, extra_sample = [], []
    missing_hash, extra_hash = hashlib.sha256(), hashlib.sha256()
    while a is not None or e is not None:
        if a is not None and (e is None or a < e):
            count += 1
            extra += 1
            extra_hash.update(f"{a}\n".encode("ascii"))
            if len(extra_sample) < sample_limit:
                extra_sample.append(a)
            a = next(left, None)
        elif e is not None and (a is None or e < a):
            reference_count += 1
            missing += 1
            missing_hash.update(f"{e}\n".encode("ascii"))
            if len(missing_sample) < sample_limit:
                missing_sample.append(e)
            e = next(right, None)
        else:
            count += 1
            reference_count += 1
            a, e = next(left, None), next(right, None)
    return dict(count=count, reference_count=reference_count, missing=missing, extra=extra,
                missing_sha256=missing_hash.hexdigest(), extra_sha256=extra_hash.hexdigest(),
                missing_sample=missing_sample, extra_sample=extra_sample, ordered=valid)


def validate_accountability(acc, manifest_dir, case_name):
    """Validate Gate B accountability metadata and bind it to the evidence file."""
    if not isinstance(acc, dict):
        raise ValueError(f"missing accountability record for case {case_name}")
    ev_rel = acc.get("evidence_file")
    if not isinstance(ev_rel, str) or Path(ev_rel).is_absolute():
        raise ValueError(f"evidence_file must be a relative path for {case_name}")
    ev_path = (manifest_dir / ev_rel).resolve()
    if sha256(ev_path) != acc.get("evidence_sha256"):
        raise ValueError(f"accountability evidence fingerprint mismatch for {case_name}")
    for key in ("missing_sha256", "extra_sha256"):
        val = acc.get(key)
        if not isinstance(val, str) or len(val) != 64:
            raise ValueError(f"invalid {key} for {case_name}")
    for key in ("missing_categories", "extra_categories"):
        cats = acc.get(key)
        if not isinstance(cats, dict) or any(type(v) is not int or v < 0 for v in cats.values()):
            raise ValueError(f"invalid {key} for {case_name}")
    ev_data = json.loads(ev_path.read_text(encoding="utf-8"))
    ev_case = ev_data.get(case_name)
    if not isinstance(ev_case, dict):
        raise ValueError(f"evidence file missing case {case_name}")
    if (ev_case.get("missing_sha256") != acc["missing_sha256"]
            or ev_case.get("extra_sha256") != acc["extra_sha256"]
            or ev_case.get("missing") != acc.get("expected_missing_accounted")
            or ev_case.get("extra") != acc.get("expected_extra_accounted")
            or ev_case.get("missing_categories") != acc["missing_categories"]
            or ev_case.get("extra_categories") != acc["extra_categories"]
            or ev_case.get("disjoint_verified") is not True
            or ev_case.get("cbvault_defects") != acc.get("cbvault_defects")
            or ev_case.get("unexplained") != acc.get("unexplained")):
        raise ValueError(f"accountability record does not match bound evidence for {case_name}")


def run_case(cli, db, case, manifest_dir, threads, mode, expected_records, gate_mode="canonical"):
    flags = case["args"]
    validate_args(flags)
    reference = (manifest_dir / case["ids_file"]).resolve()
    if sha256(reference) != case["ids_sha256"]:
        raise ValueError("reference ID fingerprint mismatch")
    if gate_mode == "accountability":
        validate_accountability(case.get("accountability"), manifest_dir, case["name"])
    command = [str(cli), "search", str(db), *flags, "--threads", str(threads), "--ids-only", "--limit", "0"]
    if mode == "positioned":
        command += ["--no-mmap"]
    env = dict(os.environ)
    env.pop("CBVAULT_NO_MMAP", None)
    env.pop("CBVAULT_MMAP", None)
    with tempfile.TemporaryFile(mode="w+t", encoding="utf-8") as err, reference.open(encoding="utf-8") as gold:
        proc = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=err, text=True, env=env)
        try:
            membership = compare_membership(proc.stdout, gold, expected_records)
        except BaseException:
            proc.kill()
            proc.wait()
            raise
        finally:
            proc.stdout.close()
        code = proc.wait()
        err.seek(0)
        stats = json.loads(err.read())
    base_ok = (code == 0 and membership["ordered"] and stats["complete"] is True
               and membership["count"] == stats["matches"]
               and membership["reference_count"] == case["expected_count"]
               and stats["records"] == expected_records
               and stats["failed"] == case.get("expected_failed", 0))
    if gate_mode == "accountability":
        acc = case["accountability"]
        miss_sum = sum(acc["missing_categories"].values())
        extra_sum = sum(acc["extra_categories"].values())
        passed = (base_ok
                  and acc.get("disjoint_verified") is True
                  and acc.get("cbvault_defects") == 0
                  and acc.get("unexplained") == 0
                  and acc.get("expected_missing_accounted") == membership["missing"]
                  and acc.get("expected_extra_accounted") == membership["extra"]
                  and acc["missing_sha256"] == membership["missing_sha256"]
                  and acc["extra_sha256"] == membership["extra_sha256"]
                  and miss_sum == membership["missing"]
                  and extra_sum == membership["extra"])
        return dict(case=case["name"], mode=mode, threads=threads, **membership,
                    accountability=acc, stats=stats, passed=passed)
    passed = base_ok and not membership["missing"] and not membership["extra"]
    return dict(case=case["name"], mode=mode, threads=threads, **membership, stats=stats, passed=passed)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--manifest", required=True, type=Path)
    p.add_argument("--cli", required=True, type=Path)
    p.add_argument("--report", required=True, type=Path)
    p.add_argument("--position-only", action="store_true",
                   help="Diagnostic subset: run only position cases from independently mapped datasets")
    p.add_argument("--gate", choices=["canonical", "accountability"], default="canonical",
                   help="Gate A (canonical: exact 0-diff vs independent oracle) or Gate B (accountability: 100%% audited discrepancy proof vs raw ChessBase)")
    args = p.parse_args()
    if not args.manifest.is_absolute() or not args.report.is_absolute():
        p.error("use absolute private paths")
    m = json.loads(args.manifest.read_text())
    valid_oracles = {"independent-chessbase"} if args.gate == "accountability" else {"independent-chessbase", "independent-canonical"}
    if m.get("schema") != 1 or m.get("oracle") not in valid_oracles:
        p.error(f"manifest must declare valid independent oracle provenance for gate {args.gate}")
    datasets = m["datasets"]
    by_role = {d["role"]: d for d in datasets}
    roles = {"classic", "native", "special"}
    if len(by_role) != len(datasets) or not by_role or not set(by_role).issubset(roles):
        p.error("invalid or duplicate source roles")
    if not args.position_only and set(by_role) != roles:
        p.error("manifest requires classic, native and special source sets")
    # Existing private acceptance and query acceptance must use identical main databases.
    for role, variable in [("classic", "CBVAULT_TEST_DB"), ("native", "CBVAULT_TEST_DB_2CBH")]:
        if role not in by_role:
            continue
        path = Path(os.environ[variable]).resolve()
        suffix = ".cbh" if role == "classic" else ".2cbh"
        header = path if path.suffix.lower() == suffix else Path(str(path) + suffix)
        if Path(by_role[role]["db"]).resolve() != header.resolve():
            p.error("query manifest source does not match existing private acceptance")
    results = []
    report = {"schema": 1,
              "gate": args.gate,
              "scope": "private position diagnostic" if args.position_only else "private membership gate (not performance gate)",
              "passed": False, "results": results}
    try:
        for dataset in datasets:
            db = Path(dataset["db"])
            validate_members(dataset)
            cases = dataset["cases"]
            names = {c["name"] for c in cases}
            if len(names) != len(cases):
                raise ValueError("duplicate case names")
            coverage = {k for c in cases for k in c["covers"]}
            required = REQUIRED | (NATIVE if dataset["role"] == "native" else set()) if dataset["role"] != "special" else {"mate","stalemate","check","chess960","custom_setup","corrupt"}
            if args.position_only:
                cases = [case for case in cases if set(case["args"]) & {"--look-for", "--or", "--exclude"}]
                if not cases:
                    raise ValueError(f"no position cases for {dataset['role']}")
                dataset["cases"] = cases
            elif not required.issubset(coverage):
                raise ValueError(f"missing cases for {dataset['role']}: {sorted(required-coverage)}")
            if not dataset.get("reference_revision") or not dataset.get("id_mapping"):
                raise ValueError("missing independent oracle revision/ID mapping")
            n = dataset["records"]
            if type(n) is not int or not 0 < n <= 0xffffffff:
                raise ValueError("invalid physical record count")
            for case in cases:
                validate_args(case["args"])
                if not isinstance(case["name"], str) or not case["name"].strip():
                    raise ValueError("invalid case name")
                if Path(case["ids_file"]).is_absolute():
                    raise ValueError("reference IDs must use a relative path")
                count = case["expected_count"]
                failed = case.get("expected_failed", 0)
                if type(count) is not int or type(failed) is not int or min(count, failed) < 0 or count + failed > n:
                    raise ValueError("invalid expected membership or failure count")
                ref = (args.manifest.parent / case["ids_file"]).resolve()
                if sha256(ref) != case["ids_sha256"]:
                    raise ValueError("reference ID fingerprint mismatch")
        # Validate all source and case metadata before any expensive searches.
        for dataset in datasets:
            db = Path(dataset["db"])
            n = dataset["records"]
            cases = dataset["cases"]
            for mode in ("mapped", "positioned"):
                for threads in sorted({1,4,min(10,os.cpu_count() or 1)}):
                    for case in cases:
                        row = run_case(args.cli.resolve(), db, case, args.manifest.parent, threads, mode, n, args.gate)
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
