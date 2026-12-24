#!/usr/bin/env python3
"""Deterministic non-publishing registry pin transition for CBVault (0.8.0)."""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import urllib.request
from pathlib import Path

PUBLIC_CRATES = ["cbvault-format", "cbvault-chess", "cbvault", "cbvault-cli"]
EXCLUDED_CRATES = ["cbvault-fixtures"]
PGNV_CRATES = ["pgnvault-core", "pgnvault-driver"]


def fetch_crates_io_sha256(crate: str, version: str) -> str:
    req = urllib.request.Request(
        f"https://crates.io/api/v1/crates/{crate}/{version}",
        headers={"User-Agent": "cbvault-transition (https://github.com/itshak/cbvault)"},
    )
    with urllib.request.urlopen(req, timeout=20) as resp:
        data = json.loads(resp.read().decode())
    ver_obj = data.get("version") or {}
    checksum = ver_obj.get("checksum")
    if not checksum:
        raise RuntimeError(f"Missing checksum in crates.io response for {crate} {version}")
    return checksum


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo-root", type=Path, default=Path("."))
    parser.add_argument("--pgnvault-version", default="0.1.0")
    parser.add_argument("--apply-manifests", action="store_true", help="Replace git pins with exact registry pins")
    parser.add_argument("--update-lockfile", action="store_true", help="Run cargo update for pgnvault-* after registry publish")
    parser.add_argument("--verify-registry", action="store_true", help="Verify published pgnvault-* checksums on crates.io")
    parser.add_argument("--report", type=Path, required=True)
    args = parser.parse_args()

    repo_root = args.repo_root.resolve()
    cargo_toml = repo_root / "Cargo.toml"
    content = cargo_toml.read_text()

    git_pin_re = re.compile(
        r'pgnvault-(?:core|driver)\s*=\s*\{[^}]*git\s*=\s*"https://github\.com/forceply/pgnvault"[^}]*\}'
    )
    has_git_pins = bool(git_pin_re.search(content))

    if args.apply_manifests:
        new_content = re.sub(
            r'(pgnvault-core\s*=\s*)\{[^}]*\}',
            rf'\1{{ version = "={args.pgnvault_version}" }}',
            content,
        )
        new_content = re.sub(
            r'(pgnvault-driver\s*=\s*)\{[^}]*\}',
            rf'\1{{ version = "={args.pgnvault_version}" }}',
            new_content,
        )
        cargo_toml.write_text(new_content)
        content = new_content
        has_git_pins = bool(git_pin_re.search(content))

    checksums: dict[str, str] = {}
    registry_check_error: str | None = None
    if args.verify_registry:
        try:
            for crate in PGNV_CRATES:
                checksums[crate] = fetch_crates_io_sha256(crate, args.pgnvault_version)
        except Exception as exc:
            registry_check_error = str(exc)

    if args.update_lockfile:
        if has_git_pins:
            raise RuntimeError("Cannot update registry lockfile while git pins remain in Cargo.toml")
        subprocess.check_call(
            ["cargo", "update", "-p", "pgnvault-core", "-p", "pgnvault-driver"],
            cwd=repo_root,
        )

    report = {
        "mode": "transition_check",
        "repo": "itshak/cbvault",
        "pgnvault_version": args.pgnvault_version,
        "has_git_pins_remaining": has_git_pins,
        "applied_manifests": args.apply_manifests,
        "updated_lockfile": args.update_lockfile,
        "public_crates": PUBLIC_CRATES,
        "excluded_crates": EXCLUDED_CRATES,
        "registry_checksums": checksums,
        "registry_check_error": registry_check_error,
        "ready_for_registry_lock": (not has_git_pins) and (registry_check_error is None if args.verify_registry else False),
    }
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))
    if args.verify_registry and registry_check_error is not None:
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
