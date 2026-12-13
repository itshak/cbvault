#!/usr/bin/env python3
"""Real API/CLI negative controls on a disposable worktree, not production."""
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

root = Path(sys.argv[1]).resolve()
scripts = root / "scripts/contributor-contract"
consumer = [sys.executable, str(scripts / "consumer.py"), "--fixture-source",
            str(scripts / "consumer.rs"), "--check-only"]
toolchain = "1.88.0"
with tempfile.TemporaryDirectory(prefix="cbvault-negative-") as tmp:
    mutant = Path(tmp) / "checkout"
    subprocess.run(["git", "worktree", "add", "--detach", str(mutant), "HEAD"], cwd=root, check=True)
    try:
        cmd = consumer + ["--source", str(mutant)]
        cli = ["cargo", "+" + toolchain, "test", "--locked", "-p", "cbvault-cli",
               "--test", "cli_search", "search_options_reach_the_query", "--", "--exact"]
        # Prove positive controls in the same environment before mutation.
        subprocess.run(cmd, check=True)
        subprocess.run(cli, cwd=mutant, check=True)

        def reject(name, file, before, after, command, expected):
            path = mutant / file
            original = path.read_text()
            assert original.count(before) == 1, (name, "mutation target changed")
            path.write_text(original.replace(before, after, 1))
            try:
                result = subprocess.run(command, cwd=mutant, text=True,
                                        stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
                print(f"===== {name}: exit {result.returncode} =====", flush=True)
                print(result.stdout, flush=True)
                assert result.returncode != 0, (name, "undetected")
                assert all(re.search(pattern, result.stdout) for pattern in expected), (
                    name, "wrong failure reason")
            finally:
                path.write_text(original)

        reject("removed public re-export", "crates/cbvault/src/lib.rs",
               "pub use bridge::stem_of;", "", cmd,
               [r"E0432", r"stem_of"])
        reject("tightened generic bound", "crates/cbvault/src/bridge/mod.rs",
               "pub fn generation_of(path: impl AsRef<Path>)",
               "pub fn generation_of(path: impl AsRef<Path> + Copy)", cmd,
               [r"E0277", r"PathBuf", r"Copy"])
        reject("breaking trait change", "crates/cbvault/src/bridge/sink.rs",
               "pub trait GameSink {",
               "pub trait GameSink {\n    /// Negative-control required method.\n    fn required_for_negative_control(&self);",
               cmd, [r"E0046", r"required_for_negative_control"])
        reject("changed CLI JSON", "crates/cbvault-cli/src/search.rs",
               r'{{\"matches\":{},\"records\":{},\"replayed\"',
               r'{{\"changed_matches\":{},\"records\":{},\"replayed\"',
               cli, [r"search_options_reach_the_query.*FAILED", r"changed_matches"])
    finally:
        subprocess.run(["git", "worktree", "remove", "--force", str(mutant)], cwd=root, check=True)
