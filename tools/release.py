"""Validate commit versions and decide whether a GitHub build should publish."""
from datetime import datetime, timedelta, timezone
import json
import os
import subprocess

from version import ROOT, current, parts, verify_increment, version_in

MANILA = timezone(timedelta(hours=8))


def tracked_versions():
    revisions = subprocess.check_output(["git", "rev-list", "--reverse", "--first-parent", "HEAD"],
                                       cwd=ROOT, text=True).splitlines()
    for commit in revisions:
        manifest = subprocess.run(["git", "show", commit + ":Cargo.toml"], cwd=ROOT,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE, encoding="utf-8")
        if manifest.returncode:
            continue
        yield commit, version_in("Cargo.toml", manifest.stdout)


def validate(history):
    previous = None
    for commit, value in history:
        if previous is None:
            if value != "0.1.0":
                raise ValueError(f"{commit} must start the app at 0.1.0")
        else:
            try:
                verify_increment(previous, value)
            except ValueError as exc:
                raise ValueError(f"Version error at {commit}: {exc}") from exc
        previous = value
    if not previous:
        raise ValueError("No application history")
    return previous


def should_publish(value, releases, now):
    today = now.astimezone(MANILA).date()
    for release in releases:
        tag = release["tagName"]
        if not tag.startswith("v") or release["isPrerelease"]:
            continue
        try:
            published = parts(tag[1:])
        except ValueError:
            continue
        if release["isDraft"]:
            if published == parts(value):
                raise ValueError(f"Resolve the existing draft for {tag} before publishing")
            continue
        if published >= parts(value):
            return False
        when = datetime.fromisoformat(release["publishedAt"].replace("Z", "+00:00"))
        if when.astimezone(MANILA).date() == today:
            return False
    return True


def main():
    value = current()
    if validate(tracked_versions()) != value:
        raise ValueError("The checked-out version must match the committed version")
    event = os.getenv("GITHUB_EVENT_NAME")
    manual = event == "workflow_dispatch"
    requested = event == "schedule" or (manual and os.getenv("PUBLISH") == "true")
    publish = False
    if requested:
        if os.environ["GITHUB_REF"] != "refs/heads/" + os.environ["DEFAULT_BRANCH"]:
            raise ValueError("Publish only from the default branch")
        releases = json.loads(subprocess.check_output([
            "gh", "release", "list", "--repo", os.environ["GITHUB_REPOSITORY"], "--limit", "100",
            "--json", "tagName,isDraft,isPrerelease,publishedAt",
        ]))
        publish = should_publish(value, releases, datetime.now(timezone.utc))
    outputs = [f"version={value}", f"build={str(manual or publish).lower()}",
               f"publish={str(publish).lower()}"]
    print("\n".join(outputs))
    if os.getenv("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as writer:
            print("\n".join(outputs), file=writer)


if __name__ == "__main__":
    main()
