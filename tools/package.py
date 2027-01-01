"""Build a portable, versioned Windows bundle from the locked Rust project."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import zipfile
from version import current

ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-pc-windows-msvc"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build_guide(folder, version, files):
    """Give users an unencrypted BETLOG they can double-click and extract."""
    cli = folder / "ultrazip.exe"
    destination = folder.parent / f"UltraZip-{version}-guide.betlog"
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as temp:
        staging = Path(temp) / "guide"
        restored = Path(temp) / "restored"
        archive = Path(temp) / destination.name
        expected = {}
        # Stage only the known documentation files, even on repeated builds
        # where the portable folder may contain other files.
        for source in files:
            if source.name != "LICENSE" and source.suffix not in (".md", ".csv", ".ico", ".png"):
                continue
            relative = source.relative_to(folder)
            target = staging / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(source, target)
            expected[relative] = digest(source)
        inputs = sorted({path.parts[0] for path in expected})
        subprocess.run([cli, "create", archive, *inputs], cwd=staging, check=True)
        subprocess.run([cli, "extract", archive, "-o", restored], check=True)
        actual = {p.relative_to(restored): digest(p) for p in restored.rglob("*") if p.is_file()}
        if actual != expected:
            raise RuntimeError("The BETLOG guide does not match the packaged documentation")
        archive.replace(destination)
        print(f"Verified all {len(actual)} files in {destination.name}")
    return destination


def notices(packages, output):
    """Collect manifests, attribution, and the notice files shipped in crates."""
    with output.open("w", encoding="utf-8") as dest:
        for package in sorted(packages, key=lambda p: (p["name"], p["version"])):
            if package["source"] is None:
                continue
            root = Path(package["manifest_path"]).parent
            print("=" * 72, file=dest)
            print(package["name"], package["version"], file=dest)
            print(package["repository"] or "", file=dest)
            print(*package["authors"], sep="\n", file=dest)
            print(package["license"] or "", file=dest)
            texts = {p for p in root.iterdir() if p.is_file() and p.name.lower().startswith(
                ("license", "licence", "notice", "copying", "unlicense", "copyright"))}
            if package["license_file"]:
                texts.add(root / package["license_file"])
            if package["name"] == "epaint_default_fonts":
                texts.update((root / "fonts").glob("*.txt"))
            for path in sorted(texts):
                print(f"\n{path.name}\n", file=dest)
                print(path.read_text(encoding="utf-8", errors="replace"), file=dest)


def build_installer(folder, version, icon, menu_id=None):
    candidates = [shutil.which("ISCC.exe")]
    for root in ("ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"):
        directory = Path(os.environ.get(root, ""))
        if root == "LOCALAPPDATA":
            directory /= "Programs"
        candidates.append(directory / "Inno Setup 6" / "ISCC.exe")
    iscc = next((p for p in candidates if p and Path(p).is_file()), None)
    if not iscc:
        raise SystemExit("Install Inno Setup 6 or add ISCC.exe to PATH.")
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as tmp:
        defines = []
        if not menu_id:
            # Keep the loose development manifest out of the portable bundle.
            from windows_identity import write_manifest
            _, menu_id = write_manifest(folder, version, Path(tmp), "CN=UltraZip Local Development")
            defines.append(f"/DMenuManifest={Path(tmp) / 'AppxManifest.xml'}")
        subprocess.run([iscc, "/Qp", f"/O{folder.parent}", *defines,
                        f"/DMenuIdentity={menu_id}", f"/DAppVersion={version}", f"/DBundleDir={folder}",
                        f"/DAppIcon={icon}", ROOT / "installer/UltraZip.iss"], check=True)
    return folder.parent / f"{folder.name}-setup.exe"


def smoke_test(setup, files, folder, version):
    # Test mode scopes the Windows classes to a unique temporary suffix.
    # Never change real .betlog defaults, program registration or shortcuts.
    from windows_associations import Registration

    flags = ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/ULTRAZIPTEST=1"]
    for scenario in ("clean", "existing", "reassigned", "menu-toggle"):
        with tempfile.TemporaryDirectory(dir=ROOT / "target", prefix="setup test ") as temp:
            reg = Registration(temp)
            dest = reg.directory
            try:
                if scenario == "existing":
                    reg.simulate_customization()
                try:
                    install = [setup, *flags, "/SP-", "/NOICONS", f"/DIR={dest}"]
                    subprocess.run(install, check=True, timeout=120)
                    installed = dest / "ultrazip.exe"
                    for file in files:
                        if digest(dest / file.relative_to(folder)) != digest(file):
                            raise RuntimeError(f"Installed file differs from portable copy: {file.name}")
                    if subprocess.check_output([installed, "--version"], text=True).strip() != "ultrazip " + version:
                        raise RuntimeError("Unexpected installed version")
                    reg.check_installed(custom=scenario == "existing")
                    reg.check_menu(version)
                    reg.check_local_manifest(version, signed=any(p.suffix == ".msix" for p in files))
                    if scenario == "clean":
                        subprocess.run([sys.executable, ROOT / "tools/windows_associations.py",
                                        dest / f"UltraZip-{version}-explorer.dll"], check=True, timeout=30)
                    if scenario == "menu-toggle":
                        for enabled in (False, True):
                            task = "explorermenu" if enabled else "!explorermenu"
                            subprocess.run([*install, f"/MERGETASKS={task}"], check=True, timeout=120)
                            reg.check_menu(version, enabled)
                            reg.check_installed()
                    if scenario == "reassigned":
                        reg.simulate_customization()
                finally:
                    uninstall = dest / "unins000.exe"
                    if uninstall.is_file():
                        subprocess.run([uninstall, *flags], check=True, timeout=120)
                reg.check_removed(custom=scenario in ("existing", "reassigned"))
                reg.check_menu(version, enabled=False)
                if any((dest / p.relative_to(folder)).exists() for p in files):
                    raise RuntimeError("Uninstaller left application files behind")
                print(f"Install, file hashes, CLI version, file association ({scenario}) and uninstall verified")
            finally:
                reg.cleanup()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--installer", action="store_true", help="Also build and verify the Windows setup EXE.")
    signing = parser.add_mutually_exclusive_group()
    signing.add_argument("--sign-certificate", metavar="THUMBPRINT",
                         help="Sign the Windows binaries, menu package and installer with a CurrentUser certificate.")
    signing.add_argument("--check-menu", action="store_true",
                         help="Also compile the Windows 11 identity and setup template without signing or registering.")
    args = parser.parse_args()
    if (args.sign_certificate or args.check_menu) and not args.installer:
        parser.error("Windows 11 menu options require --installer")
    os.chdir(ROOT)
    rust = subprocess.check_output(["rustc", "-vV"], text=True)
    if f"host: {TARGET}" not in rust:
        raise SystemExit(f"Run the Windows bundle build on {TARGET}.")
    build = subprocess.check_output(["cargo", "build", "--workspace", "--locked", "--release",
                                     "--message-format=json-render-diagnostics"])
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--filter-platform", TARGET, "--format-version", "1"]))
    project = next(p for p in metadata["packages"] if p["id"] == metadata["resolve"]["root"])
    version = project["version"]
    if current() != version:
        raise RuntimeError("Release version mismatch")
    events = (json.loads(line) for line in build.splitlines())
    out = next(Path(e["out_dir"]) for e in events
               if e["reason"] == "build-script-executed" and e["package_id"] == project["id"])
    binaries = Path(metadata["target_directory"]) / "release"
    name = f"UltraZip-{version}-windows-x64"
    folder = ROOT / "dist" / name
    folder.mkdir(parents=True, exist_ok=True)
    files = []
    for source in (binaries / "ultrazip-desktop.exe", binaries / "ultrazip.exe",
                   ROOT / "README.md", ROOT / "GUIDE.md", ROOT / "BETLOG.md", ROOT / "BENCHMARKS.md",
                   ROOT / "LICENSE"):
        files.append(Path(shutil.copy2(source, folder)))
    dll = folder / f"UltraZip-{version}-explorer.dll"
    files.append(Path(shutil.copy2(binaries / "ultrazip_explorer.dll", dll)))
    assets = folder / "assets"
    assets.mkdir(exist_ok=True)
    for source in (ROOT / "assets/ultrazip.png", ROOT / "assets/README.md", out / "ultrazip.ico"):
        files.append(Path(shutil.copy2(source, assets)))
    screens = folder / "docs"
    screens.mkdir(exist_ok=True)
    for chart in ("create", "extract", "benchmark", "benchmark-silesia",
                  "benchmark-defaults", "benchmark-devices", "benchmark-overall", "benchmark-zip",
                  "benchmark-200mb", "benchmark-native"):
        files.append(Path(shutil.copy2(ROOT / "docs" / f"{chart}.png", screens)))
    results = folder / "benchmarks"
    results.mkdir(exist_ok=True)
    for source in sorted((ROOT / "benchmarks").glob("*.csv")):
        files.append(Path(shutil.copy2(source, results)))
    files.append(folder / "THIRD_PARTY.txt")
    notices(metadata["packages"], files[-1])
    menu_id = None
    if args.sign_certificate:
        from windows_identity import identity
        package, menu_id = identity(folder, version, args.sign_certificate)
        files.append(package)
    sums = folder / "SHA256SUMS.txt"
    sums.write_text("".join(f"{digest(p)}  {p.relative_to(folder).as_posix()}\n" for p in files),
                    encoding="utf-8")
    files.append(sums)
    archive = folder.parent / f"{folder.name}.zip"
    with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED) as bundle:
        for path in files:
            bundle.write(path, path.relative_to(folder.parent).as_posix())
    with zipfile.ZipFile(archive) as bundle:
        if bundle.testzip() is not None:
            raise RuntimeError("Bundle CRC verification failed")
    subprocess.run([folder / "ultrazip.exe", "test", archive], check=True)
    outputs = [archive, build_guide(folder, version, files)]
    if args.installer:
        if args.check_menu:
            from windows_identity import verify_template
            verify_template(folder, version, build_installer)
        setup = build_installer(folder, version, assets / "ultrazip.ico", menu_id)
        if args.sign_certificate:
            from windows_identity import sign
            sign(setup, args.sign_certificate)
        smoke_test(setup, files, folder, version)
        outputs.append(setup)
    checksums = folder.parent / f"{folder.name}-SHA256SUMS.txt"
    checksums.write_text("".join(f"{digest(path)}  {path.name}\n" for path in outputs),
                         encoding="utf-8")
    print(checksums.read_text(encoding="utf-8"))


if __name__ == "__main__":
    main()
