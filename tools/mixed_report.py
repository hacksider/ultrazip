"""Render the 200 MB comparison. Each of four user tasks has equal weight."""
import argparse
import csv
from dataclasses import dataclass
import hashlib
import math
from pathlib import Path
import re
from statistics import fmean

from bench_mixed import APPS, NATIVE, plans
from benchmark import ROOT
from benchmark_chart import EXTRACT, INK, MUTED, RULE, SPEED, canvas
from mixed_folder import BYTES

TASKS = (("plain", "create"), ("plain", "extract"), ("password", "create"), ("password", "extract"))
LABELS = ("Compress", "Extract", "Compress + encrypt", "Decrypt + extract")
PUBLISHED = ROOT / "benchmarks"


@dataclass(frozen=True)
class Result:
    app: str
    times: tuple[float, ...]
    plain: float
    protected: float

    @property
    def average(self):
        return fmean(self.times)


def read(path):
    with path.open(encoding="utf-8") as stream:
        return list(csv.DictReader(stream))


def valid_hash(text):
    return re.fullmatch(r"[0-9a-f]{64}", text) is not None


def validate_manifest(path):
    entries = read(path)
    if (len({row["file"] for row in entries}) != len(entries)
            or sum(int(r["bytes"]) for r in entries) != BYTES
            or any(int(r["bytes"]) < 0 or not valid_hash(r["sha256"]) for r in entries)):
        raise ValueError("Invalid 200 MB input manifest")
    # Check the original LF bytes even on autocrlf Windows checkouts.
    return len(entries), hashlib.sha256(path.read_bytes().replace(b"\r\n", b"\n")).hexdigest()


def summarize(rows, manifest_hash, native=False):
    """Require a complete, balanced experiment with identical inputs and verified readers."""
    by_order = {(int(r["trial"]), int(r["position"])): r for r in rows}
    versions = {r["ultrazip_version"] for r in rows}
    if len(rows) != (72 if native else 144) or len(by_order) != len(rows) or len(versions) != 1:
        raise ValueError("Incomplete, duplicated or inconsistent measurements")
    for trial, jobs in plans(native):
        if not trial:
            continue
        position = 0
        for writer, mode, readers in jobs:
            fmt = NATIVE[writer] if native else "zip"
            archive = None
            for app in (writer, *readers):
                position += 1
                row = by_order.get((trial, position))
                action = "create" if archive is None else "extract"
                if (not row or row["app"] != app or row["format"] != fmt or row["protection"] != mode
                        or row["writer"] != writer or row["operation"] != action
                        or row["folder_sha256"] != manifest_hash or not valid_hash(row["archive_sha256"])
                        or not 0 < float(row["seconds"]) < math.inf or int(row["archive_bytes"]) <= 0):
                    raise ValueError(f"Invalid measurement in round {trial}, position {position}")
                pair = row["archive_sha256"], row["archive_bytes"]
                if archive is not None and pair != archive:
                    raise ValueError("A reader did not use the same archive as the other readers")
                archive = pair
    output = []
    for app in APPS:
        own = [row for row in rows if row["app"] == app]
        times = tuple(fmean(float(row["seconds"]) for row in own
                            if (row["protection"], row["operation"]) == key) for key in TASKS)
        sizes = [fmean(int(row["archive_bytes"]) for row in own
                       if row["operation"] == "create" and row["protection"] == mode)
                 for mode in ("plain", "password")]
        output.append(Result(app, times, *sizes))
    return output, versions.pop()


def speed_summary(results, native=False):
    fastest, second, third = sorted(results, key=lambda r: r.average)

    def lead(other):
        return (other.average / fastest.average - 1) * 100

    if lead(second) < 0.5:
        return f"{fastest.app} and {second.app} finished within 0.5% of each other on average."
    if native:
        # Ratios can span orders of magnitude across different codecs.
        # Report elapsed time saved so the percentage stays below 100.
        a = 100 * (1 - fastest.average / second.average)
        b = 100 * (1 - fastest.average / third.average)
        return f"{fastest.app} took {a:.0f}% less time than {second.app} and {b:.0f}% less than {third.app}."
    return (f"{fastest.app} was {lead(second):.0f}% faster than {second.app} "
            f"and {lead(third):.0f}% faster than {third.app} on average.")


def draw(results, version, count, native=False, published=False):
    """Show only two measurements per app. Compare durations within each task."""
    title = "7z, BETLOG and RAR on 200 MB" if native else "ZIP speed on a 200 MB folder"
    subtitle = f"{count} files   ·   Video, photos, audio, documents, software and data"
    width, height = 1280, 822
    svg, rect, label = canvas(title, subtitle, width, height)
    label(40, 65, title, 40, INK, 700)
    label(40, 104, subtitle, 23, MUTED)
    label(1240, 61, "6 rounds", 23, INK, 600, "end")
    label(1240, 101, "Default settings", 21, MUTED, anchor="end")
    rect(0, 133, width, 55, "#eff2f9")
    label(40, 169, "App and format" if native else "App", 22, INK, 600)
    label(312, 169, "Average time per task", 22, INK, 700)
    label(1005, 169, "Less time is better", 20, MUTED, anchor="end")
    label(1240, 169, "Archive size" if native else "ZIP size", 22, INK, 700, "end")
    fastest = min(r.average for r in results)
    slowest = max(r.average for r in results)
    smallest = min(r.plain for r in results)
    for i, r in enumerate(results):
        y = 188 + i * 74
        if i:
            rect(38, y, width - 76, 1, RULE)
        label(40, y + 47, r.app, 28, INK, 700)
        if native:
            fmt = NATIVE[r.app]
            label(287, y + 47, fmt if fmt == "7z" else fmt.upper(), 18, MUTED, 600, "end")
        rect(312, y + 25, 530, 24, "#edf0f6", 5)
        rect(312, y + 25, 530 * r.average / slowest, 24, SPEED, 5)
        label(1005, y + 47, f"{r.average:.2f} s", 29, SPEED if r.average == fastest else INK,
              700 if r.average == fastest else 500, "end")
        label(1240, y + 47, f"{r.plain / 1e6:.1f} MB", 27, EXTRACT if r.plain == smallest else INK,
              700 if r.plain == smallest else 500, "end")
    rect(38, 420, 1204, 64, "#f0edff", 9)
    label(640, 461, speed_summary(results, native), 26, INK, 700, "middle")
    label(40, 536, "Time by task", 23, INK, 700)
    label(1240, 536, "Compare within each column   ·   Shorter is faster   ·   Dots mark the fastest", 20,
          MUTED, anchor="end")
    rect(38, 551, 1204, 1, RULE)
    for j, task in enumerate(LABELS):
        x = 223 + j * 260
        label(x + 111, 588, task, 22, INK, 600, "middle")
        best = min(r.times[j] for r in results)
        scale = max(r.times[j] for r in results)
        for i, r in enumerate(results):
            y = 606 + i * 40
            if not j:
                label(40, y + 23, r.app, 22, INK, 600)
            rect(x, y + 8, 222, 16, "#edf0f6", 4)
            bar = 222 * r.times[j] / scale
            rect(x, y + 8, bar, 16, EXTRACT if r.times[j] == best else "#91b9bc", min(bar / 2, 4))
            if r.times[j] == best:
                rect(x - 17, y + 11, 10, 10, EXTRACT, 5)
    rect(0, 739, width, 1, RULE)
    context = ("Each app opened its own format." if native else "Every app opened ZIPs from all three writers.")
    label(40, 772, f"All four tasks count equally. {context} Size is for an unencrypted archive.", 19, INK)
    if published:
        label(40, 804, f"7-Zip 26.02   /   UltraZip {version}   /   WinRAR 7.20 beta 3", 18, MUTED)
        label(1240, 804, "Windows 11   ·   Core i7-13700K   ·   96 GiB RAM", 18, MUTED, anchor="end")
    else:
        label(40, 804, f"UltraZip {version}   ·   Restored files verified by SHA-256", 18, MUTED)
    svg.append("</svg>")
    return "".join(svg)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--data", default=PUBLISHED, type=Path)
    parser.add_argument("--out", default=ROOT / "docs", type=Path)
    parser.add_argument("--native", action="store_true", help="Draw the separate native-format comparison.")
    parser.add_argument("--svg", action="store_true", help="Also save a scalable SVG.")
    args = parser.parse_args()
    count, digest = validate_manifest(args.data / "mixed-files.csv")
    rows = read(args.data / ("mixed-native.csv" if args.native else "mixed-zip.csv"))
    results, version = summarize(rows, digest, args.native)
    print(speed_summary(results, args.native))
    for r in results:
        print(r.app, "mean", round(r.average, 5), "tasks", *[round(t, 5) for t in r.times],
              "plain and password bytes", r.plain, r.protected)
    try:
        from resvg_py import svg_to_bytes
    except ImportError:
        parser.error("Rendering charts requires python -m pip install resvg-py==0.6.0")
    svg = draw(results, version, count, native=args.native, published=args.data.resolve() == PUBLISHED)
    args.out.mkdir(parents=True, exist_ok=True)
    name = "benchmark-native" if args.native else "benchmark-200mb"
    if args.svg:
        (args.out / f"{name}.svg").write_text(svg, encoding="utf-8")
    (args.out / f"{name}.png").write_bytes(svg_to_bytes(svg_string=svg, zoom=2))


if __name__ == "__main__":
    main()
