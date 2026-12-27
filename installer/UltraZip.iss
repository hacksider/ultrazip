; Build with python tools/package.py --installer. The package script supplies
; the version, compiled application icon and the staged portable directory.
#ifndef AppVersion
  #error Use tools/package.py to supply the Cargo version.
#endif

[Setup]
AppId={code:ProductId}
UsePreviousLanguage=no
AppName=UltraZip
AppVersion={#AppVersion}
AppPublisher=UltraZip
AppPublisherURL=https://github.com/hacksider/ultrazip
AppSupportURL=https://github.com/hacksider/ultrazip/issues
VersionInfoVersion={#AppVersion}.0
VersionInfoTextVersion={#AppVersion}
VersionInfoProductVersion={#AppVersion}.0
VersionInfoProductTextVersion={#AppVersion}
VersionInfoDescription=UltraZip installer
DefaultDirName={localappdata}\Programs\UltraZip
DefaultGroupName=UltraZip
DisableProgramGroupPage=yes
DisableDirPage=no
AllowNoIcons=yes
PrivilegesRequired=lowest
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=UltraZip-{#AppVersion}-windows-x64-setup
SetupIconFile={#AppIcon}
UninstallDisplayIcon={app}\ultrazip-desktop.exe
CreateUninstallRegKey=not TestInstall
WizardStyle=modern
Compression=lzma2/fast
SolidCompression=yes
CloseApplications=no
RestartApplications=no

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "{#BundleDir}\ultrazip-desktop.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BundleDir}\ultrazip.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BundleDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BundleDir}\BETLOG.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BundleDir}\BENCHMARKS.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BundleDir}\THIRD_PARTY.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BundleDir}\SHA256SUMS.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BundleDir}\assets\*"; DestDir: "{app}\assets"; Flags: ignoreversion
Source: "{#BundleDir}\benchmarks\*.csv"; DestDir: "{app}\benchmarks"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\UltraZip"; Filename: "{app}\ultrazip-desktop.exe"; Check: not TestInstall
Name: "{userdesktop}\UltraZip"; Filename: "{app}\ultrazip-desktop.exe"; Tasks: desktopicon; Check: not TestInstall

[Run]
Filename: "{app}\ultrazip-desktop.exe"; Description: "Open UltraZip"; Flags: nowait postinstall skipifsilent; Check: not TestInstall

[Code]
function TestInstall: Boolean;
begin
  Result := ExpandConstant('{param:ULTRAZIPTEST|0}') = '1';
end;

function ProductId(Param: String): String;
begin
  Result := 'hacksider.UltraZip';
  if TestInstall then
    Result := Result + '.IsolatedTest';
end;
