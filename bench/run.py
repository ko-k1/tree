#!/usr/bin/env python3
"""Compare tree-rs against the reference tree command."""

from __future__ import annotations

import argparse
import difflib
import os
import shutil
import statistics
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
DEFAULT_BINARY = REPO / "target" / "release" / "tree"
DEFAULT_CORPUS = Path(__file__).resolve().parent / "corpus"


def command(
    binary: str,
    path: Path,
    jobs: int | None = None,
    extra: tuple[str, ...] = (),
) -> list[str]:
    cmd = [binary]
    if jobs is not None:
        cmd.extend(["-j", str(jobs)])
    cmd.extend(extra)
    cmd.extend(["-n", "--noreport", str(path)])
    return cmd


def run_once(cmd: list[str], env: dict[str, str]) -> float:
    start = time.perf_counter()
    result = subprocess.run(
        cmd,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        env=env,
    )
    elapsed = time.perf_counter() - start
    if result.returncode != 0:
        raise RuntimeError(
            f"command failed ({result.returncode}): {' '.join(cmd)}\n"
            + result.stderr.decode("utf-8", "replace")
        )
    return elapsed


def verify(
    binary: str,
    reference: str,
    path: Path,
    env: dict[str, str],
    jobs: int | None,
    extra: tuple[str, ...],
) -> bool:
    ours = subprocess.run(
        command(binary, path, jobs, extra),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        env=env,
    )
    ref = subprocess.run(
        command(reference, path, extra=extra),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        env=env,
    )
    if ours.returncode != 0 or ref.returncode != 0:
        print(
            f"  verify error: ours={ours.returncode} ref={ref.returncode}",
            file=sys.stderr,
        )
        return False
    if ours.stdout == ref.stdout:
        return True

    ours_text = ours.stdout.decode("utf-8", "replace").splitlines(keepends=True)
    ref_text = ref.stdout.decode("utf-8", "replace").splitlines(keepends=True)
    diff = list(difflib.unified_diff(ref_text, ours_text, fromfile="tree", tofile="tree-rs"))
    print("".join(diff[:30]), file=sys.stderr)
    return False


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=DEFAULT_BINARY)
    parser.add_argument("--reference", default="tree")
    parser.add_argument("--corpus", type=Path, default=DEFAULT_CORPUS)
    parser.add_argument("--iterations", type=int, default=7)
    parser.add_argument("--warmup", type=int, default=2)
    parser.add_argument(
        "--jobs",
        type=int,
        default=None,
        help="worker count passed to tree-rs (default: 1, sequential)",
    )
    parser.add_argument(
        "--tree-arg",
        action="append",
        default=[],
        metavar="ARG",
        help="extra argument passed to both binaries (repeatable)",
    )
    parser.add_argument("--no-verify", action="store_true")
    args = parser.parse_args()
    extra = tuple(args.tree_arg)

    binary = str(args.binary)
    if not args.binary.is_file():
        print(f"missing binary: {binary}; run `cargo build --release`", file=sys.stderr)
        return 2
    if shutil.which(args.reference) is None:
        print(f"missing reference command: {args.reference}", file=sys.stderr)
        return 2
    if args.jobs is not None and args.jobs < 1:
        print("--jobs must be greater than 0", file=sys.stderr)
        return 2

    cases: list[tuple[str, Path]] = []
    for name in ("wide", "deep", "mixed"):
        path = args.corpus / name
        if not path.is_dir():
            print(
                f"missing corpus {path}; run `python3 bench/gen.py --force`",
                file=sys.stderr,
            )
            return 2
        cases.append((name, path))
    if Path("/usr/include").is_dir():
        cases.append(("usr/include", Path("/usr/include")))

    env = dict(os.environ)
    env["LC_ALL"] = "C.UTF-8"
    env.pop("NO_COLOR", None)

    print(f"binary:    {binary}")
    print(f"reference: {shutil.which(args.reference)}")
    jobs = "1 (default)" if args.jobs is None else str(args.jobs)
    print(f"jobs:      {jobs}")
    print(f"extra:     {' '.join(extra) if extra else '(none)'}")
    print(f"iterations: {args.iterations} (warmup {args.warmup})\n")
    print(f"{'case':<14} {'tree-rs ms':>10} {'tree ms':>10} {'speedup':>9} {'verify':>7}")
    print("-" * 56)

    failed = False
    for name, path in cases:
        ok = True
        if not args.no_verify:
            ok = verify(binary, args.reference, path, env, args.jobs, extra)
            failed = failed or not ok

        for _ in range(args.warmup):
            run_once(command(binary, path, args.jobs, extra), env)
            run_once(command(args.reference, path, extra=extra), env)

        ours_times: list[float] = []
        ref_times: list[float] = []
        for i in range(args.iterations):
            if i % 2 == 0:
                ours_times.append(run_once(command(binary, path, args.jobs, extra), env))
                ref_times.append(run_once(command(args.reference, path, extra=extra), env))
            else:
                ref_times.append(run_once(command(args.reference, path, extra=extra), env))
                ours_times.append(run_once(command(binary, path, args.jobs, extra), env))

        ours = statistics.median(ours_times) * 1000
        ref = statistics.median(ref_times) * 1000
        speedup = ref / ours if ours else float("inf")
        print(
            f"{name:<14} {ours:>10.1f} {ref:>10.1f} {speedup:>8.2f}x "
            f"{'ok' if ok else 'FAIL':>7}"
        )

    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
