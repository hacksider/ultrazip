"""Build the same 200 MB folder from pinned public test data on every run."""
import hashlib
import os
from pathlib import Path
import shutil
import tarfile
import urllib.request
import zipfile

from benchmark import SILESIA_SHA256
from compare import prepare

BYTES = 200_000_000
SVS = "https://assets.science.nasa.gov/content/dam/science/cds/svs/a000000/"
PLANETARY = "https://assets.science.nasa.gov/content/dam/science/psd/"
# Staged path, length, SHA-256, source URL. No media is redistributed.
MEDIA = {
    "africa.jpg": ("images/earth-04000.jpg", 1553406,
                  "f8c69f4ae8cbdfe899fd5210c4d9267241b67293b16d0e54ea7a7563714b9840",
                  SVS + "a005500/a005570/Earth_wAtmos_spin_02-04000-still.jpg"),
    "clouds.jpg": ("images/earth-01000.jpg", 1507502,
                  "cd653b212cfc26a0ec08c0121bab4a8dcd94c801e1059576d9d40b1570695cae",
                  SVS + "a005500/a005570/Earth_wAtmos_spin_02-01000-still.jpg"),
    "earth.mp4": ("videos/earth.mp4", 33126802,
                  "a9d75037ff87d600639b064c16dbfa2f6862b18e2d6e8c117c0b23827fa79b4b",
                  SVS + "a005500/a005570/Earth_wAtmos_spin_02_1080p60.mp4"),
    "night.jpg": ("images/earth-05500.jpg", 1476970,
                  "d3362351a8b59b4f2eefb4ce25e2772cee809579b1e726ae958bfbac09f07040",
                  SVS + "a005500/a005570/Earth_wAtmos_spin_02-05500-still.jpg"),
    "oceans.mp4": ("videos/oceans.mp4", 37352835,
                  "7d2448e470a445f9237285dbf1265173a72d78b35bd5d6c83a0801f736d4cdf0",
                  SVS + "a004800/a004823/OceanDrain_withColorbar_HW5x3_810p30.mp4"),
    "planets.pdf": ("documents/planets.pdf", 5155974,
                  "2280fa3e302774d2681a98ba5ff33e7dc3bc63440d13b01453ec1bda36f32b5a",
                  "https://www.nasa.gov/wp-content/uploads/2011/05/solar_system_lithograph_set.pdf"),
    "rover.mp3": ("audio/rover.mp3", 31366058,
                  "0e82048ffc9cd6f071232fd4345921890f6ab211b1f1c27819cd7b2ba7d63bf4",
                  PLANETARY + "mars/downloadable_items/4/5/45853_RAW_AUDIO_-_mic_00000008_000_001011.mp3"),
    "west.jpg": ("images/blue-marble.jpg", 151828,
                  "08c1326a6f63fcc7999afeef703acbd9e4f29a4a97bbe69db73212cd3a110773",
                  PLANETARY + "solar/2023/09/1/1-bluemarble_west-1.jpg"),
    "wind.wav": ("audio/wind.wav", 3474680,
                  "91fa1e9312217bf6da367ea280a8cf9f5e59cfd1be74f3bdab8784fbf51a11fc",
                  PLANETARY + "mars/downloadable_items/4/5/45704_1st_Sounds_from_Mars_filters_out_rover_self-noise.wav"),
}
SILESIA = {
    "dickens": "documents/dickens.txt",
    "reymont": "documents/reymont.pdf",
    "ooffice": "software/office.bin",
    "osdb": "data/records.db",
    "samba": "software/samba.tar",
    "sao": "data/stars.bin",
    "x-ray": "images/x-ray.img",
}


def verified(path, length, digest, url, download):
    if not path.exists() and download:
        path.parent.mkdir(exist_ok=True, parents=True)
        with urllib.request.urlopen(url, timeout=120) as response:
            data = response.read(length + 1)
        if len(data) != length or hashlib.sha256(data).hexdigest() != digest:
            raise ValueError(f"Unexpected download from {url}")
        with path.open("xb") as output:
            output.write(data)
    if not path.is_file():
        raise FileNotFoundError(f"Missing {path}. Supply the file or rerun with --download.")
    if path.stat().st_size != length or hashlib.sha256(path.read_bytes()).hexdigest() != digest:
        raise ValueError(f"Unexpected input at {path}")


def build(folder, cache, silesia, download=False):
    """Create only new files. All original data stays in the local cache."""
    verified(silesia, 67633896, SILESIA_SHA256, "https://mattmahoney.net/dc/silesia.zip", download)
    folder.mkdir()
    prepare(folder / "project", "project", silesia)
    for name, (rel, length, digest, url) in MEDIA.items():
        verified(cache / name, length, digest, url, download)
        (folder / rel).parent.mkdir(exist_ok=True)
        shutil.copyfile(cache / name, folder / rel)
    with zipfile.ZipFile(silesia) as src:
        for name, rel in SILESIA.items():
            (folder / rel).parent.mkdir(exist_ok=True)
            (folder / rel).write_bytes(src.read(name))
        with src.open("xml") as stream, tarfile.open(fileobj=stream, mode="r|") as xml:
            for entry in xml:
                if not entry.isfile() or Path(entry.name).name != entry.name or not entry.name.endswith(".xml"):
                    raise ValueError(f"Unexpected XML entry {entry.name}")
                with xml.extractfile(entry) as content, (folder / "data" / entry.name).open("xb") as dst:
                    shutil.copyfileobj(content, dst)
        # Fill only the last few megabytes with a real excerpt. No zero padding.
        remaining = BYTES - sum(p.stat().st_size for p in folder.rglob("*") if p.is_file())
        if not 0 < remaining <= src.getinfo("webster").file_size:
            raise ValueError("Unexpected fixed input size")
        with src.open("webster") as text:
            (folder / "documents/webster-excerpt.txt").write_bytes(text.read(remaining))
    for path in folder.rglob("*"):
        if path.is_file():
            # File timestamps can affect ZIP metadata. Give all writers the same fixed values.
            os.utime(path, (1704067200, 1704067200))
