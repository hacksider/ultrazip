"""Verify results and render the overall and ZIP comparison images."""
import argparse
from collections import defaultdict
import csv
from dataclasses import dataclass
import math
from pathlib import Path
from statistics import median

from benchmark import MIB, ROOT
from benchmark_chart import EXTRACT, FORMATS, INK, MUTED, RULE, SIZE, SPEED, canvas, difference
from compare import LAYOUTS, WRITERS

ORDER = [(tool, fmt) for fmt in ("zip", "7z", "rar", "betlog", "betlog-solid")
         for tool in WRITERS if fmt in WRITERS[tool]]
PROFILES = ("default", "fast")
WIDTH = 1400
PUBLISHED = ROOT / "benchmarks/overall.csv"


@dataclass(frozen=True)
class Result:
    create: float
    extract: float
    size: float

    @property
    def seconds(self):
        return self.create + self.extract


def summarize(records, layouts=LAYOUTS):
    """Sum one median per operation and input. Preserve speed and size as distinct metrics."""
    groups = defaultdict(list)
    inputs = defaultdict(set)
    ordering = defaultdict(set)
    versions = set()
    for row in records:
        key = (row["layout"], row["profile"], row["tool"], row["format"])
        groups[key].append(row)
        inputs[key[0]].add((int(row["source_bytes"]), int(row["files"])))
        versions.add(row["ultrazip_version"])
        ordering[key[0], int(row["trial"])].add(int(row["position"]))
        reference = key[1] == "identical"
        if (row["archive_source"] != ("Python" if reference else key[2])
                or reference != (row["create_seconds"] == "")):
            raise ValueError(f"Unexpected archive writer for {key}")
        for field in ("extract_seconds", "archive_bytes", "files", "source_bytes", "create_seconds"):
            if field == "create_seconds" and reference:
                continue
            value = float(row[field])
            if not (value > 0 and math.isfinite(value)):
                raise ValueError(f"Invalid {field} on {key}")
    if len(versions) != 1 or any(len(pairs) != 1 for pairs in inputs.values()):
        raise ValueError("The same versions and inputs are required for every comparison.")
    tasks = [(level, *item) for level in PROFILES for item in ORDER]
    tasks += [("identical", tool, "zip") for tool in WRITERS]
    if set(groups) != {(layout, *task) for layout in layouts for task in tasks}:
        raise ValueError("Missing or unexpected comparison jobs")
    trials = len(next(iter(groups.values())))
    for source in layouts:
        for i in range(1, trials + 1):
            if ordering[source, i] != set(range(1, len(tasks) + 1)):
                raise ValueError(f"Incomplete trial {i} of {source}")
        neutral = {r["archive_bytes"] for name in WRITERS
                   for r in groups[source, "identical", name, "zip"]}
        if len(neutral) != 1:
            raise ValueError("Readers must share an identical reference ZIP")
    results = {}
    for task in tasks:
        create = extract = size = 0
        for layout in layouts:
            rows = groups[layout, *task]
            if sorted(int(r["trial"]) for r in rows) != list(range(1, trials + 1)):
                raise ValueError(f"Duplicate or missing measurement in {layout} for {task}")
            create += median(float(r["create_seconds"] or 0) for r in rows)
            extract += median(float(r["extract_seconds"]) for r in rows)
            size += median(int(r["archive_bytes"]) for r in rows) / MIB
        results[task] = Result(create, extract, size)
    mib = sum(next(iter(pairs))[0] for pairs in inputs.values()) / MIB
    return results, versions.pop(), mib, trials


def chart(title, subtitle, height, version, trials, published):
    svg, rect, label = canvas(title, subtitle, WIDTH, height)
    label(38, 57, title, 35, weight=700)
    label(38, 92, subtitle, 21, MUTED)
    label(1362, 54, f"{trials} trials per case", 21, INK, 600, "end")
    if published:
        label(1362, 89, "Windows 11   ·   i7-13700K   ·   96 GiB", 18, MUTED, anchor="end")
    rect(0, height - 65, WIDTH, 1, RULE)
    # Custom runs can use other machines and versions of the reference tools.
    tools = (f"7-Zip 26.02    /    UltraZip {version}    /    WinRAR 7.20 beta 3" if published
             else f"7-Zip    /    UltraZip {version}    /    WinRAR")
    label(38, height - 25, tools, 18, MUTED)
    label(1362, height - 25, "Sum of median times   ·   SHA-256 verified", 18, MUTED, anchor="end")
    return svg, rect, label


def overview(results, version, mib, trials, published=False):
    title = "7-Zip, UltraZip and WinRAR by format"
    subtitle = f"Four backups and restores   /   {mib:.2f} MiB of input   /   Time includes creation and extraction"
    height = 339 + len(ORDER) * 57
    svg, rect, label = chart(title, subtitle, height, version, trials, published)
    rect(0, 119, WIDTH, 49, "#eeebff")
    label(38, 151, "Speed vs 7-Zip ZIP at the same preset", 20, SPEED, 700)
    label(1362, 151, "+ faster   /   − slower      ·      Lower time and smaller size are better", 19, INK, 600, "end")
    rect(0, 168, WIDTH, 94, "#f2f4fa")
    label(38, 242, "Format", 20, weight=700)
    label(195, 242, "Program", 20, weight=700)
    # All rows represent the same input size. One shared speed scale makes
    # the two presets directly comparable, including across format groups.
    fastest = {level: min(results[(level, *pair)].seconds for pair in ORDER) for level in PROFILES}
    smallest = {level: min(results[(level, *pair)].size for pair in ORDER) for level in PROFILES}
    scale = min(fastest.values())
    for i, level in enumerate(PROFILES):
        start = 360 + i * 520
        label(start + 235, 206, level.title() + " settings", 24, INK, 700, "middle")
        label(start + 82, 242, "Time (s)", 18, MUTED, 600, "end")
        label(start + 234, 242, "Relative speed", 18, MUTED, 600, "middle")
        label(start + 480, 242, "Size (MiB)", 18, MUTED, 600, "end")
    for index, (tool, fmt) in enumerate(ORDER):
        y = 262 + index * 57
        if index % 2:
            rect(0, y, WIDTH, 57, "#f8f9fd")
        if index and ORDER[index - 1][1] != fmt and fmt != "betlog-solid":
            rect(32, y, WIDTH - 64, 1, RULE)
        label(38, y + 36, FORMATS.get(fmt, fmt.upper()), 20, weight=600)
        label(195, y + 36, tool, 21, weight=600)
        for i, level in enumerate(PROFILES):
            start = 360 + i * 520
            r = results[level, tool, fmt]
            ref = results[level, "7-Zip", "zip"]
            color = SPEED if i == 0 else EXTRACT
            label(start + 82, y + 36, f"{r.seconds:.2f}", 21,
                  color if r.seconds == fastest[level] else INK, 700 if r.seconds == fastest[level] else 400, "end")
            rect(start + 111, y + 19, 150, 19, "#e4e8f2", 3)
            bar = 150 * scale / r.seconds
            rect(start + 111, y + 19, bar, 19, color, min(3, bar / 2))
            change = "Baseline" if ref is r else difference(ref.seconds, r.seconds)
            label(start + 366, y + 36, change, 19, MUTED if ref is r else INK, 600, "end")
            label(start + 480, y + 36, f"{r.size:.2f}", 21, SIZE if r.size == smallest[level] else INK,
                  700 if r.size == smallest[level] else 400, "end")
    rect(860, 180, 1, height - 260, RULE)
    svg.append("</svg>")
    return "".join(svg)


def zip_chart(results, version, mib, trials, published=False):
    title = "ZIP comparison"
    subtitle = f"7-Zip, UltraZip and WinRAR   /   Same four inputs   /   {mib:.2f} MiB total"
    svg, rect, label = chart(title, subtitle, 958, version, trials, published)
    rect(0, 119, WIDTH, 50, "#eeebff")
    label(38, 151, "Time in seconds   ·   Shorter is faster", 20, INK, 600)
    label(1362, 151, "Speed vs 7-Zip in each test      ·      + faster  /  − slower", 19, INK, 600, "end")
    scale = max(value.seconds for (_, _, fmt), value in results.items() if fmt == "zip")
    for i, level in enumerate((*PROFILES, "identical")):
        same = level == "identical"
        y = 169 + i * 239
        rect(0, y, WIDTH, 64, "#f1f4fa")
        heading = "Same ZIP files" if same else level.title() + " ZIP"
        label(38, y + 40, heading, 23, weight=700)
        if same:
            label(260, y + 40, "Extract the same Python ZIPs", 20, EXTRACT, 600)
        else:
            label(260, y + 40, "Create", 20, SPEED, 600)
            label(373, y + 40, "+", 20, MUTED)
            label(405, y + 40, "Extract own ZIP", 20, EXTRACT, 600)
            label(785, y + 40, "Create", 19, SPEED, 600, "end")
        label(925, y + 40, "Extract", 19, EXTRACT, 600, "end")
        if not same:
            label(1055, y + 40, "Total", 19, INK, 600, "end")
        label(1200, y + 40, "Speed", 19, INK, 600, "end")
        label(1362, y + 40, "Size (MiB)", 19, INK, 600, "end")
        base = results[level, "7-Zip", "zip"]
        for j, tool in enumerate(WRITERS):
            line = y + 64 + j * 58
            if j % 2:
                rect(0, line, WIDTH, 58, "#f8f9fd")
            r = results[level, tool, "zip"]
            label(38, line + 36, tool, 22, weight=600)
            rect(260, line + 19, 395, 20, "#e4e8f2", 3)
            create_width, extract_width = (395 * v / scale for v in (r.create, r.extract))
            if not same:
                rect(260, line + 19, create_width, 20, SPEED)
                label(785, line + 36, f"{r.create:.3f}", 21, SPEED, 600, "end")
                label(1055, line + 36, f"{r.seconds:.3f}", 21, INK, 700, "end")
            rect(260 + create_width, line + 19, extract_width, 20, EXTRACT)
            label(925, line + 36, f"{r.extract:.3f}", 21, EXTRACT, 600, "end")
            label(1200, line + 36, "Baseline" if r is base else difference(base.seconds, r.seconds),
                  20, MUTED if r is base else INK, 600, "end")
            label(1362, line + 36, f"{r.size:.2f}", 21, INK, anchor="end")
    svg.append("</svg>")
    return "".join(svg)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--csv", type=Path, default=PUBLISHED)
    parser.add_argument("--out", type=Path, default=ROOT / "docs")
    parser.add_argument("--svg", action="store_true")
    args = parser.parse_args()
    with args.csv.open(encoding="utf-8") as stream:
        data = summarize(csv.DictReader(stream))
    try:
        from resvg_py import svg_to_bytes
    except ImportError:
        parser.error("Rendering charts requires python -m pip install resvg-py==0.6.0")
    args.out.mkdir(exist_ok=True, parents=True)
    for name, draw in (("benchmark-overall", overview), ("benchmark-zip", zip_chart)):
        svg = draw(*data, published=args.csv.resolve() == PUBLISHED)
        if args.svg:
            (args.out / f"{name}.svg").write_text(svg, encoding="utf-8")
        path = args.out / f"{name}.png"
        path.write_bytes(svg_to_bytes(svg_string=svg, zoom=2))
        print(path)


if __name__ == "__main__":
    main()
