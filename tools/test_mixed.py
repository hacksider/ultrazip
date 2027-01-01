"""Audit the measurements and user-visible values without rendering or downloading."""
from collections import Counter
import itertools
from statistics import mean
import struct
import unittest
from xml.etree import ElementTree

from bench_mixed import APPS, plans
from mixed_report import PUBLISHED, TASKS, draw, read, speed_summary, summarize, validate_manifest


class MixedComparisonTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.count, cls.digest = validate_manifest(PUBLISHED / "mixed-files.csv")

    def test_200_mb_folder_has_media_text_data_code_and_documents(self):
        rows = read(PUBLISHED / "mixed-files.csv")
        self.assertEqual(self.count, 106)
        expected = {"mp4", "mp3", "wav", "rs", "pdf", "txt", "jpg", "png", "db", "tar", "csv", "xml"}
        self.assertTrue(expected.issubset({r["file"].split(".")[-1] for r in rows}))
        self.assertEqual(sum(int(row["bytes"]) for row in rows), 200_000_000)

    def test_order_balances_every_writer_and_reader(self):
        rounds = [jobs for trial, jobs in plans() if trial]
        cases = set(itertools.product(APPS, ("plain", "password")))
        for column in zip(*rounds):
            self.assertEqual({(w, p) for w, p, _ in column}, cases)
        for case in cases:
            orders = [readers for jobs in rounds for w, p, readers in jobs if (w, p) == case]
            self.assertEqual(set(orders), set(itertools.permutations(APPS)))
        neighbors = Counter((a[:2], b[:2]) for jobs in rounds for a, b in zip(jobs, jobs[1:]))
        self.assertEqual(neighbors, Counter(itertools.permutations(cases, 2)))

    def test_charts_are_linked_and_packaged(self):
        root = PUBLISHED.parent
        readme = (root / "README.md").read_text(encoding="utf-8")
        report = (root / "BENCHMARKS.md").read_text(encoding="utf-8")
        package = (root / "tools/package.py").read_text(encoding="utf-8")
        for name in ("benchmark-200mb", "benchmark-native"):
            link = f"docs/{name}.png"
            self.assertIn(link, readme)
            self.assertIn(link, report)
            self.assertIn(f'"{name}"', package)
            with (root / link).open("rb") as stream:
                header = stream.read(24)
            self.assertEqual(header[:8], b"\x89PNG\r\n\x1a\n")
            self.assertEqual(struct.unpack_from(">II", header, 16), (2560, 1644))

    def test_readme_zip_summary_matches_measurements(self):
        readme = (PUBLISHED.parent / "README.md").read_text(encoding="utf-8").replace("**", "")
        results, version = summarize(read(PUBLISHED / "mixed-zip.csv"), self.digest)
        self.assertIn(f"UltraZip {version}", readme)
        for r in results:
            create, extract, encrypt, decrypt = r.times
            self.assertIn(f"| {r.app} | {create:.2f} s | {extract:.2f} s | {r.plain / 1e6:.1f} MB |", readme)
            if r.app == "UltraZip":
                self.assertIn(f"{encrypt:.2f} s", readme)
                self.assertIn(f"{decrypt:.2f} s", readme)

    def test_means_sizes_and_speed_claims_match_all_measurements(self):
        for native in (False, True):
            rows = read(PUBLISHED / ("mixed-native.csv" if native else "mixed-zip.csv"))
            results, version = summarize(list(reversed(rows)), self.digest, native)
            svg = draw(results, version, self.count, native, published=True)
            text = list(ElementTree.fromstring(svg).itertext())
            for r in results:
                timings = []
                for mode, job in TASKS:
                    samples = [float(row["seconds"]) for row in rows
                               if (row["app"], row["protection"], row["operation"]) == (r.app, mode, job)]
                    self.assertEqual(len(samples), 6 if native or job == "create" else 18)
                    timings.append(mean(samples))
                self.assertAlmostEqual(r.average, mean(timings))
                self.assertIn(f"{r.average:.2f} s", text)
                self.assertIn(f"{r.plain / 1e6:.1f} MB", text)
                for mode, size in (("plain", r.plain), ("password", r.protected)):
                    expected = [int(row["archive_bytes"]) for row in rows
                                if (row["writer"], row["protection"], row["operation"]) == (r.app, mode, "create")]
                    self.assertEqual(size, mean(expected))
            claim = speed_summary(results, native)
            self.assertIn(claim, text)
            winner, *rest = sorted(results, key=lambda r: r.average)
            if rest[0].average / winner.average >= 1.005:
                self.assertTrue(claim.startswith(winner.app))
                for i, r in enumerate(rest):
                    if native:
                        action = "less" if i else "less time"
                        self.assertIn(f"{100 * (1 - winner.average / r.average):.0f}% {action} than {r.app}", claim)
                    else:
                        self.assertIn(f"{100 * (r.average / winner.average - 1):.0f}% faster than {r.app}", claim)

    def test_mismatched_inputs_or_failed_trials_cannot_be_charted(self):
        raw = read(PUBLISHED / "mixed-zip.csv")
        for rows in (raw[1:], raw + [raw[0]], [dict(raw[0], seconds="NaN"), *raw[1:]],
                     [dict(raw[0], folder_sha256="0" * 64), *raw[1:]],
                     [dict(raw[0], archive_sha256="0" * 64), *raw[1:]],
                     [dict(raw[0], operation="extract"), *raw[1:]]):
            with self.assertRaises(ValueError):
                summarize(rows, self.digest)


if __name__ == "__main__":
    unittest.main()
