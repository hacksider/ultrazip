"""Validate commit versions and decide whether a GitHub build should publish."""
from datetime import datetime, timedelta, timezone
import json
import os
import subprocess

from version import ROOT, current, parts, verify_increment, version_in

MANILA = timezone(timedelta(hours=8))
# Keep this in sync with windows.yml. A late build can finish after midnight.
DAILY_CUTOFF = timedelta(hours=23, minutes=45)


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


def release_window(when):
    """Group publications by the most recent scheduled start, in Manila."""
    return (when.astimezone(MANILA) - DAILY_CUTOFF).date()


def should_publish(value, releases, now):
    window = release_window(now)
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
        if release_window(when) >= window:
            return False
    return True


def plan(value, env, now):
    manual = env.get("GITHUB_EVENT_NAME") == "workflow_dispatch"
    requested = env.get("GITHUB_EVENT_NAME") == "schedule" or (manual and env.get("PUBLISH") == "true")
    if not requested:
        return manual, False
    if env["GITHUB_REF"] != "refs/heads/" + env["DEFAULT_BRANCH"]:
        raise ValueError("Publish only from the default branch")
    releases = json.loads(subprocess.check_output([
        "gh", "release", "list", "--repo", env["GITHUB_REPOSITORY"], "--limit", "100",
        "--json", "tagName,isDraft,isPrerelease,publishedAt",
    ]))
    publish = should_publish(value, releases, now)
    return manual or publish, publish


def main():
    value = current()
    if validate(tracked_versions()) != value:
        raise ValueError("The checked-out version must match the committed version")
    build, publish = plan(value, os.environ, datetime.now(timezone.utc))
    outputs = [f"version={value}", f"build={str(build).lower()}",
               f"publish={str(publish).lower()}"]
    print("\n".join(outputs))
    if os.getenv("GITHUB_STEP_SUMMARY"):
        action = ("Build and publish" if publish else "Build installer only" if build else
                  "No new release due" if os.getenv("GITHUB_EVENT_NAME") == "schedule" else
                  "Commit versions validated")
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as writer:
            print(f"### UltraZip {value}\n\n{action}.", file=writer)
    if os.getenv("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as writer:
            print("\n".join(outputs), file=writer)


if __name__ == "__main__":
    main()
