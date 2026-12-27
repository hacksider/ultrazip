"""Measure complete, verified BETLOG jobs on identical CPU and CUDA inputs."""
import argparse
import csv
import hashlib
from pathlib import Path
import random
import secrets
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

from benchmark import MIB, ROOT, corpus


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(MIB), b""):
            h.update(chunk)
    return h.digest()


def source_file(folder, mib, dataset):
    """Keep each measured case to one file to isolate codec and device costs."""
    source = folder / "payload"
    with source.open("wb") as dst:
        if dataset == "mixed":
            sample = folder / "input"
            corpus(sample, min(mib, 64))
            parts = sorted(sample.glob("part-*.bin"))
            for i in range(mib):
                with parts[i % len(parts)].open("rb") as src:
                    shutil.copyfileobj(src, dst)
        else:
            rng = random.Random(87278)
            duplicate = rng.randbytes(64 * 1024) * 16
            for _ in range(mib):
                dst.write(duplicate if dataset == "duplicate" else rng.randbytes(MIB))
    return source


def run(cmd, folder, password):
    if password:
        cmd = [*cmd, "--password-stdin"]
    start = time.perf_counter()
    result = subprocess.run(cmd, cwd=folder, input=password or b"", stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT, timeout=600)
    elapsed = time.perf_counter() - start
    if result.returncode:
        raise RuntimeError(f"{cmd}: {result.stdout.decode(errors='replace')}")
    return elapsed, "cuda" if b"CPU + CUDA" in result.stdout else "cpu"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, default=ROOT / "target/release/ultrazip.exe")
    parser.add_argument("--compare-with", type=Path, help="Interleave trials with an earlier release.")
    parser.add_argument("--mib", type=int, default=256)
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--threads", type=int)
    parser.add_argument("--devices", nargs="+", choices=["cpu", "cuda", "auto"])
    parser.add_argument("--levels", nargs="+", choices=["fast", "balanced", "best"], default=["fast", "balanced"])
    parser.add_argument("--passwords", nargs="+", choices=["none", "aes"], default=["none", "aes"])
    parser.add_argument("--dataset", choices=["mixed", "duplicate", "random"], default="mixed")
    args = parser.parse_args()
    if min(args.mib, args.runs) < 1 or (args.threads is not None and not 1 <= args.threads <= 256):
        parser.error("Choose a positive input size and run count, and 1 to 256 threads.")
    exe = args.exe.resolve()
    binaries = [exe]
    if args.compare_with:
        binaries.append(args.compare_with.resolve())
    versions = {binary: subprocess.check_output([binary, "--version"], text=True).split()[-1]
                for binary in binaries}
    if not args.devices:
        args.devices = ["cpu"]
        if b"unavailable" not in subprocess.check_output([exe, "info"]):
            args.devices.append("cuda")
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as temp:
        cwd = Path(temp)
        source = source_file(cwd, args.mib, args.dataset)
        expected = digest(source)
        workers = ["-j", str(args.threads)] if args.threads else []
        key = secrets.token_hex(24).encode() + b"\n"
        cases = [(level, protection, device, binary) for protection in args.passwords
                 for level in args.levels for device in args.devices for binary in binaries]
        results = {case: {"create": [], "extract": [], "size": [], "writer": set(), "reader": set()}
                   for case in cases}
        archive = cwd / "pack.betlog"
        for i in range(args.runs):
            for case in (cases if i % 2 == 0 else reversed(cases)):
                level, protection, device, exe = case
                sample = results[case]
                password = key if protection == "aes" else None
                flags = ["--device", device, *workers]
                secs, actual = run([exe, "create", archive, source, "--level", level, *flags], cwd, password)
                sample["create"].append(secs)
                sample["writer"].add(actual)
                sample["size"].append(archive.stat().st_size)
                secs, actual = run([exe, "extract", archive, "-o", "out", *flags], cwd, password)
                sample["extract"].append(secs)
                sample["reader"].add(actual)
                if digest(cwd / "out/payload") != expected:
                    raise RuntimeError(f"Data mismatch for {case}")
                (cwd / "out/payload").unlink()
                (cwd / "out").rmdir()
                archive.unlink()
        out = csv.writer(sys.stdout, lineterminator="\n")
        out.writerow(["version", "dataset", "source_mib", "level", "protection", "device", "workers",
                      "actual_create", "actual_extract", "archive_bytes", "create_seconds", "extract_seconds",
                      "create_MiB_s", "extract_MiB_s", "create_runs", "extract_runs"])
        for case, result in results.items():
            create = statistics.median(result["create"])
            extract = statistics.median(result["extract"])
            out.writerow([versions[case[-1]], args.dataset, args.mib, *case[:3], args.threads or "auto",
                          "|".join(sorted(result["writer"])), "|".join(sorted(result["reader"])),
                          int(statistics.median(result["size"])), f"{create:.4f}", f"{extract:.4f}",
                          f"{args.mib / create:.1f}", f"{args.mib / extract:.1f}",
                          "|".join(f"{t:.6f}" for t in result["create"]),
                          "|".join(f"{t:.6f}" for t in result["extract"])])


if __name__ == "__main__":
    main()
