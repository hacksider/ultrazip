from datetime import datetime, timedelta, timezone
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from release import DAILY_CUTOFF, MANILA, plan, should_publish, validate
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
        yesterday = published("0.1.0", "2026-12-28T15:44:59Z")
        today = published("0.1.0", "2026-12-28T15:45:00Z")
        self.assertTrue(should_publish("0.1.1", [yesterday], NOW))
        self.assertFalse(should_publish("0.1.0", [yesterday], NOW))
        self.assertFalse(should_publish("0.1.1", [today], NOW))
        with self.assertRaises(ValueError):
            should_publish("0.1.0", [dict(today, isDraft=True)], NOW)

    def test_workspace_updates_the_explorer_dll_together_with_the_app(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "explorer").mkdir()
            (root / "explorer/Cargo.toml").write_text('[package]\nname = "ultrazip-explorer"\nversion.workspace = true\n')
            (root / "Cargo.toml").write_text('[workspace.package]\nversion = "0.9.1"\n')
            (root / "README.md").write_text("# UltraZip 0.9.1\n")
            lock = root / "Cargo.lock"
            lock.write_text("".join(f'[[package]]\nname = "{name}"\nversion = "0.9.1"\n'
                                    for name in ("ultrazip", "ultrazip-explorer", "other")))
            self.assertEqual(bump("feature", root), "1.0.0")
            self.assertEqual(lock.read_text().count("1.0.0"), 2)
            lock.write_text(lock.read_text().replace("1.0.0", "1.0.1", 1))
            with self.assertRaises(ValueError):
                current(root)

    def test_midnight_build_does_not_delay_tomorrows_changes(self):
        late = published("0.1.0", "2026-12-28T16:03:00Z")
        self.assertFalse(should_publish("0.1.1", [late], NOW + timedelta(hours=1)))
        self.assertTrue(should_publish("0.1.1", [late], NOW + timedelta(days=1)))
        self.assertFalse(should_publish("0.1.0", [late], NOW + timedelta(days=1)))
        self.assertTrue(should_publish("0.1.0", [dict(late, isPrerelease=True)], NOW))

    def test_schedule_matches_release_cutoff(self):
        start = NOW.astimezone(MANILA).replace(hour=0, minute=0) + DAILY_CUTOFF
        utc = start.astimezone(timezone.utc)
        workflow = Path(__file__).resolve().parents[1] / ".github/workflows/windows.yml"
        self.assertIn(f"- cron: '{utc.minute} {utc.hour} * * *'", workflow.read_text(encoding="utf-8"))

    @patch("release.subprocess.check_output")
    def test_scheduled_manual_and_push_runs(self, query):
        env = dict(GITHUB_REF="refs/heads/main", DEFAULT_BRANCH="main",
                   GITHUB_REPOSITORY="example/ultrazip", GITHUB_EVENT_NAME="push")
        self.assertEqual(plan("0.1.0", env, NOW), (False, False))
        manual = dict(env, GITHUB_EVENT_NAME="workflow_dispatch")
        self.assertEqual(plan("0.1.0", manual, NOW), (True, False))
        with self.assertRaises(ValueError):
            plan("0.1.0", dict(manual, PUBLISH="true", GITHUB_REF="refs/heads/other"), NOW)
        query.assert_not_called()
        daily = dict(env, GITHUB_EVENT_NAME="schedule")
        query.return_value = b"[]"
        self.assertEqual(plan("0.1.0", daily, NOW), (True, True))
        query.return_value = json.dumps([published("0.1.0", "2026-12-27T16:02:00Z")])
        self.assertEqual(plan("0.1.0", daily, NOW), (False, False))
        self.assertEqual(plan("0.1.1", daily, NOW), (True, True))
        self.assertEqual(plan("0.1.0", dict(manual, PUBLISH="true"), NOW), (True, False))
        self.assertEqual(plan("0.1.1", dict(manual, PUBLISH="true"), NOW), (True, True))


if __name__ == "__main__":
    unittest.main()
