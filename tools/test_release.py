from datetime import datetime, timezone
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from release import should_publish, validate
from version import bump, bumped, current, parts

NOW = datetime(2026, 12, 28, 15, 45, tzinfo=timezone.utc)


def published(value, date):
    return dict(tagName="v" + value, publishedAt=date, isDraft=False, isPrerelease=False)


class ReleaseTests(unittest.TestCase):
    def test_feature_and_patch(self):
        self.assertEqual(bumped("2.8.12", "feature"), "2.9.0")
        self.assertEqual(bumped("2.9.12", "feature"), "3.0.0")
        self.assertEqual(bumped("3.0.12", "patch"), "3.0.13")
        for invalid in ("1.10.0", "1.9.01", "v1.1.1", "1.0", "1.0.-1"):
            with self.assertRaises(ValueError):
                parts(invalid)

    def test_first_version_and_missing_bumps(self):
        self.assertEqual(validate([("a", "0.1.0"), ("b", "0.1.1"), ("c", "0.2.0")]), "0.2.0")
        for values in (["1.0.0"], ["0.1.0", "0.1.0"], ["0.1.0", "0.1.2"]):
            with self.assertRaises(ValueError):
                validate(enumerate(values))

    def test_update_files_including_windows_line_endings(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name, section in [("Cargo.toml", "[package]"), ("Cargo.lock", "[[package]]")]:
                data = section + '\r\nname = "ultrazip"\r\nversion = "0.9.1"\r\n'
                (root / name).write_bytes(data.encode())
            (root / "README.md").write_bytes(b"# UltraZip 0.9.1\n")
            self.assertEqual(bump("feature", root), "1.0.0")
            self.assertEqual(current(root), "1.0.0")
            self.assertIn(b"\r\n", (root / "Cargo.lock").read_bytes())

    def test_daily_limit_in_manila(self):
        self.assertTrue(should_publish("0.1.0", [], NOW))
        yesterday = published("0.1.0", "2026-12-27T15:59:00Z")
        today = published("0.1.0", "2026-12-27T16:00:00Z")
        self.assertTrue(should_publish("0.1.1", [yesterday], NOW))
        self.assertFalse(should_publish("0.1.0", [yesterday], NOW))
        self.assertFalse(should_publish("0.1.1", [today], NOW))
        with self.assertRaises(ValueError):
            should_publish("0.1.0", [dict(today, isDraft=True)], NOW)


if __name__ == "__main__":
    unittest.main()
