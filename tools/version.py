"""Synchronize the UltraZip release number and validate the next commit."""
import argparse
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
PATTERNS = {
    # Older commits predate the Explorer workspace.
    "Cargo.toml": r'(?m)^(?:\[package\]\nname = "ultrazip"|\[workspace.package\])\nversion = "([^"]+)"$',
    "Cargo.lock": r'(?m)^\[\[package\]\]\nname = "ultrazip(?:-explorer)?"\nversion = "([^"]+)"$',
    "README.md": r'^# UltraZip ([^\n]+)\n',
}


def parts(value):
    if not re.fullmatch(r"(0|[1-9]\d*)\.[0-9]\.(0|[1-9]\d*)", value, re.ASCII):
        raise ValueError(f"Invalid MAJOR.FEATURE.PATCH version {value!r}")
    numbers = tuple(map(int, value.split(".")))
    if max(numbers) > 65535:
        raise ValueError("Version component exceeds the Windows version field")
    return numbers


def bumped(value, kind):
    major, feature, patch = parts(value)
    if kind == "feature":
        major += (feature + 1) // 10
        feature = (feature + 1) % 10
        patch = 0
    elif kind == "patch":
        patch += 1
    else:
        raise ValueError(f"Unknown increment {kind!r}")
    result = f"{major}.{feature}.{patch}"
    parts(result)
    return result


def version_in(name, text):
    found = re.findall(PATTERNS[name], text.replace("\r\n", "\n"))
    if len(set(found)) != 1 or (len(found) > 1 and name != "Cargo.lock"):
        raise ValueError(f"Cannot identify one UltraZip version in {name}")
    parts(found[0])
    return found[0]


def current(root=ROOT):
    values = {name: version_in(name, (root / name).read_text(encoding="utf-8"))
              for name in PATTERNS}
    if len(set(values.values())) != 1:
        raise ValueError(f"Version mismatch in {values}")
    if (root / "explorer/Cargo.toml").exists():
        manifest = (root / "explorer/Cargo.toml").read_text(encoding="utf-8")
        lock = (root / "Cargo.lock").read_text(encoding="utf-8")
        if "version.workspace = true" not in manifest or len(re.findall(PATTERNS["Cargo.lock"], lock)) != 2:
            raise ValueError("The Explorer DLL must share the app version and lockfile")
    return values["Cargo.toml"]


def bump(kind, root=ROOT):
    new = bumped(current(root), kind)
    for name, pattern in PATTERNS.items():
        path = root / name
        original = path.read_bytes()
        newline = "\r\n" if b"\r\n" in original else "\n"
        text = original.decode("utf-8").replace("\r\n", "\n")
        for match in reversed(list(re.finditer(pattern, text))):
            start, end = match.span(1)
            text = text[:start] + new + text[end:]
        path.write_bytes(text.replace("\n", newline).encode("utf-8"))
    return current(root)


def verify_increment(old, new):
    if new not in (bumped(old, "feature"), bumped(old, "patch")):
        raise ValueError(f"{old} -> {new} is not one feature or patch increment")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["feature", "patch", "check"])
    parser.add_argument("--against", help="Validate one increment from this Git revision.")
    args = parser.parse_args()
    value = current() if args.action == "check" else bump(args.action)
    if args.against:
        previous = subprocess.check_output(["git", "show", f"{args.against}:Cargo.toml"],
                                           cwd=ROOT, encoding="utf-8")
        verify_increment(version_in("Cargo.toml", previous), value)
    print(value)


if __name__ == "__main__":
    main()
