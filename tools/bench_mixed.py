"""Rotate ZIP writers and readers over one fixed 200 MB folder. No personal files."""
import argparse
import csv
import hashlib
from itertools import permutations
from pathlib import Path
import random
import shutil
import struct
import subprocess
from tempfile import TemporaryDirectory
import time
import zipfile

from benchmark import PROGRAMS, ROOT, find, hashes
from compare import commands
from mixed_folder import BYTES, build

APPS = ("7-Zip", "UltraZip", "WinRAR")
NATIVE = {"7-Zip": "7z", "UltraZip": "betlog", "WinRAR": "rar"}
# A public test fixture, never a real user's password.
PASSWORD = "public-benchmark-200MB"
FIELDS = ("trial", "position", "protection", "format", "writer", "operation", "app",
          "seconds", "archive_bytes", "archive_sha256", "folder_sha256", "ultrazip_version")


def plans(native=False):
    """One warm-up, then a complete rotation of writer positions and reader orders."""
    jobs = [(app, mode) for app in APPS for mode in ("plain", "password")]
    rng = random.Random(17503)
    rng.shuffle(jobs)
    orders = list(permutations(APPS))
    rng.shuffle(orders)
    for trial in range(7):
        # Williams design. Each job runs once per position and directly
        # precedes every other job once over the six measured rounds.
        sequence = []
        for offset in (0, 1, -1, 2, -2, 3):
            idx = (offset + trial) % 6
            app, mode = jobs[idx]
            readers = (app,) if native else orders[(idx + trial) % 6]
            sequence.append((app, mode, readers))
        yield trial, sequence


def invocation(programs, app, fmt, mode, action):
    """Use default compression. The WinRAR ZIP process stays at normal priority."""
    pair = commands(programs, app, fmt, "default", "backup." + fmt)
    cmd = pair[action == "extract"]
    stdin = b""
    if mode == "password":
        if app == "UltraZip":
            cmd += ["--password-stdin"]
            stdin = (PASSWORD + "\n").encode()
        else:
            cmd += ["-p" + PASSWORD]
            if action == "create":
                if fmt == "zip" and app == "7-Zip":
                    cmd += ["-mem=AES256"]
                elif fmt == "7z":
                    cmd += ["-mhe=on"]
                elif fmt == "rar":
                    cmd[-1] = "-hp" + PASSWORD
    return cmd, stdin


def timed(command, cwd):
    cmd, stdin = command
    start = time.perf_counter()
    result = subprocess.run(cmd, cwd=cwd, input=stdin, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT, timeout=600)
    elapsed = time.perf_counter() - start
    if result.returncode:
        raise RuntimeError(f"{cmd} failed ({result.returncode}): {result.stdout.decode(errors='replace')}")
    return elapsed


def aes256(entry):
    """Check the documented WinZip AES extra field, including its strength byte."""
    if entry.compress_type != 99 or not entry.flag_bits & 1:
        return False
    extra = entry.extra
    while len(extra) >= 4:
        tag, length = struct.unpack_from("<HH", extra)
        field = extra[4:4 + length]
        if tag == 0x9901:
            return len(field) == 7 and field[2:5] == b"AE\x03"
        extra = extra[4 + length:]
    return False


def verify_zip(archive, mode, expected):
    with zipfile.ZipFile(archive) as z:
        entries = [p for p in z.infolist() if not p.is_dir()]
        if len(entries) != len(expected) or {p.filename for p in entries} != {
                (Path("input") / p).as_posix() for p in expected}:
            raise RuntimeError("ZIP does not contain exactly the input files")
        for entry in entries:
            if mode == "password" and not aes256(entry):
                raise RuntimeError(f"Expected AES-256 on {entry.filename}")
            if mode == "plain" and entry.flag_bits & 1:
                raise RuntimeError(f"Expected unencrypted file {entry.filename}")


def write_manifest(path, folder, expected):
    with path.open("w", encoding="utf-8", newline="") as stream:
        data = csv.writer(stream, lineterminator="\n")
        data.writerow(("file", "bytes", "sha256"))
        for name in sorted(expected, key=lambda p: p.as_posix()):
            data.writerow((name.as_posix(), (folder / name).stat().st_size, expected[name].hex()))
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run(args, programs, cwd):
    build(cwd / "input", args.cache, args.silesia, args.download)
    expected = hashes(cwd / "input")
    total = sum((cwd / "input" / f).stat().st_size for f in expected)
    if total != BYTES:
        raise RuntimeError(f"Expected {BYTES} bytes, got {total}")
    version = subprocess.check_output([programs["UltraZip"], "--version"], text=True).split()[-1]
    args.out.mkdir(parents=True, exist_ok=True)
    manifest = args.out / "mixed-files.csv"
    fingerprint = write_manifest(cwd / "files.csv", cwd / "input", expected)
    if manifest.exists() and manifest.read_bytes() != (cwd / "files.csv").read_bytes():
        raise RuntimeError("Input manifest changed. Use a separate --out directory.")
    shutil.copyfile(cwd / "files.csv", manifest)
    print(f"{total} bytes, {len(expected)} files. Manifest SHA-256 {fingerprint}", flush=True)
    destination = args.out / ("mixed-native.csv" if args.native else "mixed-zip.csv")
    staging = destination.with_suffix(".csv.partial")
    with staging.open("w", encoding="utf-8", newline="") as stream:
        data = csv.writer(stream, lineterminator="\n")
        data.writerow(FIELDS)
        for trial, groups in plans(args.native):
            position = 0
            for writer, mode, readers in groups:
                fmt = NATIVE[writer] if args.native else "zip"
                archive = cwd / ("backup." + fmt)
                if archive.exists():
                    raise RuntimeError("Expected a new archive")
                create = timed(invocation(programs, writer, fmt, mode, "create"), cwd)
                if fmt == "zip":
                    verify_zip(archive, mode, expected)
                archive_bytes = archive.stat().st_size
                digest = hashlib.sha256(archive.read_bytes()).hexdigest()
                timings = [("create", writer, create)]
                for reader in readers:
                    elapsed = timed(invocation(programs, reader, fmt, mode, "extract"), cwd)
                    restored = cwd / "out"
                    if list(restored.iterdir()) != [restored / "input"] or hashes(restored / "input") != expected:
                        raise RuntimeError(f"Incorrect restore: {reader} reading {writer} {fmt} {mode}")
                    timings.append(("extract", reader, elapsed))
                    shutil.rmtree(restored)
                if hashlib.sha256(archive.read_bytes()).hexdigest() != digest:
                    raise RuntimeError("A reader modified the archive")
                archive.unlink()
                for operation, app, seconds in timings:
                    position += 1
                    if trial:
                        data.writerow((trial, position, mode, fmt, writer, operation, app,
                                       f"{seconds:.7f}", archive_bytes, digest, fingerprint, version))
            stream.flush()
            label = f"Round {trial}/6" if trial else "Warm-up (excluded)"
            print(f"{label}  {position} jobs  all {position - 6} restores verified", flush=True)
    if hashes(cwd / "input") != expected:
        raise RuntimeError("Source files changed during the benchmark")
    staging.replace(destination)
    print(destination)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--silesia", type=Path, default=ROOT / "target/silesia.zip")
    parser.add_argument("--cache", type=Path, default=ROOT / "target/comparison-assets")
    parser.add_argument("--download", action="store_true", help="Fetch missing, hash-checked public test data.")
    parser.add_argument("--native", action="store_true", help="Test 7z, BETLOG and RAR separately from ZIP.")
    parser.add_argument("--exe", type=Path, default=ROOT / "target/release/ultrazip.exe")
    parser.add_argument("--out", type=Path, default=ROOT / "target/benchmarks")
    args = parser.parse_args()
    programs = {"UltraZip": args.exe.resolve(), "7-Zip": find("7z", PROGRAMS / "7-Zip/7z.exe"),
                "WinRAR": find("winrar", PROGRAMS / "WinRAR/WinRAR.exe"),
                "Rar": find("rar", PROGRAMS / "WinRAR/Rar.exe")}
    for app in (*APPS, "Rar") if args.native else APPS:
        if not programs[app] or not Path(programs[app]).is_file():
            parser.error(f"Missing executable for {app}")
    with TemporaryDirectory(dir=ROOT / "target") as tmp:
        run(args, programs, Path(tmp))


if __name__ == "__main__":
    main()
