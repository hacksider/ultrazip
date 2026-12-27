"""Check the data behind the comparison charts without requiring a renderer."""
import csv
from statistics import median
import unittest

from benchmark import MIB, ROOT
from benchmark_chart import difference
from compare import LAYOUTS, commands
from compare_report import ORDER, PROFILES, overview, summarize, zip_chart


class ComparisonTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with (ROOT / "benchmarks/overall.csv").open(encoding="utf-8") as stream:
            cls.raw = list(csv.DictReader(stream))

    def test_time_and_speed_change_have_opposite_directions(self):
        # Two seconds at baseline and one second now means double the speed.
        self.assertEqual(difference(2, 1), "+100.0%")
        self.assertEqual(difference(1, 2), "−50.0%")
        self.assertEqual(difference(1, 1), "0%")

    def test_background_zip_window_preserves_normal_priority(self):
        for preset in PROFILES:
            for cmd in commands({"WinRAR": "WinRAR.exe"}, "WinRAR", "zip", preset, "created.zip"):
                self.assertIn("-ibck", cmd)
                self.assertIn("-ri8", cmd)
        # Archive the pilot for transparency but never combine the two runs.
        with (ROOT / "benchmarks/overall-background.csv").open(encoding="utf-8") as stream:
            pilot = list(csv.DictReader(stream))
        self.assertEqual(summarize(pilot)[1:], summarize(self.raw)[1:])
        with self.assertRaises(ValueError):
            summarize(self.raw + pilot)

    def test_medians_cover_every_configuration_and_input(self):
        totals, version, mib, count = summarize(self.raw)
        self.assertGreaterEqual(count, 5)
        self.assertEqual(len(totals), 2 * len(ORDER) + 3)
        self.assertEqual(len(self.raw), count * len(LAYOUTS) * len(totals))
        self.assertEqual(summarize(reversed(self.raw)), (totals, version, mib, count))
        for profile in PROFILES:
            for vendor, fmt in ORDER:
                values = [r for r in self.raw if r["profile"] == profile
                          and r["tool"] == vendor and r["format"] == fmt]
                result = totals[profile, vendor, fmt]
                for field, actual in (("create_seconds", result.create), ("extract_seconds", result.extract),
                                      ("archive_bytes", result.size * MIB), ("source_bytes", mib * MIB)):
                    total = sum(median(float(r[field]) for r in values if r["layout"] == src)
                                for src in LAYOUTS)
                    self.assertAlmostEqual(actual, total)

    def test_incomplete_or_inconsistent_comparisons_are_rejected(self):
        for rows in (self.raw[1:], self.raw + self.raw[:1],
                     [dict(self.raw[0], source_bytes="1"), *self.raw[1:]],
                     [dict(self.raw[0], extract_seconds="nan"), *self.raw[1:]]):
            with self.assertRaises(ValueError):
                summarize(rows)

    def test_neutral_zip_has_one_size_and_no_creation_time(self):
        results = summarize(self.raw)[0]
        neutral = [r for key, r in results.items() if key[0] == "identical"]
        self.assertEqual(len(neutral), 3)
        self.assertEqual(len({r.size for r in neutral}), 1)
        self.assertTrue(all(r.create == 0 for r in neutral))
        rows = [r.copy() for r in self.raw]
        next(r for r in rows if r["profile"] == "identical")["archive_bytes"] = 1
        with self.assertRaises(ValueError):
            summarize(rows)

    def test_both_charts_show_measured_values_and_matching_baselines(self):
        data = summarize(self.raw)
        results = data[0]
        overall = overview(*data)
        zips = zip_chart(*data)
        for svg in (overall, zips):
            self.assertNotIn("13700K", svg)  # Don't imply a local re-run used the published hardware.
            self.assertNotIn("7-Zip 26.02", svg)
        self.assertEqual(overall.count(">Baseline</text>"), 2)
        self.assertEqual(zips.count(">Baseline</text>"), 3)
        for (preset, tool, fmt), r in results.items():
            reference = results[preset, "7-Zip", "zip"]
            label = "Baseline" if r is reference else difference(reference.seconds, r.seconds)
            if preset != "identical":
                for text in (label, f"{r.size:.2f}", f"{r.seconds:.2f}"):
                    self.assertIn(f">{text}</text>", overall)
            if fmt == "zip":
                for text in (label, f"{r.size:.2f}", f"{r.extract:.3f}"):
                    self.assertIn(f">{text}</text>", zips)
                if preset != "identical":
                    self.assertIn(f">{r.create:.3f}</text>", zips)
                    self.assertIn(f">{r.seconds:.3f}</text>", zips)


if __name__ == "__main__":
    unittest.main()
