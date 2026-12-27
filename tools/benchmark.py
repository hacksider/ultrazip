"""End-to-end archive comparison using synthetic, reproducible local data."""
import argparse
import hashlib
import os
from pathlib import Path
import random
import shutil
from statistics import median
import subprocess
import tempfile
import time

MIB = 1024 * 1024
ROOT = Path(__file__).resolve().parents[1]
PROGRAMS = Path(os.environ.get("ProgramFiles", "/opt"))


def find(name, install):
    return shutil.which(name) or (install if install.is_file() else None)


def corpus(folder, mib):
    rng = random.Random(87278)
    folder.mkdir()
    for i in range(mib):
        match i % 4:
            case 0:
                data = rng.randbytes(MIB)
            case 1:
                data = bytes((n // 32 + n % 17 + i) % 256 for n in range(65536)) * 16
            case 2:
                data = b"".join(
                    f"2026-11-{n % 30 + 1:02} item={rng.randrange(8192):04} GET /media/{n % 128}/tile 200 {n * 3:08}\n".encode()
                    for n in range(24000)
                )
            case 3:
                data = b"".join(
                    f'{{"row":{n},"group":"section-{n % 50}","value":{rng.randrange(256)}}}\n'.encode()
                    for n in range(26000)
                )
        assert len(data) >= MIB
        (folder / f"part-{i:04}.bin").write_bytes(data[:MIB])


def hashes(folder):
    return {p.relative_to(folder): hashlib.sha256(p.read_bytes()).digest()
            for p in folder.rglob("*") if p.is_file()}


def measure(cmd, cwd):
    start = time.perf_counter()
    p = subprocess.run(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                       stdin=subprocess.DEVNULL, timeout=600)
    elapsed = time.perf_counter() - start
    if p.returncode:
        raise RuntimeError(f"{cmd}: {p.stdout.decode(errors='replace')}")
    return elapsed


def run(args):
    if args.runs < 1 or args.mib < 1:
        raise SystemExit("Use positive values for --mib and --runs.")
    uz = args.exe.resolve()
    rar = find("rar", PROGRAMS / "WinRAR" / "Rar.exe")
    seven = find("7z", PROGRAMS / "7-Zip" / "7z.exe")
    if args.ultrazip_only:
        rar = seven = None
    jobs = ["-j", str(args.threads)] if args.threads else []
    print("layout,profile,tool,workers,format,operation,archive_source,median_seconds,MiB_per_s,"
          "archive_bytes,runs_seconds", flush=True)
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as temp:
        cwd = Path(temp)
        corpus(cwd / "input", args.mib)
        if args.layout == "single":
            parts = sorted((cwd / "input").glob("part-*.bin"))
            with (cwd / "input" / "joined.bin").open("wb") as destination:
                for part in parts:
                    with part.open("rb") as source:
                        shutil.copyfileobj(source, destination)
                    part.unlink()
        expected = hashes(cwd / "input")
        for fmt in args.formats:
            writers = {"UltraZip": [uz, "create", f"ultra.{fmt}", "input", "--level", args.level, *jobs]}
            if fmt == "rar" and rar:
                speed = {"fast": ["-m1"], "best": ["-m5"]}.get(args.level, [])
                writers["WinRAR"] = [rar, "a", "-cfg-", "-idq", *speed, "rar.rar", "input"]
            if fmt in ["zip", "7z"] and seven:
                speed = {"fast": ["-mx=1", "-mmt=on"], "best": ["-mx=9", "-mmt=on"]}.get(args.level, [])
                writers["7-Zip"] = [seven, "a", *speed, f"seven.{fmt}", "input"]
            archives = {}
            for name, command in writers.items():
                path = next(cwd / p for p in command if str(p).endswith("." + fmt))
                times = []
                for _ in range(args.runs):
                    path.unlink(missing_ok=True)
                    times.append(measure(command, cwd))
                archives[name] = path
                report(name, fmt, "create", name, times, args, path)
            # All readers see exactly the same bytes. Cross-read other writers'
            # archives too, comparing every restored file against the input.
            for source, path in archives.items():
                readers = {"UltraZip": [uz, "extract", path, "-o", "out", *jobs]}
                if seven and fmt in ["zip", "rar", "7z", "tar", "cab"]:
                    readers["7-Zip"] = [seven, "x", path, "-oout", "-y"]
                if rar and fmt == "rar":
                    readers["WinRAR"] = [rar, "x", "-cfg-", "-idq", path, "out" + os.sep]
                for name, command in readers.items():
                    times = []
                    for _ in range(args.runs):
                        times.append(measure(command, cwd))
                        if hashes(cwd / "out" / "input") != expected:
                            raise RuntimeError(f"Data mismatch: {source} -> {name}, {fmt}")
                        shutil.rmtree(cwd / "out")
                    report(name, fmt, "extract", source, times, args, path)


def report(name, fmt, action, source, times, args, path):
    secs = median(times)
    durations = "|".join(f"{value:.6f}" for value in times)
    workers = args.threads if name == "UltraZip" and args.threads else "auto"
    print(f"{args.layout},{args.level},{name},{workers},{fmt},{action},{source},{secs:.4f},"
          f"{args.mib / secs:.1f},{path.stat().st_size},{durations}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mib", type=int, default=64)
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--layout", choices=["many", "single"], default="many",
                        help="Keep one file per MiB or concatenate the same bytes into a single file.")
    parser.add_argument("--threads", type=int, help="Set the worker budget for UltraZip only.")
    parser.add_argument("--ultrazip-only", action="store_true", help="Skip external reference tools.")
    parser.add_argument("--level", choices=["balanced", "fast", "best"], default="balanced")
    binary = "ultrazip.exe" if os.name == "nt" else "ultrazip"
    parser.add_argument("--exe", type=Path, default=ROOT / "target/release" / binary)
    parser.add_argument("--formats", nargs="+", choices=["betlog", "rar", "zip", "7z", "cab", "tar", "tar.gz",
                        "tar.bz2", "tar.xz", "tar.zst", "tar.lz4", "tar.br", "tar.lzma"],
                        default=["betlog", "rar", "zip", "7z", "tar.zst", "tar.lz4"])
    run(parser.parse_args())
