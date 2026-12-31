#!/usr/bin/env python3
"""Verify normalized CBVault archives and build independent consumers.

The four CBVault packages are not yet published, so the temporary consumer
patches them to their extracted archive contents. Upstream packages normally
resolve from crates.io; explicit development archives may be supplied for a
pre-publication rehearsal, which is not a registry-only acceptance receipt.
No uploads or credentials are used.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
NAMES = ("cbvault-format", "cbvault-chess", "cbvault", "cbvault-cli")
N = 256

def command(args, cwd, env, capture=False):
    return subprocess.run(args, cwd=cwd, env=env, check=True,
                          stdout=subprocess.PIPE if capture else None,
                          text=True).stdout

def extract(archive, dest):
    with tarfile.open(archive, "r:gz") as tf:
        for member in tf.getmembers():
            parts = Path(member.name).parts
            if not parts or parts[0] != archive.name.removesuffix(".crate") or ".." in parts:
                raise ValueError(f"invalid package path: {member.name}")
            if not (member.isfile() or member.isdir()):
                raise ValueError(f"unexpected archive member: {member.name}")
        tf.extractall(dest, filter="data")
    package = dest / archive.name.removesuffix(".crate")
    manifest = tomllib.loads((package / "Cargo.toml").read_text())
    assert manifest["package"]["license"] == "MIT", archive
    assert (package / "LICENSE").is_file(), archive
    if manifest["package"]["name"] in NAMES:
        for notice in ("LICENSE", "LICENSE.oschess-cb-bridge", "LICENSE.cbh2pgn", "THIRD_PARTY_NOTICES.md"):
            assert (package / notice).read_bytes() == (ROOT / notice).read_bytes(), (archive, notice)
    assert (package / "Cargo.lock").is_file(), archive
    for key in ("dependencies", "dev-dependencies", "build-dependencies"):
        for v in manifest.get(key, {}).values():
            assert not isinstance(v, dict) or not ({"git", "path"} & v.keys()), archive
    assert "patch" not in manifest, archive
    for key in ("dependencies", "dev-dependencies", "build-dependencies"):
        assert "cbvault-fixtures" not in manifest.get(key, {}), archive
    return package, manifest["package"]["name"], manifest["package"]["version"]

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--archives", type=Path, required=True)
    p.add_argument("--version", required=True)
    p.add_argument("--chessdb", default="0.5.0")
    p.add_argument("--chessdb-exec", default="0.5.0")
    p.add_argument("--gigachess", default="0.6.0")
    p.add_argument("--upstream-archive", action="append", type=Path, default=[])
    p.add_argument("--revision", help="Require matching embedded VCS SHA for CBVault archives")
    p.add_argument("--report", type=Path, required=True)
    a = p.parse_args()
    report = {"version": a.version, "revision": a.revision,
              "mode": "development-upstream-archives" if a.upstream_archive else "registry-upstream",
              "packages": [], "passed": False}
    expected_versions = {**dict.fromkeys(NAMES, a.version),
                         "chessdb": a.chessdb, "chessdb-exec": a.chessdb_exec, "gigachess": a.gigachess}
    try:
        with tempfile.TemporaryDirectory(prefix="cbvault-package-consumer-") as tmp:
            t = Path(tmp)
            unpacked = t / "unpacked"
            unpacked.mkdir()
            paths = {}
            archives = [a.archives / f"{n}-{a.version}.crate" for n in NAMES] + a.upstream_archive
            for archive in archives:
                path, name, version = extract(archive, unpacked)
                assert name not in paths and expected_versions.get(name) == version, (name, version)
                paths[name] = path
                vcs = path / ".cargo_vcs_info.json"
                sha = json.loads(vcs.read_text())["git"]["sha1"] if vcs.exists() else None
                if a.revision and name in NAMES:
                    assert sha == a.revision, (name, sha, a.revision)
                license_files = {f: hashlib.sha256((path / f).read_bytes()).hexdigest()
                                 for f in ("LICENSE", "LICENSE.oschess-cb-bridge", "LICENSE.cbh2pgn", "THIRD_PARTY_NOTICES.md")
                                 if (path / f).is_file()}
                report["packages"].append({"name": name, "version": version, "source_sha": sha, "license_files": license_files,
                    "sha256": hashlib.sha256(archive.read_bytes()).hexdigest(), "bytes": archive.stat().st_size})
            env = dict(os.environ, CARGO_INCREMENTAL="0", CARGO_PROFILE_DEV_DEBUG="0")
            env["TMPDIR"] = str(t)
            # Reuse one target directory for both independent consumers.
            env["CARGO_TARGET_DIR"] = str(t / "target")
            config = t / "patches.toml"
            config.write_text("[patch.crates-io]\n" + "".join(
                f'{name} = {{ path = {json.dumps(str(path))} }}\n' for name, path in sorted(paths.items())))
            consumer = t / "consumer"
            (consumer / "src").mkdir(parents=True)
            (consumer / "Cargo.toml").write_text(
                '[package]\nname = "cbvault-archive-consumer"\nversion = "0.0.0"\nedition = "2024"\nrust-version = "1.88"\n'
                f'[dependencies]\ncbvault = "={a.version}"\nchessdb = "={a.chessdb}"\ngigachess = "={a.gigachess}"\n')
            (consumer / "src/main.rs").write_text(r'''
use cbvault::{bridge::{Database, ReadMode}, query::NativeQuerySession};
use chessdb::{query as q, read::{Database as ReadDatabase, RecordRead}, record::Cancel};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    for path in std::env::args().skip(1) {
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(&path, mode)?;
            let session = NativeQuerySession::new(&db)?;
            let rating = |side| q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Rating {
                side, kind: q::RatingKind::ELO, min: Some(2200), max: None
            }));
            let query = q::Query::new(rating(q::PlayerSide::White).and(rating(q::PlayerSide::Black)));
            let expected: Vec<_> = (0..256u64).filter(|i| i % 103 != 0 && i % 801 >= 100 && (i*7) % 801 >= 100)
                .map(|i| chessdb::GameId(i + 1)).collect();
            let (ids, _) = session.search_ids(&query, q::Cancellation::default())?;
            assert_eq!(ids, expected);
            let page = session.page(&query, &q::PageRequest::new(3)?.with_total(), q::Cancellation::default())?;
            assert_eq!(page.exact_total, Some(expected.len() as u64));
            assert_eq!(page.ids, expected[..3]);
            let cancel = Cancel::default();
            ReadDatabase::read(&db, &cancel, |s| {
                let mut scratch = Default::default();
                let record = s.read_record(expected[0], &mut scratch)?;
                assert_eq!(record, db.playable_record(expected[0], &cancel)?);
                Ok(())
            })?;
            let board = gigachess::Board::startpos();
            let position = q::ExactPosition::from_board(&board);
            let query = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(q::PositionSearch::new(
                q::Expr::atom(q::BoardAtom::Exact(position)),
                q::Window::new(1, 1, 1, chessdb::MoveNumbering::Relative, q::VariationScope::Mainline)?
            )?)));
            assert_eq!(session.count(&query, q::Cancellation::default())?, 253);
        }
    }
    Ok(())
}
''')
            cargo = ["cargo", "--config", str(config)]
            command(cargo + ["generate-lockfile"], consumer, env)
            metadata = json.loads(command(cargo + ["metadata", "--locked", "--format-version", "1"], consumer, env, True))
            for name in ("cbvault", "cbvault-chess", "cbvault-format", "chessdb", "chessdb-exec", "gigachess"):
                found = [x for x in metadata["packages"] if x["name"] == name]
                assert len(found) == 1 and found[0]["version"] == expected_versions[name], (name, found)
                assert (found[0]["source"] is None) == (name in paths), (name, found)
            if a.version in {"0.8.0", "0.9.0", "0.9.1"}:
                pgn = [x for x in metadata["packages"] if x["name"] == "pgnvault-core"]
                assert len(pgn) == 1 and pgn[0]["version"] == "0.2.0"
                assert pgn[0]["source"].startswith("registry+")
                lock = tomllib.loads((consumer / "Cargo.lock").read_text())
                core = [x for x in lock["package"] if x["name"] == "pgnvault-core"]
                assert len(core) == 1 and core[0]["checksum"] == "bb3c861ccdabf4176cfec5f976f4ea2afd76191c7d3e1e6bd4ebe69e9cf1ef96"
                report["pgnvault_core_registry_checksum"] = core[0]["checksum"]
            if a.version in {"0.10.0", "0.10.1"}:
                lock = tomllib.loads((consumer / "Cargo.lock").read_text())
                expected = {"pgnvault-core": ("0.4.1", "eead62be2d818474542d0c86118c09c04bcac3e20fcd31df858c07d11d10998a"),
                            "gigachess": ("0.6.1", "5f9ff3718e0c56f3d515cf0902da08e223bf465470cbab7373160b65adad9e7f")}
                for name, (version, checksum) in expected.items():
                    entries = [x for x in lock["package"] if x["name"] == name]
                    assert len(entries) == 1 and entries[0]["version"] == version and entries[0]["checksum"] == checksum
                    assert entries[0]["source"].startswith("registry+")
                report["pgnvault_core_registry_checksum"] = expected["pgnvault-core"][1]
                report["gigachess_registry_checksum"] = expected["gigachess"][1]
            assert all(x["name"] not in {"cbvault-fixtures", "cbvault-wasm"} for x in metadata["packages"])
            report["consumer_lock_sha256"] = hashlib.sha256((consumer / "Cargo.lock").read_bytes()).hexdigest()
            # Generate deterministic, noncommercial databases from the source
            # workspace. They never enter the package archives.
            fixtures = []
            source_env = dict(env, CARGO_TARGET_DIR=str(t / "fixture-target"))
            for kind in ("classic", "native"):
                fixture = command(["cargo", "run", "--locked", "--quiet", "-p", "cbvault", "--example",
                                   "query_acceptance_fixture", "--", kind, str(N)], ROOT, source_env, True).strip()
                fixtures.append(fixture)
            command(cargo + ["run", "--locked", "--quiet", "--", *fixtures], consumer, env)
            cli = paths["cbvault-cli"]
            # The sibling sources change only in this isolated prepublication
            # lock. The original normalized archive and lock remain unchanged.
            command(cargo + ["generate-lockfile"], cli, env)
            report["cli_consumer_lock_sha256"] = hashlib.sha256((cli / "Cargo.lock").read_bytes()).hexdigest()
            command(cargo + ["build", "--locked", "--bin", "cbvault"], cli, env)
            exe = t / "target" / "debug" / ("cbvault.exe" if os.name == "nt" else "cbvault")
            expected = [i + 1 for i in range(N) if i % 103 != 0 and i % 801 >= 100 and i*7 % 801 >= 100]
            for fixture in fixtures:
                for flags in ([], ["--no-mmap"]):
                    out = json.loads(command([str(exe), "search", fixture, "--threads", "2",
                        "--elo", "2200-", "--elo-mode", "both", "--ids-only", "--limit", "0", "--json", *flags],
                        t, env, True))
                    assert out["complete"] and out["matches"] == len(expected) and out["ids"] == expected, out
            report["fixture_membership"] = len(expected)
            report["passed"] = True
    finally:
        a.report.parent.mkdir(parents=True, exist_ok=True)
        a.report.write_text(json.dumps(report, indent=2) + "\n")

if __name__ == "__main__":
    main()
