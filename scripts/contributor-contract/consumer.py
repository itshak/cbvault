#!/usr/bin/env python3
"""Run a source-based, credential-free external consumer; not registry qualification."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

p = argparse.ArgumentParser()
p.add_argument("--source", type=Path, required=True)
p.add_argument("--fixture-source", type=Path, required=True)
p.add_argument("--toolchain", default="1.88.0")
p.add_argument("--check-only", action="store_true")
a = p.parse_args()
root = a.source.resolve()
fixture = a.fixture_source.resolve()
cargo = ["cargo", "+" + a.toolchain]
raw = (root / "Cargo.toml").read_text()
workspace_version = tomllib.loads(raw)["workspace"]["package"]["version"]
cbvault_crates = ("cbvault", "cbvault-chess", "cbvault-format")
with tempfile.TemporaryDirectory(prefix="cbvault-external-") as tmp:
    consumer = Path(tmp)
    (consumer / "src").mkdir()
    shutil.copyfile(fixture, consumer / "src/main.rs")
    dependencies = "\n".join(
        f'{n} = {{ version = "={workspace_version}", path = {json.dumps(str(root / "crates" / n))} }}'
        for n in cbvault_crates
    )
    # Temporary pre-publication source override is explicit and isolated.
    # Once the foundation is published, the release-source Cargo.toml must
    # have no patch; the external consumer then uses registry-only foundation.
    patch = raw.split("[patch.crates-io]", 1)
    staging = "\n[patch.crates-io]" + patch[1] if len(patch) == 2 else ""
    (consumer / "Cargo.toml").write_text(
        '[package]\nname = "cbvault-external-contract"\nversion = "0.0.0"\n'
        'edition = "2024"\nrust-version = "1.88"\n[workspace]\nresolver = "3"\n'
        '[dependencies]\n' + dependencies + '\nchessdb = "=0.5.0"\ngigachess = "=0.6.1"\n' + staging
    )
    # Reuse resolution from the exact candidate where possible.
    shutil.copyfile(root / "Cargo.lock", consumer / "Cargo.lock")
    subprocess.run(cargo + ["check"], cwd=consumer, check=True)
    subprocess.run(cargo + ["check", "--locked"], cwd=consumer, check=True)
    meta = json.loads(subprocess.check_output(cargo + ["metadata", "--locked", "--format-version", "1"], cwd=consumer))
    for name in cbvault_crates:
        matches = [x for x in meta["packages"] if x["name"] == name]
        assert len(matches) == 1 and matches[0]["version"] == workspace_version and matches[0]["source"] is None, (name, matches)
    for name, version in (("chessdb", "0.5.0"), ("chessdb-exec", "0.5.0"), ("gigachess", "0.6.1")):
        matches = [x for x in meta["packages"] if x["name"] == name]
        assert len(matches) == 1 and matches[0]["version"] == version, (name, matches)
    assert not any(x["name"] == "cbvault-fixtures" for x in meta["packages"])
    if not a.check_only:
        files = [subprocess.check_output(cargo + ["run", "--locked", "--quiet", "-p", "cbvault", "--example",
                 "query_acceptance_fixture", "--", kind, "256"], cwd=root, text=True).strip()
                 for kind in ("classic", "native")]
        subprocess.run(cargo + ["run", "--locked", "--", *files], cwd=consumer, check=True)
