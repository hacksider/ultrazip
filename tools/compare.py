"""Rotate nine writer configurations and three readers on four fixed datasets."""
import argparse
import csv
from io import BytesIO
from pathlib import Path
import random
import shutil
import subprocess
from tempfile import TemporaryDirectory
import zipfile

from benchmark import MIB, PROGRAMS, ROOT, corpus, find, hashes, measure, silesia

# This commit predates the comparison, so the input does not change with new results.
PROJECT = "17defa4b0aea35b0e271c509dd7aa6a0729d54de"
LAYOUTS = ("project", "random", "mixed", "silesia")
WRITERS = {
    "7-Zip": ("zip", "7z"),
    "UltraZip": ("zip", "7z", "rar", "betlog", "betlog-solid"),
    "WinRAR": ("zip", "rar"),
}
FIELDS = ("layout", "profile", "tool", "format", "archive_source", "trial", "position",
          "source_bytes", "files", "archive_bytes", "create_seconds", "extract_seconds",
          "ultrazip_version")


def prepare(folder, layout, silesia_zip):
    if layout == "silesia":
        silesia(folder, silesia_zip)
    elif layout == "mixed":
        corpus(folder, 64)
    elif layout == "random":
        folder.mkdir()
        rng = random.Random(93381)
        for i in range(4):
            (folder / f"random-{i}.bin").write_bytes(rng.randbytes(16 * MIB))
    elif layout == "project":
        data = subprocess.check_output([
            "git", "-c", "core.autocrlf=false", "archive", "--format=zip", PROJECT,
        ], cwd=ROOT)
        folder.mkdir()
        with zipfile.ZipFile(BytesIO(data)) as snapshot:
            snapshot.extractall(folder)
    else:
        raise ValueError(layout)


def commands(programs, tool, fmt, profile, archive):
    """Create and extract in a separate process per operation, with no password."""
    output = "out"
    fast = profile == "fast"
    if tool == "UltraZip":
        exe = programs["UltraZip"]
        create = [exe, "create", archive, "input"]
        if fmt == "betlog-solid":
            create.append("--solid")
        if fast:
            create.extend(["--level", "fast"])
        extract = [exe, "extract", archive, "-o", output]
    elif tool == "7-Zip":
        exe = programs["7-Zip"]
        create = [exe, "a", *(["-mx=1"] if fast else []), archive, "input"]
        extract = [exe, "x", archive, "-oout", "-y"]
    else:
        # Rar.exe is the console RAR implementation. ZIP requires WinRAR.exe.
        exe = programs["Rar" if fmt == "rar" else "WinRAR"]
        # Minimize ZIP progress dialogs without lowering process priority.
        # On Windows 11, -ibck alone or with -ri0 ran WinRAR at Idle (4).
        # -ri8 kept it at Normal (8) throughout active compression.
        flags = ["-cfg-", "-y", *(["-idq"] if fmt == "rar" else ["-ibck", "-ri8", "-inul"])]
        create = [exe, "a", *flags, *(["-afzip"] if fmt == "zip" else []),
                  *(["-m1"] if fast else []), archive, "input"]
        extract = [exe, "x", *flags, archive, "out\\"]
    return create, extract


def run_layout(args, layout, programs, output, version):
    with TemporaryDirectory(dir=ROOT / "target") as tmp:
        working = Path(tmp)
        folder = working / "input"
        prepare(folder, layout, args.silesia)
        expected = hashes(folder)
        total = sum((folder / name).stat().st_size for name in expected)
        # All three readers also see the same ZIP from an independent writer.
        common = working / "common.zip"
        with zipfile.ZipFile(common, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as z:
            for name in sorted(expected):
                z.write(folder / name, (Path("input") / name).as_posix())
        tasks = [(profile, tool, fmt) for profile in ("default", "fast")
                 for tool, formats in WRITERS.items() for fmt in formats]
        tasks.extend(("identical", tool, "zip") for tool in WRITERS)
        rng = random.Random(6017 + LAYOUTS.index(layout))
        for trial in range(1, args.runs + 1):
            rng.shuffle(tasks)
            for position, (profile, tool, fmt) in enumerate(tasks, 1):
                reference = profile == "identical"
                ext = fmt.removesuffix("-solid")
                archive = common if reference else working / f"created.{ext}"
                create, extract = commands(programs, tool, fmt, profile, archive)
                elapsed = ""
                if not reference:
                    if archive.exists():
                        raise RuntimeError("Writer must start with a new archive")
                    elapsed = f"{measure(create, working):.7f}"
                size = archive.stat().st_size
                restore = measure(extract, working)
                restored = working / "out"
                if hashes(restored / "input") != expected or list(restored.iterdir()) != [restored / "input"]:
                    raise RuntimeError(f"File mismatch on {layout} {profile} {tool} {fmt}")
                shutil.rmtree(restored)
                if not reference:
                    archive.unlink()
                output.writerow((layout, profile, tool, fmt, "Python" if reference else tool,
                                 trial, position, total, len(expected), size, elapsed, f"{restore:.7f}", version))
            print(f"{layout}  {len(expected)} files  {total / MIB:.2f} MiB  "
                  f"trial {trial}/{args.runs}  {len(tasks)} restores verified", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--silesia", required=True, type=Path, help="Local silesia.zip as in BENCHMARKS.md.")
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--exe", type=Path, default=ROOT / "target/release/ultrazip.exe")
    parser.add_argument("--out", type=Path, default=ROOT / "target/benchmarks/overall.csv")
    args = parser.parse_args()
    if args.runs < 1:
        parser.error("Use at least one trial.")
    programs = {"UltraZip": args.exe.resolve(), "7-Zip": find("7z", PROGRAMS / "7-Zip/7z.exe"),
                "WinRAR": find("winrar", PROGRAMS / "WinRAR/WinRAR.exe"),
                "Rar": find("rar", PROGRAMS / "WinRAR/Rar.exe")}
    for tool, exe in programs.items():
        if not exe or not Path(exe).is_file():
            parser.error(f"Missing executable for {tool}")
    if not args.silesia.is_file():
        parser.error("Supply the pinned silesia.zip from BENCHMARKS.md.")
    version = subprocess.check_output([programs["UltraZip"], "--version"], text=True).split()[-1]
    args.out.parent.mkdir(parents=True, exist_ok=True)
    staging = args.out.with_suffix(".csv.partial")
    with staging.open("w", encoding="utf-8", newline="") as stream:
        output = csv.writer(stream, lineterminator="\n")
        output.writerow(FIELDS)
        for layout in LAYOUTS:
            run_layout(args, layout, programs, output, version)
            stream.flush()
    staging.replace(args.out)
    print(f"All restored files matched their input hashes. Results in {args.out}")


if __name__ == "__main__":
    main()
