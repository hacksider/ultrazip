"""Run the reproducible UltraZip comparisons one process at a time."""
import argparse
import csv
import io
from pathlib import Path
import subprocess
import sys

from benchmark import MIB, ROOT, PROGRAMS, find


def show_comparison(rows):
    """Preview each writer's results with its own reader, retaining cross-reads in the CSV."""
    readers = {(row["tool"], row["format"]): row for row in rows
               if row["operation"] == "extract" and row["archive_source"] == row["tool"]}
    print("  Application  Format         Create MiB/s   Extract MiB/s   Size MiB")
    for created in rows:
        if created["operation"] != "create":
            continue
        tool, fmt = created["tool"], created["format"]
        unpacked = readers[tool, fmt]
        print(f"  {tool:<12} {fmt:<14} {created['MiB_per_s']:>12} {unpacked['MiB_per_s']:>15}"
              f" {int(created['archive_bytes']) / MIB:>10.2f}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--silesia", type=Path, help="Optional silesia.zip as described in BENCHMARKS.md.")
    parser.add_argument("--lz4-baseline", type=Path, help="Optional 0.1.0 UltraZip executable.")
    parser.add_argument("--exe", type=Path, default=ROOT / "target/release/ultrazip.exe")
    parser.add_argument("--out", type=Path, default=ROOT / "target/benchmarks",
                        help="CSV output folder. Defaults to target/benchmarks.")
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--skip-gpu", action="store_true")
    args = parser.parse_args()
    if args.runs < 1:
        parser.error("Choose at least one run.")
    exe = args.exe.resolve()
    if not exe.is_file():
        parser.error("Build UltraZip with cargo build --locked --release or pass --exe.")
    if args.silesia and not args.silesia.is_file():
        parser.error("Supply a local silesia.zip as described in BENCHMARKS.md.")
    if args.lz4_baseline and not args.lz4_baseline.is_file():
        parser.error("The requested LZ4 baseline executable does not exist.")
    (ROOT / "target").mkdir(exist_ok=True)
    args.out.mkdir(exist_ok=True, parents=True)
    has_cuda = not args.skip_gpu and b"unavailable" not in subprocess.check_output([exe, "info"])
    for cli, path in [("7z", PROGRAMS / "7-Zip/7z.exe"), ("rar", PROGRAMS / "WinRAR/Rar.exe")]:
        if not find(cli, path):
            print(f"{cli} not found. Skipping that reference tool.", flush=True)

    def save(name, *options, script="benchmark.py"):
        print(f"Running {name}", flush=True)
        command = [sys.executable, ROOT / "tools" / script, "--runs", str(args.runs),
                   "--exe", exe, *options]
        data = subprocess.check_output(command, encoding="utf-8")
        rows = list(csv.DictReader(io.StringIO(data)))
        fields = ["create_runs", "extract_runs"] if script == "benchmark_betlog.py" else ["runs_seconds"]
        if not rows or any(len(r[key].split("|")) != args.runs for r in rows for key in fields):
            raise RuntimeError(f"Unexpected results for {name}")
        if script == "benchmark.py":
            show_comparison(rows)
        (args.out / f"{name}.csv").write_text(data, encoding="utf-8", newline="\n")
        print(f"Saved {len(rows)} rows in {name}.csv", flush=True)

    main_formats = ["betlog", "betlog-solid", "rar", "zip", "7z"]
    betlog = ["betlog", "betlog-solid"]
    save("standard")
    save("fast", "--level", "fast", "--formats", *main_formats)
    save("best", "--level", "best", "--formats", *betlog)
    save("single", "--layout", "single", "--formats", *main_formats)
    save("one-worker", "--threads", "1", "--ultrazip-only")
    if args.silesia:
        save("silesia", "--silesia", args.silesia)
        save("silesia-fast", "--silesia", args.silesia,
             "--level", "fast", "--formats", *main_formats)
        save("silesia-best", "--silesia", args.silesia,
             "--level", "best", "--formats", *betlog)
    devices = ["cpu", "cuda"] if has_cuda else ["cpu"]
    save("betlog", "--devices", *devices, script="benchmark_betlog.py")
    for dataset in ("duplicate", "random"):
        save(dataset, "--devices", "cpu", "--passwords", "none", "--dataset", dataset,
             script="benchmark_betlog.py")
    if has_cuda:
        compare = ["--compare-with", args.lz4_baseline] if args.lz4_baseline else []
        save("lz4", *compare, script="benchmark_lz4.py")
    print(f"All restored files passed SHA-256 verification. Results are in {args.out}")


if __name__ == "__main__":
    main()
