"""Cross-check release archives with independent tools and the Python stdlib.

All data and passwords here are disposable test fixtures. The reference CLIs
receive a public test string as an argument. UltraZip receives it on stdin.
"""
import bz2
import gzip
import hashlib
import lzma
from pathlib import Path
import random
import subprocess
import tarfile
import tempfile
import zipfile

try:
    import brotli
except ImportError:
    brotli = None

from benchmark import MIB, PROGRAMS, ROOT, find, hashes

UZ = ROOT / "target/release/ultrazip.exe"
RAR = find("rar", PROGRAMS / "WinRAR" / "Rar.exe")
SEVEN = find("7z", PROGRAMS / "7-Zip" / "7z.exe")
SECRET = "public-test-string"


def run(folder, *cmd, secret=None, succeeds=True):
    result = subprocess.run(cmd, cwd=folder, input=(secret or "").encode(),
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=180)
    if (result.returncode == 0) != succeeds:
        raise RuntimeError(f"Unexpected exit code {result.returncode}: {cmd}\n"
                           f"{result.stdout.decode(errors='replace')}")
    return result.stdout


def sha(path):
    return hashlib.sha256(path.read_bytes()).digest()


def main():
    if not RAR or not SEVEN:
        raise SystemExit("This optional interoperability suite needs WinRAR and 7-Zip.")
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as temp:
        root = Path(temp)
        base = root / "docs"
        base.mkdir()
        (base / "empty").mkdir()
        (base / "zero").touch()
        (base / "unicode 名.txt").write_bytes("Hello, 世界!\n".encode() * 25000)
        (base / "sample").write_bytes(random.Random(678).randbytes(5 * MIB + 9))
        expected = {p.name: sha(p) for p in base.iterdir() if p.is_file()}

        def verify(name):
            out = root / name / "docs"
            if not (out / "empty").is_dir() or {p.name: sha(p) for p in out.iterdir() if p.is_file()} != expected:
                raise RuntimeError(f"File mismatch for {name}")

        cuda = b"unavailable" not in run(root, UZ, "info")
        pairs = [("cpu", "cuda"), ("cuda", "cpu")] if cuda else [("cpu", "cpu")]
        for writer, reader in pairs:
            archive = writer + ".betlog"
            run(root, UZ, "create", archive, base, "--level", "fast", "--device", writer,
                "--password-stdin", secret=SECRET)
            run(root, UZ, "extract", archive, "-o", "from-" + writer, "--device", reader,
                "--password-stdin", secret=SECRET)
            verify("from-" + writer)
            print(f"Encrypted BETLOG {writer} -> {reader} OK")

        for ext in ["rar", "zip", "7z"]:
            archive = "protected." + ext
            run(root, UZ, "create", archive, base, "--password-stdin", secret=SECRET)
            run(root, SEVEN, "x", "-p" + SECRET, "-ofrom-" + ext, archive)
            verify("from-" + ext)
            if ext == "rar":
                run(root, RAR, "t", "-cfg-", "-p" + SECRET, archive)
            print(f"UltraZip -> independent {ext} reader OK")

        for name, password in [("parts", None), ("private", SECRET)]:
            args = ["--password-stdin"] if password else []
            run(root, UZ, "create", name + ".rar", base, "--split", "2MB", *args, secret=password)
            parts = sorted(root.glob(name + ".part*.rar"))
            if len(parts) < 3 or any(p.stat().st_size > 2_000_000 for p in parts):
                raise RuntimeError("Unexpected RAR volume count or size")
            dest = "winrar-" + name
            run(root, RAR, "x", "-cfg-", "-p" + (password or "-"), name + ".part1.rar", dest + "/")
            verify(dest)
            print(f"UltraZip multipart RAR ({name}) -> WinRAR OK")

        # These entries each exceed a normal compression group. Verify that
        # parallel preparation kept file order, passwords and checksums intact.
        medium = root / "medium"
        medium.mkdir()
        for i in range(3):
            data = random.Random(i).randbytes(64 * 1024)
            (medium / f"piece-{i}.bin").write_bytes(data * (148 + 24 * i))
        medium_hashes = hashes(medium)
        for ext in ("zip", "7z"):
            archive = "medium." + ext
            dest = "parallel-" + ext
            run(root, UZ, "create", archive, medium, "-j", "8", "--password-stdin", secret=SECRET)
            run(root, SEVEN, "x", "-p" + SECRET, "-o" + dest, archive)
            if hashes(root / dest / "medium") != medium_hashes:
                raise RuntimeError(f"Parallel {ext} extraction mismatch")
            print(f"Parallel encrypted {ext} -> 7-Zip OK")

        for archive, writer in [
            ("solid.rar", [RAR, "a", "-cfg-", "-s", "-hp" + SECRET]),
            ("split.rar", [RAR, "a", "-cfg-", "-v2m", "-hp" + SECRET]),
            ("visible.rar", [RAR, "a", "-cfg-", "-p" + SECRET]),
            ("legacy.zip", [SEVEN, "a", "-p" + SECRET, "-mem=ZipCrypto"]),
            ("aes.zip", [SEVEN, "a", "-p" + SECRET, "-mem=AES256"]),
            ("encrypted.7z", [SEVEN, "a", "-p" + SECRET, "-mhe=on"]),
        ]:
            run(root, *writer, archive, "docs")
            if archive == "split.rar":
                archive = sorted(root.glob("split.part*.rar"))[0].name
            dest = "out-" + archive
            run(root, UZ, "extract", archive, "-o", dest, "--password-stdin",
                secret="invalid", succeeds=False)
            if (root / dest).exists():
                raise RuntimeError("Destination appeared after a failed password check")
            run(root, UZ, "extract", archive, "-o", dest, "--password-stdin", secret=SECRET)
            verify(dest)
            partial = root / ("selected-" + archive)
            run(root, UZ, "extract", archive, "-o", partial, "--password-stdin",
                "--include", "docs/unicode 名.txt", "--include", "docs/zero", secret=SECRET)
            selected = {p.name: sha(p) for p in (partial / "docs").iterdir()}
            if selected != {name: expected[name] for name in ("unicode 名.txt", "zero")}:
                raise RuntimeError(f"Selection mismatch for {archive}")
            print(f"{archive} -> UltraZip OK")

        streams = [("gz", gzip.decompress), ("bz2", bz2.decompress), ("xz", lzma.decompress),
                   ("lzma", lzma.decompress)]
        if brotli:
            streams.append(("br", brotli.decompress))
        payload = (base / "sample").read_bytes()
        for ext, decode in streams:
            archive = root / ("data." + ext)
            run(root, UZ, "create", archive, base / "sample")
            if decode(archive.read_bytes()) != payload:
                raise RuntimeError("Stream mismatch")
            print(f"Python {ext} verification OK")
        external = [("lzma", lzma.compress(payload, format=lzma.FORMAT_ALONE))]
        if brotli:
            external.append(("br", brotli.compress(payload, quality=3)))
        for ext, stream in external:
            (root / f"external.{ext}").write_bytes(stream)
            run(root, UZ, "extract", "external." + ext, "-o", "external-" + ext)
            if (root / ("external-" + ext) / "external").read_bytes() != payload:
                raise RuntimeError("External stream mismatch")
            print(f"Python {ext} -> UltraZip OK")

        # Cabinet files have no empty directory records.
        run(root, UZ, "create", "empty-folder.cab", base, succeeds=False)
        (base / "empty").rmdir()
        run(root, UZ, "create", "docs.cab", base)
        run(root, SEVEN, "x", "-ofrom-cab", "docs.cab")
        cab_output = root / "from-cab" / "docs"
        if {p.name: sha(p) for p in cab_output.iterdir()} != expected:
            raise RuntimeError("CAB mismatch")
        print("UltraZip CAB -> 7-Zip OK")
        makecab = find("makecab", root / "absent")
        if makecab:
            for codec in ("MSZIP", "LZX"):
                run(root, makecab, "/D", "CompressionType=" + codec, "docs\\sample", codec + ".cab")
                run(root, UZ, "extract", codec + ".cab", "-o", codec)
                if sha(root / codec / "sample") != expected["sample"]:
                    raise RuntimeError("Windows cabinet mismatch")
                print(f"Windows MakeCab {codec} -> UltraZip OK")
        run(root, UZ, "create", "check.zip", base)
        with zipfile.ZipFile(root / "check.zip") as z:
            if z.testzip() is not None:
                raise RuntimeError("ZIP CRC mismatch")
        run(root, UZ, "create", "check.tar.gz", base)
        with tarfile.open(root / "check.tar.gz") as tar:
            if tar.extractfile("docs/sample").read() != (base / "sample").read_bytes():
                raise RuntimeError("TAR mismatch")
        print("Python ZIP and TAR.GZ verification OK")
        for name, ext in [("lz4", "lz4"), ("zstd", "zst")]:
            codec = find(name, root / "absent")
            if codec:
                run(root, UZ, "create", "check." + ext, base / "sample")
                run(root, codec, "-t", "check." + ext)
                print(f"{name} verification OK")
        lz4 = find("lz4", root / "absent")
        if lz4 and cuda:
            run(root, UZ, "create", "cuda.tar.lz4", base, "--device", "cuda")
            run(root, lz4, "-d", "cuda.tar.lz4", "decoded.tar")
            with tarfile.open(root / "decoded.tar") as tar:
                for name, checksum in expected.items():
                    if hashlib.sha256(tar.extractfile("docs/" + name).read()).digest() != checksum:
                        raise RuntimeError("CUDA LZ4 data mismatch")
            print("CUDA -> lz4 CLI and Python TAR verification OK")


if __name__ == "__main__":
    main()
