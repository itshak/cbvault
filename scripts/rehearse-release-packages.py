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
                report["packages"].append({"name": name, "version": version, "source_sha": sha,
                    "sha256": hashlib.sha256(archive.read_bytes()).hexdigest(), "bytes": archive.stat().st_size})
            env = dict(os.environ, CARGO_INCREMENTAL="0", CARGO_PROFILE_DEV_DEBUG="0")
            env["TMPDIR"] = str(t)
            # Reuse one target directory for both independent consumers.
            env["CARGO_TARGET_DIR"] = str(t / "target")
            config = t / "patches.toml"
            config.write_text("[patch.crates-io]\n" + "".join(
                f'{name} = {{ path = {json.dumps(str(path))} }}\n' for name, path in sorted(paths.items())))
            has_pgnvault = "pgnvault" in tomllib.loads((paths["cbvault"] / "Cargo.toml").read_text()).get("features", {})
            consumer = t / "consumer"
            (consumer / "src").mkdir(parents=True)
            (consumer / "Cargo.toml").write_text(
                '[package]\nname = "cbvault-archive-consumer"\nversion = "0.0.0"\nedition = "2024"\n'
                f'[dependencies]\ncbvault = "={a.version}"\nchessdb = "={a.chessdb}"\ngigachess = "={a.gigachess}"\n'
                + ('[features]\npgnvault = ["cbvault/pgnvault"]\n' if has_pgnvault else ""))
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
            #[cfg(feature = "pgnvault")]
            {
                use cbvault::bridge::GameBuf;
                use cbvault::pgn::PgnExportConfig;
                let mut buf = GameBuf::default();
                let (pgn, _) = db.game_pgn_with_profile_report(
                    expected[0].0 as u32, &mut buf, true, PgnExportConfig::canonical(false)
                )?;
                assert!(pgn.starts_with("[Event ") && pgn.contains("[Result "));
            }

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
            assert all(x["name"] != "cbvault-fixtures" for x in metadata["packages"])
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
            if has_pgnvault:
                feature_meta = json.loads(command(cargo + ["metadata", "--locked", "--format-version", "1",
                    "--features", "pgnvault"], consumer, env, True))
                for name, checksum in {
                    "pgnvault-core": "e41d9b7f9029844266800e18a5a039e016289556a8b0fad33b95e7b843c2477d",
                    "pgnvault-driver": "9649de744d4140169776ea0ae540fecba47154082718bfc0057cd80b43ce7f08",
                }.items():
                    found = [x for x in feature_meta["packages"] if x["name"] == name]
                    assert len(found) == 1 and found[0]["version"] == "0.1.0"
                    assert found[0]["source"].startswith("registry+")
                    resolved = tomllib.loads((consumer / "Cargo.lock").read_text())["package"]
                    assert any(x["name"] == name and x.get("checksum") == checksum for x in resolved)
                command(cargo + ["run", "--locked", "--quiet", "--features", "pgnvault", "--", *fixtures], consumer, env)
                report["pgnvault_feature_consumer"] = "passed"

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
            if has_pgnvault:
                command(cargo + ["build", "--locked", "--bin", "cbvault", "--features", "pgnvault"], cli, env)
                for fixture in fixtures:
                    out = t / "canonical.pgn"
                    res = subprocess.run([str(exe), "pgn", fixture, str(out), "--profile", "canonical",
                        "--threads", "2", "--json"], cwd=t, env=env, check=True, capture_output=True, text=True)
                    stats = json.loads(res.stderr)
                    assert stats["profile"] == "canonical" and stats["games"] > 0 and stats["failures"] == 0
                    assert out.stat().st_size > 0
                    out.unlink()
                report["pgnvault_feature_cli"] = "passed"
            report["fixture_membership"] = len(expected)
            report["passed"] = True
    finally:
        a.report.parent.mkdir(parents=True, exist_ok=True)
        a.report.write_text(json.dumps(report, indent=2) + "\n")

if __name__ == "__main__":
    main()
