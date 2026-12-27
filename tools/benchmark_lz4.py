"""Measure complete CPU vs GPU LZ4 jobs, checking every decoded byte."""
import argparse
import hashlib
from pathlib import Path
import shutil
from statistics import median
import subprocess
import tempfile

from benchmark import MIB, ROOT, corpus, measure


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as reader:
        for block in iter(lambda: reader.read(MIB), b""):
            h.update(block)
    return h.digest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, default=ROOT / "target/release/ultrazip.exe")
    parser.add_argument("--compare-with", type=Path, help="Also measure an older UltraZip executable.")
    parser.add_argument("--jobs", type=int, nargs="+", default=[0], help="Worker counts. 0 means automatic.")
    parser.add_argument("--runs", type=int, default=3)
    args = parser.parse_args()
    if args.runs < 1 or any(not 0 <= j <= 256 for j in args.jobs):
        parser.error("Use a positive run count and job counts from 0 to 256.")
    binaries = [args.exe.resolve()]
    if args.compare_with:
        binaries.append(args.compare_with.resolve())
    versions = {exe: subprocess.check_output([exe, "--version"], text=True).strip().split()[-1]
                for exe in binaries}
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as temp:
        cwd = Path(temp)
        corpus(cwd / "input", 64)
        measure([binaries[0], "create", "mix.tar", "input"], cwd)
        source = cwd / "data"
        with source.open("wb") as writer:
            for _ in range(16):
                with (cwd / "mix.tar").open("rb") as reader:
                    shutil.copyfileobj(reader, writer)
        expected = digest(source)
        times = {(exe, device, jobs): [] for jobs in args.jobs for device in ("cpu", "cuda")
                 for exe in binaries}
        sizes = {}
        archive = cwd / "data.lz4"
        for i in range(args.runs):
            # Reverse the execution order each round to spread cache effects.
            for key in (times if i % 2 == 0 else reversed(times)):
                exe, device, jobs = key
                workers = ["-j", str(jobs)] if jobs else []
                times[key].append(measure([exe, "create", archive, source, "--device", device, *workers], cwd))
                sizes[key] = archive.stat().st_size
                measure([binaries[0], "extract", archive, "-o", "check"], cwd)
                if digest(cwd / "check/data") != expected:
                    raise RuntimeError(f"Checksum mismatch on {device} using {exe}")
                (cwd / "check/data").unlink()
                (cwd / "check").rmdir()
                archive.unlink()
        print("version,device,workers,source_bytes,archive_bytes,median_seconds,MiB_per_s,runs_seconds")
        for key, results in times.items():
            exe, device, jobs = key
            secs = median(results)
            size = source.stat().st_size
            durations = "|".join(f"{elapsed:.6f}" for elapsed in results)
            print(f"{versions[exe]},{device},{jobs or 'auto'},{size},{sizes[key]},{secs:.4f},"
                  f"{size/MIB/secs:.1f},{durations}")


if __name__ == "__main__":
    main()
