"""Exercise the installer in unique test-only Windows Shell classes."""
import ctypes
from pathlib import Path
import sys
import uuid
import winreg
from xml.etree import ElementTree as ET

CLASSES = r"Software\Classes" + "\\"
TEST_PRODUCT = "UltraZipTest"
OTHER_APP = "Other.TestReader"
OTHER_ICON = r"C:\OtherTestReader\custom.ico,0"
MENU_CLASS = "{1881ECEB-46A5-4CDF-8DA5-E7A3280823A2}"
ARCHIVE_TYPES = "zip rar 7z cab tar gz bz2 xz zst lz4 br lzma tgz tbz tbz2 txz tzst tlz zstd zipx cbz cbr".split()


def check_dll(path):
    """Activate the installed DLL in a disposable process without registering it globally."""
    server = ctypes.WinDLL(str(path))
    require(server.DllCanUnloadNow(), 0)
    factory = ctypes.c_void_p()
    get_class = server.DllGetClassObject
    get_class.argtypes = (ctypes.c_void_p, ctypes.c_void_p, ctypes.POINTER(ctypes.c_void_p))
    iid = uuid.UUID("00000001-0000-0000-C000-000000000046")  # IClassFactory
    require(get_class(uuid.UUID(MENU_CLASS).bytes_le, iid.bytes_le, ctypes.byref(factory)), 0)
    require(server.DllCanUnloadNow(), 1)
    table = ctypes.cast(factory, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
    release = ctypes.WINFUNCTYPE(ctypes.c_uint, ctypes.c_void_p)(table[2])
    require(release(factory), 0)
    require(server.DllCanUnloadNow(), 0)


def query(extension, field):
    # ASSOCSTR_COMMAND = 1, ASSOCSTR_DEFAULTICON = 15. Ask the Shell what
    # Explorer will use, in addition to checking the registry values.
    fn = ctypes.WinDLL("shlwapi").AssocQueryStringW
    fn.argtypes = [ctypes.c_uint, ctypes.c_uint, ctypes.c_wchar_p, ctypes.c_wchar_p,
                   ctypes.c_wchar_p, ctypes.POINTER(ctypes.c_uint)]
    fn.restype = ctypes.c_long
    capacity = ctypes.c_uint(32768)
    text = ctypes.create_unicode_buffer(capacity.value)
    code = fn(0, field, extension, "open" if field == 1 else None, text, ctypes.byref(capacity))
    if code:
        raise OSError(f"Windows association lookup failed for {extension}, {field}: {code:#x}")
    return text.value


def value(key, name=""):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, CLASSES + key) as k:
            return winreg.QueryValueEx(k, name)[0]
    except FileNotFoundError:
        return None


def require(actual, expected):
    if actual != expected:
        raise RuntimeError(f"Expected {expected!r}, received {actual!r}")


class Registration:
    """The installer uses the same suffix for all keys in isolated runs."""

    def __init__(self, parent):
        suffix = TEST_PRODUCT + uuid.uuid4().hex
        self.directory = Path(parent) / suffix
        self.ext = ".betlog-" + suffix
        self.progid = "UltraZip.Betlog." + suffix
        self.icon = self.ext + r"\DefaultIcon"
        self.open_with = self.ext + r"\OpenWithProgids"
        self.menu_keys = [suffix + "\\" + kind + r"\shell\UltraZip.Archive" for kind in ("*", "Directory")]
        self.handler = suffix + "\\CLSID\\" + MENU_CLASS
        self.drop_handler = suffix + r"\Directory\shellex\DragDropHandlers\UltraZip"
        self.registered = suffix + r"\RegisteredApplications"
        self.capabilities = suffix + r"\Hacksider\UltraZip\Capabilities"
        self.classes = suffix + "\\Classes\\"

    def check_defaults(self, installed, custom):
        """Only inspect the isolated copy of the per-user registration."""
        def check(key, name, expected):
            require(value(key, name), expected if installed else None)

        check(self.registered, "UltraZip", CLASSES + self.capabilities)
        check(self.capabilities, "ApplicationName", "UltraZip")
        check(self.capabilities, "ApplicationIcon", f'"{self.directory / "ultrazip-desktop.exe"}",0')
        check(self.capabilities + r"\FileAssociations", self.ext, self.progid)
        for ext in ARCHIVE_TYPES:
            progid = "UltraZip." + ext
            extension = self.classes + "." + ext
            check(self.capabilities + r"\FileAssociations", "." + ext, progid)
            check(self.classes + progid + r"\shell\open\command", "",
                  f'"{self.directory / "ultrazip-desktop.exe"}" "%1"')
            check(self.classes + progid + r"\DefaultIcon", "", f'"{self.directory / "assets" / "ultrazip.ico"}",0')
            check(extension + r"\OpenWithProgids", progid, "")
            require(value(extension), OTHER_APP if custom and ext == "zip" else None)
        require(value(self.classes + r".zip\OpenWithProgids", OTHER_APP), "" if custom else None)

    def check_menu(self, version, enabled=True):
        server = self.handler + r"\InprocServer32"
        dll = self.directory / f"UltraZip-{version}-explorer.dll"
        require(value(server), str(dll) if enabled else None)
        require(value(server, "ThreadingModel"), "Apartment" if enabled else None)
        require(value(self.drop_handler), MENU_CLASS if enabled else None)
        icon = f'"{self.directory / "assets" / "ultrazip.ico"}",0'
        for key in self.menu_keys:
            for name, expected in [("MUIVerb", "UltraZip"), ("Icon", icon),
                                   ("ExplorerCommandHandler", MENU_CLASS),
                                   ("MultiSelectModel", "Player"), ("NeverDefault", "")]:
                require(value(key, name), expected if enabled else None)

    def check_local_manifest(self, version, signed):
        """Check the installed flyout without registering a real package in tests."""
        path = self.directory / "ExplorerMenu/AppxManifest.xml"
        require(path.exists(), not signed)
        if signed:
            return
        doc = ET.parse(path)
        identity = doc.find("{*}Identity")
        require(identity.get("Name"), "Hacksider.UltraZip.Explorer")
        require(identity.get("Version"), version + ".0")
        require(identity.get("Publisher"), "CN=UltraZip Local Development")
        server = doc.find(".//{*}Class")
        clsid = MENU_CLASS.strip("{}")
        require(server.get("Id"), clsid)
        require(server.get("Path"), f"UltraZip-{version}-explorer.dll")
        verbs = sorted((item.get("Type"), verb.get("Clsid"))
                       for item in doc.findall(".//{*}ItemType") for verb in item.findall("{*}Verb"))
        require(verbs, [("*", clsid), ("Directory", clsid)])

    def simulate_customization(self):
        for key, data in [(self.ext, OTHER_APP), (self.icon, OTHER_ICON), (self.classes + ".zip", OTHER_APP)]:
            with winreg.CreateKey(winreg.HKEY_CURRENT_USER, CLASSES + key) as k:
                winreg.SetValueEx(k, "", 0, winreg.REG_SZ, data)
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, CLASSES + self.classes + r".zip\OpenWithProgids") as k:
            winreg.SetValueEx(k, OTHER_APP, 0, winreg.REG_SZ, "")

    def check_installed(self, custom=False):
        self.check_defaults(True, custom)
        command = f'"{self.directory / "ultrazip-desktop.exe"}" "%1"'
        icon = f'"{self.directory / "assets" / "ultrazip.ico"}",0'
        require(value(self.ext), OTHER_APP if custom else self.progid)
        require(value(self.icon), OTHER_ICON if custom else icon)
        require(value(self.open_with, self.progid), "")
        require(value(self.progid + r"\DefaultIcon"), icon)
        require(value(self.progid + r"\shell\open\command"), command)
        if not custom:
            require(query(self.ext, 1), command)
            require(query(self.ext, 15).replace('"', ''), icon.replace('"', ''))

    def check_removed(self, custom=False):
        self.check_defaults(False, custom)
        require((self.directory / "ExplorerMenu/AppxManifest.xml").exists(), False)
        require(value(self.progid), None)
        require(value(self.progid + r"\shell\open\command"), None)
        require(value(self.open_with, self.progid), None)
        require(value(self.ext), OTHER_APP if custom else None)
        require(value(self.icon), OTHER_ICON if custom else None)

    def cleanup(self):
        # Only keys with a newly generated test suffix, never real associations.
        suffix = self.directory.name
        defaults = [self.registered, self.capabilities + r"\FileAssociations"]
        for ext in ARCHIVE_TYPES:
            defaults.extend([self.classes + "." + ext + r"\OpenWithProgids",
                             self.classes + "UltraZip." + ext + r"\DefaultIcon",
                             self.classes + "UltraZip." + ext + r"\shell\open\command"])
        for key in [self.handler + r"\InprocServer32", self.handler, self.drop_handler, *self.menu_keys, *defaults]:
            while key.startswith(suffix + "\\"):
                try:
                    winreg.DeleteKey(winreg.HKEY_CURRENT_USER, CLASSES + key)
                except (FileNotFoundError, PermissionError):
                    pass
                key = key.rsplit("\\", 1)[0]
        try:
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, CLASSES + suffix)
        except FileNotFoundError:
            pass
        for key in (self.icon, self.open_with, self.ext, self.progid + r"\shell\open\command",
                    self.progid + r"\shell\open", self.progid + r"\shell",
                    self.progid + r"\DefaultIcon", self.progid):
            try:
                winreg.DeleteKey(winreg.HKEY_CURRENT_USER, CLASSES + key)
            except FileNotFoundError:
                pass


if __name__ == "__main__":
    check_dll(Path(sys.argv[1]).resolve(strict=True))
