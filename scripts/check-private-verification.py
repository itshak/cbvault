#!/usr/bin/env python3
"""Validate complete Mega 2025/2026 acceptance reports, not just exit codes."""
import json
import pathlib
import re
import sys

EXPECTED = {
    "classic": (11151119, 11149379, 883141297),
    "native": (11743083, 11740854, 933185514),
}
CLASSIC_DIAGNOSTICS = {
    489834: "Chess960 game without a start position",
    3079389: "no Queen number 2",
    3079410: "encoding mode 1 is not supported",
    7168922: "tree not terminated",
    8076798: "encoding mode 1 is not supported",
}


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def check(report, kind, status):
    actual = tuple(report[k] for k in ("records", "games", "all_plies"))
    require(actual == EXPECTED[kind], f"{kind}: unexpected full counts {actual}")
    items = report["failure_items"]
    failed = report["failed"]
    if kind == "native":
        require(status == 0 and failed == 0 and not items, "native verification failed")
    else:
        require(status != 0 and failed == 5 and len(items) == 5, "classic reference failure count changed")
        found = {}
        for item in items:
            match = re.search(r"game (\d+):", item)
            require(match is not None, f"unexpected failure format: {item}")
            rid = int(match.group(1))
            require(rid in CLASSIC_DIAGNOSTICS and rid not in found, f"unexpected record: {rid}")
            require(CLASSIC_DIAGNOSTICS[rid] in item, f"changed failure diagnostic at {rid}")
            found[rid] = item
        require(set(found) == set(CLASSIC_DIAGNOSTICS), "classic failure IDs changed")
    # Timing fields are intentionally excluded from deterministic parity.
    return {k: v for k, v in report.items()
            if k not in ("seconds", "records_per_second", "plies_per_second")}


def main(root):
    for kind in EXPECTED:
        reference = None
        for mode in ("mapped", "positioned"):
            for workers in (1, 4):
                stem = root / f"{kind}-{mode}-{workers}"
                data = json.loads(stem.with_suffix(".json").read_text())
                status = int(stem.with_suffix(".exit").read_text())
                signature = check(data, kind, status)
                if reference is None:
                    reference = signature
                require(signature == reference, f"{stem.name}: verification results differ across modes/workers")
                print(f"{stem.name}: full counts and expected diagnostics verified")
    print("Private verification gate: PASS (known classic failures remain explicitly reported)")


if __name__ == "__main__":
    try:
        main(pathlib.Path(sys.argv[1]))
    except (OSError, ValueError, KeyError, TypeError) as exc:
        sys.exit(f"Private verification gate: FAIL: {exc}")
