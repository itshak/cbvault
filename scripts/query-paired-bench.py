#!/usr/bin/env python3
"""Paired synthetic query benchmarks. No commercial assets; fail on mismatching IDs/counters.
A = original PR; B = identity-corrected pre-integration v0.3; C = current checkout.
This is the generated header/query subset of the acceptance gates, not private acceptance.
"""
import argparse
import contextlib
import json
import math
import os
import pathlib
import platform
import shutil
import statistics
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
A = "4cd5bb5cf8963799debacb8ca52d3e38f1823929"
B = "e823067c7665ad5270036ac9c5528031ad24c3cd"
EXAMPLES = "crates/cbvault/examples"
QUERY = "query_acceptance_workload"
BRIDGE = "query_bridge_workload"
FIXTURE = "query_acceptance_fixture"
RESOURCES = "query_resources"


def git(*args):
    return subprocess.check_output(["git", "-C", str(ROOT), *args], text=True).strip()


def build(repo, target, names):
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), CARGO_INCREMENTAL="0")
    subprocess.run(["cargo", "build", "--locked", "--release", "-p", "cbvault",
                    *[x for name in names for x in ("--example", name)]], cwd=repo, env=env, check=True)
    return {name: target / "release" / "examples" / (name + (".exe" if os.name == "nt" else "")) for name in names}


class WorkloadError(RuntimeError):
    pass


@contextlib.contextmanager
def worker(binary, path, threads, n, mode):
    env = dict(os.environ)
    env.pop("CBVAULT_NO_MMAP", None)
    env.pop("CBVAULT_MMAP", None)
    if mode == "positioned":
        env["CBVAULT_NO_MMAP"] = "1"
    proc = subprocess.Popen([str(binary), str(path), str(threads), str(n)], env=env,
                            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
    def run(case):
        proc.stdin.write(case + "\n")
        proc.stdin.flush()
        line = proc.stdout.readline().strip().split("\t")
        if len(line) >= 3 and line[:2] == ["ERROR", case]:
            raise WorkloadError("\t".join(line[2:]))
        if len(line) < 4 or line[0] != case:
            raise RuntimeError(f"{binary}: failed or malformed result for {case}: {line}")
        return int(line[1]), line[2:]
    try:
        yield run
    finally:
        proc.stdin.close()
        try:
            proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
        if proc.returncode != 0:
            raise RuntimeError(f"worker {binary} exited {proc.returncode}")


def compare(pair, cases, args, threshold, metadata, results):
    left, right = pair
    for case in cases:
        ref, new, expected = [], [], None
        # A is known to require a mapped classic namebase. Do not invent a
        # performance ratio when the original cannot execute an operation.
        unsupported = None
        for sample in range(args.warmups + args.samples):
            order = (left, right) if sample % 2 == 0 else (right, left)
            measured = {}
            for fn in order:
                if fn is left and unsupported is not None:
                    continue
                try:
                    measured[fn] = fn(case)
                except WorkloadError as exc:
                    eligible = (
                        fn is left and sample == 0 and metadata["baseline"] == "A"
                        and metadata["format"] == "classic" and metadata["mode"] == "positioned"
                        and ((case in {"empty","name","name_changed","event","combined"} and "an entity name is borrowed from the memory map" in str(exc))
                             or (case == "mate" and str(exc).startswith("replay failures:")))
                    )
                    if not eligible:
                        raise
                    # Avoid recording absolute private/temp paths from error text.
                    unsupported = "original PR requires mapped classic names" if case != "mate" else "original PR positioned replay fails"
            b = measured[right]
            if unsupported is None:
                a = measured[left]
                if a[1] != b[1]:
                    raise RuntimeError(f"non-equivalent results {metadata} {case}: {a[1]} vs {b[1]}")
            if expected is not None and b[1] != expected:
                raise RuntimeError(f"non-deterministic result {metadata} {case}")
            expected = b[1]
            if sample >= args.warmups:
                new.append(b[0])
                if unsupported is None:
                    ref.append(a[0])
        if unsupported is not None:
            row = dict(metadata, case=case, fingerprint=expected, candidate_ns=new,
                       comparison="baseline unsupported", reason=unsupported, passed=True)
            results.append(row)
            print(f"{metadata} {case:13} candidate oracle PASS; A unsupported: {unsupported}", flush=True)
            continue
        median_ratio = statistics.median(new) / statistics.median(ref)
        p95 = lambda values: sorted(values)[math.ceil(.95 * len(values)) - 1]
        p95_ratio = p95(new) / p95(ref)
        row = dict(metadata, case=case, fingerprint=expected, baseline_ns=ref, candidate_ns=new,
                   median_ratio=median_ratio, p95_ratio=p95_ratio,
                   comparison="equivalent", passed=median_ratio <= threshold[0] and p95_ratio <= threshold[1])
        results.append(row)
        print(f"{metadata} {case:13} {median_ratio:6.3f}x p95 {p95_ratio:6.3f}x {'PASS' if row['passed'] else 'FAIL'}", flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--sizes", default="20000,100000,1000000")
    p.add_argument("--threads", default="1,4")
    p.add_argument("--modes", default="mapped,positioned")
    p.add_argument("--formats", default="classic,native")
    p.add_argument("--samples", type=int, default=7)
    p.add_argument("--warmups", type=int, default=2)
    p.add_argument("--report", required=True, type=pathlib.Path)
    p.add_argument("--diagnostic", action="store_true", help="report without claiming an acceptance pass")
    p.add_argument("--smoke", action="store_true", help="gate the 20k cross-platform representative subset")
    p.add_argument("--build-cache", type=pathlib.Path, help="optional local target cache outside the repository")
    p.add_argument("--resources", action="store_true", help="run page-heap and cancellation resource gates")
    args = p.parse_args()
    if args.samples < 7 or args.warmups < 2:
        if not args.diagnostic:
            p.error("acceptance requires >=7 measured and >=2 warmup samples")
    if not (args.diagnostic or args.smoke) and (args.sizes != "20000,100000,1000000" or args.threads != "1,4" or args.modes != "mapped,positioned" or args.formats != "classic,native"):
        p.error("reduced coverage requires --diagnostic")
    if args.smoke and (args.sizes != "20000" or args.threads != "1,4" or args.modes != "mapped,positioned" or args.formats != "classic,native"):
        p.error("smoke requires 20k, both formats and modes, 1/4 workers")
    result = []
    resources = []
    report = dict(scope="synthetic query/bridge subset only", diagnostic=args.diagnostic, smoke=args.smoke,
                  baseline_a=A, baseline_b=B, candidate=git("rev-parse","HEAD"),
                  dirty=git("status","--porcelain"), os=platform.platform(), cpu=platform.processor(),
                  rustc=subprocess.check_output(["rustc","--version"],text=True).strip(), results=result, resources=resources)
    if report["dirty"] and not args.diagnostic:
        p.error("acceptance requires a clean committed candidate")
    args.report.parent.mkdir(parents=True,exist_ok=True)
    try:
        with tempfile.TemporaryDirectory(prefix="cbvault-query-paired-") as temp:
            temp = pathlib.Path(temp)
            target_root = args.build_cache.resolve() if args.build_cache else temp
            with contextlib.ExitStack() as stack:
                # Pin original PR commit even after rewriting development history.
                for ref, fetch in [(A,"pull/9/head"), (B,"integration/api-v03-board96-final")]:
                    try:
                        git("cat-file","-e",ref+"^{commit}")
                    except subprocess.CalledProcessError:
                        git("fetch","--no-tags","origin",fetch)
                    git("cat-file","-e",ref+"^{commit}")
                binaries = {}
                for label, ref, names in [("A",A,[QUERY]), ("B",B,[BRIDGE])]:
                    wt=temp/label
                    git("worktree","add","--detach",str(wt),ref)
                    stack.callback(lambda path=wt: git("worktree","remove","--force",str(path)))
                    for name in names:
                        shutil.copyfile(ROOT/EXAMPLES/(name+".rs"),wt/EXAMPLES/(name+".rs"))
                    binaries[label]=build(wt,target_root/("target-"+label),names)
                binaries["C"]=build(ROOT,target_root/"target-C",[QUERY,BRIDGE,FIXTURE] + ([RESOURCES] if args.resources else []))
                for fmt in args.formats.split(","):
                    for n in map(int,args.sizes.split(",")):
                        path=pathlib.Path(subprocess.check_output([str(binaries["C"][FIXTURE]),fmt,str(n)],text=True).strip())
                        try:
                            for mode in args.modes.split(","):
                                if args.resources and n >= 100000:
                                    output = subprocess.check_output([str(binaries["C"][RESOURCES]), str(path), str(n), mode], text=True)
                                    resources.append(dict(format=fmt, records=n, mode=mode, measurements=output.splitlines()))
                                    print(output, end="", flush=True)
                                for threads in map(int,args.threads.split(",")):
                                    meta=dict(format=fmt,records=n,mode=mode,threads=threads)
                                    with worker(binaries["A"][QUERY],path,threads,n,mode) as a, worker(binaries["C"][QUERY],path,threads,n,mode) as c:
                                        compare((a,c),["all","empty","elo","name","name_changed","event","combined","mate"],args,(1.10,1.25),dict(meta,baseline="A"),result)
                                    with worker(binaries["B"][BRIDGE],path,threads,n,mode) as b, worker(binaries["C"][BRIDGE],path,threads,n,mode) as c:
                                        compare((b,c),["bridge_ids","bridge_page"],args,(1.10,1.25),dict(meta,baseline="B"),result)
                        finally:
                            shutil.rmtree(path.parent)
        report["completed"] = True
        report["passed"] = not args.diagnostic and bool(result) and all(r["passed"] for r in result)
    except Exception as exc:
        report["completed"] = False
        report["passed"] = False
        report["error"] = str(exc)
        raise
    finally:
        args.report.write_text(json.dumps(report,indent=2)+"\n")
    if not args.diagnostic and not report["passed"]:
        raise SystemExit("paired performance gate failed")


if __name__ == "__main__":
    main()
