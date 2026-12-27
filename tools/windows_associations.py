"""Exercise the installer in unique test-only Windows Shell classes."""
import ctypes
from pathlib import Path
import uuid
import winreg

CLASSES = r"Software\Classes" + "\\"
TEST_PRODUCT = "UltraZipTest"
OTHER_APP = "Other.TestReader"
OTHER_ICON = r"C:\OtherTestReader\custom.ico,0"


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

    def simulate_customization(self):
        for key, data in [(self.ext, OTHER_APP), (self.icon, OTHER_ICON)]:
            with winreg.CreateKey(winreg.HKEY_CURRENT_USER, CLASSES + key) as k:
                winreg.SetValueEx(k, "", 0, winreg.REG_SZ, data)

    def check_installed(self, custom=False):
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
        require(value(self.progid), None)
        require(value(self.progid + r"\shell\open\command"), None)
        require(value(self.open_with, self.progid), None)
        require(value(self.ext), OTHER_APP if custom else None)
        require(value(self.icon), OTHER_ICON if custom else None)

    def cleanup(self):
        # Only keys with a newly generated test suffix, never real associations.
        for key in (self.icon, self.open_with, self.ext, self.progid + r"\shell\open\command",
                    self.progid + r"\shell\open", self.progid + r"\shell",
                    self.progid + r"\DefaultIcon", self.progid):
            try:
                winreg.DeleteKey(winreg.HKEY_CURRENT_USER, CLASSES + key)
            except FileNotFoundError:
                pass
