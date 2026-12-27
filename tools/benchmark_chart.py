"""Render the benchmark CSVs as PNG charts with resvg-py. No benchmarks run here."""
import argparse
import base64
import csv
from dataclasses import dataclass
from html import escape
from math import ceil
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
INK = "#181d39"
MUTED = "#556380"
RULE = "#dce2ed"
SPEED = "#6044df"
EXTRACT = "#007e77"
SIZE = "#2465b7"
FORMATS = {"betlog": "BETLOG", "betlog-solid": "BETLOG Solid", "7z": "7z"}


@dataclass(frozen=True)
class Row:
    name: str
    create: float
    extract: float
    size: float


def measurements(path):
    with path.open(encoding="utf-8") as stream:
        records = list(csv.DictReader(stream))
    versions = {r.get("ultrazip_version", r.get("version")) for r in records}
    if len(versions) != 1:
        raise ValueError(f"Expected one UltraZip version in {path}")
    version = versions.pop()
    if path.stem == "betlog":
        rows = []
        for r in records:
            if r["device"] != r["actual_create"] or r["device"] != r["actual_extract"]:
                raise ValueError("Unexpected device fallback")
            protection = "Password" if r["protection"] == "aes" else "Plain"
            mode = "CPU + CUDA" if r["device"] == "cuda" else "CPU"
            rows.append(Row(f"{r['level'].title()}  /  {protection}  /  {mode}",
                            float(r["create_MiB_s"]), float(r["extract_MiB_s"]),
                            int(r["archive_bytes"]) / 2**20))
    else:
        # Pair each writer with the same tool extracting its own archive.
        own = {(r["tool"], r["format"]): r for r in records
               if r["operation"] == "extract" and r["archive_source"] == r["tool"]}
        rows = []
        for r in records:
            if r["operation"] != "create":
                continue
            tool, fmt = r["tool"], r["format"]
            reader = own[tool, fmt]
            if reader["archive_bytes"] != r["archive_bytes"]:
                raise ValueError(f"Different archives reported for {tool} {fmt}")
            rows.append(Row(f"{tool}  {FORMATS.get(fmt, fmt.upper())}", float(r["MiB_per_s"]),
                            float(reader["MiB_per_s"]), int(r["archive_bytes"]) / 2**20))
    return version, rows


def render(title, subtitle, version, rows, hardware, logo):
    """Build a shared zero-based speed scale and a separate size scale."""
    width, height = 1280, 273 + 54 * len(rows)
    svg = [f'<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" '
           f'width="{width}" height="{height}" viewBox="0 0 {width} {height}">',
           f'<title>{escape(title)} · {escape(subtitle)}</title>']

    def rect(x, y, w, h, fill, radius=0):
        svg.append(f'<rect x="{x}" y="{y}" width="{w:.3f}" height="{h}" '
                   f'rx="{radius}" fill="{fill}"/>')

    def label(x, y, value, size, color=INK, weight=400, anchor="start"):
        svg.append(f'<text x="{x}" y="{y}" text-anchor="{anchor}" font-size="{size}" '
                   f'font-family="Segoe UI, Arial, sans-serif" font-weight="{weight}" '
                   f'fill="{color}">{escape(value)}</text>')

    rect(0, 0, width, height, "#ffffff")
    rect(0, 0, width, 5, SPEED)
    svg.append(f'<image x="30" y="30" width="70" height="70" '
               f'xlink:href="data:image/png;base64,{logo}"/>')
    label(117, 59, title, 34, weight=700)
    label(118, 91, subtitle, 21, MUTED)
    label(1244, 58, f"UltraZip {version}", 23, SPEED, 700, "end")
    label(1244, 90, "Median of 3 runs", 19, MUTED, anchor="end")

    rect(0, 123, width, 77, "#f2f4fa")
    label(36, 156, "BETLOG" if hardware else "Program and format", 21, weight=700)
    label(36, 183, "Preset / protection / device" if hardware else "Each tool reads its own file",
          17, MUTED)
    metrics = [
        ("Compress", "MiB/s", SPEED, max(r.create for r in rows)),
        ("Extract", "MiB/s", EXTRACT, max(r.extract for r in rows)),
        ("Archive size", "MiB", SIZE, min(r.size for r in rows)),
    ]
    speed_limit = 100 * ceil(max(max(r.create, r.extract) for r in rows) / 100)
    size_limit = 10 * ceil(max(r.size for r in rows) / 10)
    for i, (name, unit, color, _) in enumerate(metrics):
        x = 365 + i * 300
        label(x, 156, name, 22, color, 700)
        label(x + 278, 156, unit, 18, color, 600, "end")
        label(x, 183, "Lower is better" if i == 2 else "Higher is better", 17, MUTED)

    for index, row in enumerate(rows):
        y = 200 + index * 54
        if index % 2:
            rect(0, y, width, 54, "#f8f9fd")
        label(36, y + 34, row.name, 19 if hardware else 21, weight=600)
        for i, value in enumerate((row.create, row.extract, row.size)):
            _, _, color, best = metrics[i]
            limit = size_limit if i == 2 else speed_limit
            x = 365 + i * 300
            rect(x, y + 18, 182, 18, "#e9edf5", 3)
            bar = 182 * value / limit
            rect(x, y + 18, bar, 18, color, min(bar / 2, 3))
            label(x + 278, y + 34, f"{value:.2f}" if i == 2 else f"{value:,.1f}",
                  20, color if value == best else INK, 700 if value == best else 400, "end")

    rect(0, height - 73, width, 1, RULE)
    label(36, height - 29, "Windows 11   ·   Core i7-13700K   ·   96 GiB RAM", 18, MUTED)
    label(1244, height - 29,
          "RTX 5090   ·   CPU handles encryption" if hardware else "7-Zip 26.02   ·   WinRAR 7.20 beta 3",
          18, MUTED, anchor="end")
    svg.append("</svg>")
    return "".join(svg)


CHARTS = [
    ("standard", "benchmark", "Archive speed and size", "64 MiB   /   64 mixed files   /   Default settings"),
    ("silesia", "benchmark-defaults", "Silesia performance", "202.12 MiB   /   12 real files   /   Default settings"),
    ("silesia-fast", "benchmark-silesia", "Silesia performance", "202.12 MiB   /   12 real files   /   Fast presets"),
    ("betlog", "benchmark-devices", "BETLOG on CPU and GPU", "256 MiB   /   One mixed file   /   Plain and password-protected"),
]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "docs")
    parser.add_argument("--svg", action="store_true", help="Also export self-contained vector images.")
    args = parser.parse_args()
    try:
        from resvg_py import svg_to_bytes
    except ImportError:
        parser.error("Rendering charts requires python -m pip install resvg-py==0.6.0")
    logo = base64.b64encode((ROOT / "assets/ultrazip.png").read_bytes()).decode("ascii")
    args.out.mkdir(exist_ok=True, parents=True)
    for source, filename, title, subtitle in CHARTS:
        version, rows = measurements(ROOT / "benchmarks" / f"{source}.csv")
        svg = render(title, subtitle, version, rows, source == "betlog", logo)
        if args.svg:
            (args.out / f"{filename}.svg").write_text(svg, encoding="utf-8")
        output = args.out / f"{filename}.png"
        output.write_bytes(svg_to_bytes(svg_string=svg, zoom=2))
        print(f"{output}  ({len(rows)} rows)")


if __name__ == "__main__":
    main()
