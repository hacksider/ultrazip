"""Prepare signed and local development identities for the Windows 11 menu."""
import ctypes
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
from xml.etree import ElementTree as ET
from xml.sax.saxutils import escape
import zipfile

from version import ROOT, parts
from windows_associations import MENU_CLASS


def sdk(tool):
    path = shutil.which(tool)
    if path:
        return path
    base = Path(os.environ["ProgramFiles(x86)"]) / "Windows Kits/10/bin"
    matches = sorted(base.glob(f"10.*/x64/{tool}"),
                     key=lambda p: tuple(map(int, p.parents[1].name.split("."))))
    if not matches:
        raise RuntimeError(f"Install Windows SDK packaging tools ({tool})")
    return matches[-1]


def full_name(name, publisher, version):
    """Ask Windows for the exact package ID to remove on uninstall."""
    class PackageId(ctypes.Structure):
        _fields_ = [("reserved", ctypes.c_uint32), ("arch", ctypes.c_uint32),
                    ("version", ctypes.c_uint64), ("name", ctypes.c_wchar_p),
                    ("publisher", ctypes.c_wchar_p), ("resource", ctypes.c_wchar_p),
                    ("publisher_id", ctypes.c_wchar_p)]
    major, minor, build = parts(version)
    value = major << 48 | minor << 32 | build << 16
    package = PackageId(0, 9, value, name, publisher, "", None)  # PROCESSOR_ARCHITECTURE_AMD64
    convert = ctypes.WinDLL("kernel32").PackageFullNameFromId
    convert.argtypes = [ctypes.POINTER(PackageId), ctypes.POINTER(ctypes.c_uint32), ctypes.c_wchar_p]
    capacity = ctypes.c_uint32(256)
    text = ctypes.create_unicode_buffer(capacity.value)
    code = convert(ctypes.byref(package), ctypes.byref(capacity), text)
    if code:
        raise ctypes.WinError(code)
    if not re.fullmatch(r"[A-Za-z0-9._-]+", text.value):
        raise RuntimeError("Unexpected Windows package identifier")
    return text.value


def certificate_subject(thumbprint):
    # The private key stays in the current user's certificate provider.
    if not re.fullmatch(r"[0-9a-fA-F]{40}", thumbprint):
        raise ValueError("Specify a 40-digit certificate thumbprint from CurrentUser\\My")
    query = ("$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; "
             f"(Get-Item -LiteralPath 'Cert:\\CurrentUser\\My\\{thumbprint}').Subject")
    output = subprocess.check_output([
        Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe",
        "-NoLogo", "-NoProfile", "-NonInteractive", "-Command", query,
    ])
    subject = output.decode("utf-8-sig").strip()
    if not subject:
        raise ValueError("Missing signing certificate subject")
    return subject


def write_manifest(folder, version, payload, publisher):
    """Resolve both forms of Explorer registration from the same manifest."""
    source = ROOT / "installer/Explorer.appxmanifest"
    payload.mkdir(exist_ok=True)
    identity = (source.read_text(encoding="utf-8")
                .replace("@CLSID@", MENU_CLASS.strip("{}")).replace("@VERSION@", version)
                .replace("@PUBLISHER@", escape(publisher, {'"': '&quot;'})))
    (payload / "AppxManifest.xml").write_bytes(identity.encode("utf-8"))
    doc = ET.fromstring(identity)
    app = doc.find(".//{*}Application")
    name = doc.find("{*}Identity").attrib["Name"]
    for path in (app.attrib["Executable"], doc.find(".//{*}Class").attrib["Path"],
                 doc.find(".//{*}Logo").text):
        if not (folder / path).is_file():
            raise FileNotFoundError(f"Identity references missing file {path}")
    return doc, full_name(name, publisher, version)


def prepare(folder, version, work, publisher):
    """Create an identity-only package and link the matching staged desktop binary."""
    payload = work / "manifest"
    doc, full = write_manifest(folder, version, payload, publisher)
    name = doc.find("{*}Identity").attrib["Name"]
    app = doc.find(".//{*}Application")
    package = work / f"UltraZip-{version}-menu.msix"
    # External content deliberately lives beside the EXE. Microsoft's sparse
    # packaging instructions require /nv because these files are outside the MSIX.
    subprocess.run([sdk("MakeAppx.exe"), "pack", "/o", "/d", payload, "/nv", "/p", package], check=True)
    with zipfile.ZipFile(package) as archive:
        if archive.testzip() or archive.read("AppxManifest.xml") != (payload / "AppxManifest.xml").read_bytes():
            raise RuntimeError("Identity package manifest does not match its source")
    assembly = ET.Element("assembly", {"manifestVersion": "1.0", "xmlns": "urn:schemas-microsoft-com:asm.v1"})
    ET.SubElement(assembly, "assemblyIdentity", {"name": name, "version": version + ".0"})
    attrs = {"publisher": publisher, "packageName": name, "applicationId": app.attrib["Id"]}
    ET.SubElement(assembly, "msix", {"xmlns": "urn:schemas-microsoft-com:msix.v1", **attrs})
    sidecar = work / "app.manifest"
    ET.ElementTree(assembly).write(sidecar, xml_declaration=True, encoding="utf-8")
    desktop = folder / app.attrib["Executable"]
    resource = f"{desktop};#1"
    mt = sdk("mt.exe")
    subprocess.run([mt, "-nologo", "-manifest", sidecar, f"-outputresource:{resource}"], check=True)
    extracted = work / "embedded.manifest"
    subprocess.run([mt, "-nologo", f"-inputresource:{resource}", f"-out:{extracted}"], check=True)
    if ET.parse(extracted).find("{urn:schemas-microsoft-com:msix.v1}msix").attrib != attrs:
        raise RuntimeError("Desktop app identity and MSIX do not match")
    return package, full



def sign(path, thumbprint):
    tool = sdk("SignTool.exe")
    subprocess.run([tool, "sign", "/fd", "SHA256", "/sha1", thumbprint, path], check=True)
    subprocess.run([tool, "verify", "/pa", path], check=True)


def identity(folder, version, thumbprint):
    """Do not use a publisher's private key unless explicitly selected at build time."""
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as tmp:
        work = Path(tmp)
        publisher = certificate_subject(thumbprint)
        package, full = prepare(folder, version, work, publisher)
        for path in (package, folder / "ultrazip-desktop.exe", folder / "ultrazip.exe",
                     folder / f"UltraZip-{version}-explorer.dll"):
            sign(path, thumbprint)
        return Path(shutil.copy2(package, folder)), full


def verify_template(folder, version, build_installer):
    """Compile both the sparse package and the setup branch without registering anything."""
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as tmp:
        work = Path(tmp)
        preview = work / folder.name
        shutil.copytree(folder, preview)
        package, full = prepare(preview, version, work, "CN=UltraZip Packaging Test")
        shutil.copy2(package, preview)
        # Also run normal, non-sparse SDK validation using the referenced files.
        staged = work / "manifest"
        (staged / "assets").mkdir()
        for name in ("ultrazip-desktop.exe", f"UltraZip-{version}-explorer.dll", "assets/ultrazip.png"):
            shutil.copy2(preview / name, staged / name)
        subprocess.run([sdk("MakeAppx.exe"), "pack", "/o", "/d", staged, "/p", work / "validate.msix"],
                       check=True)
        setup = build_installer(preview, version, preview / "assets/ultrazip.ico", full)
        if not setup.is_file():
            raise RuntimeError("Setup for the Windows 11 menu failed to compile")
        print("Verified Windows 11 menu manifest, desktop identity and setup template", full)
