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
ChangesAssociations=yes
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
Source: "{#BundleDir}\docs\*.png"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "{#BundleDir}\benchmarks\*.csv"; DestDir: "{app}\benchmarks"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\UltraZip"; Filename: "{app}\ultrazip-desktop.exe"; Check: not TestInstall
Name: "{userdesktop}\UltraZip"; Filename: "{app}\ultrazip-desktop.exe"; Tasks: desktopicon; Check: not TestInstall

[Registry]
; Use a per-user ProgID. Keep existing handlers, manual icon overrides and
; Windows UserChoice intact. Only an unclaimed extension gets a default.
Root: HKCU; Subkey: "Software\Classes\{code:ArchiveClass}"; ValueType: string; ValueName: ""; ValueData: "UltraZip BETLOG archive"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{code:ArchiveClass}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\assets\ultrazip.ico"",0"
Root: HKCU; Subkey: "Software\Classes\{code:ArchiveClass}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\ultrazip-desktop.exe"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\{code:ArchiveExtension}"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\{code:ArchiveExtension}"; ValueType: string; ValueName: ""; ValueData: "{code:ArchiveClass}"; Check: ExtensionAvailable
Root: HKCU; Subkey: "Software\Classes\{code:ArchiveExtension}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\assets\ultrazip.ico"",0"; Flags: uninsdeletekeyifempty; Check: IconAvailable
Root: HKCU; Subkey: "Software\Classes\{code:ArchiveExtension}\OpenWithProgids"; ValueType: string; ValueName: "{code:ArchiveClass}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty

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

function ArchiveExtension(Param: String): String;
begin
  Result := '.betlog';
  if TestInstall then
    Result := Result + '-' + ExtractFileName(ExpandConstant('{app}'));
end;

function ArchiveClass(Param: String): String;
begin
  Result := 'UltraZip.Betlog';
  if TestInstall then
    Result := Result + '.' + ExtractFileName(ExpandConstant('{app}'));
end;

function ExtensionAvailable: Boolean;
var
  Existing: String;
begin
  Result := (not RegQueryStringValue(HKCR, ArchiveExtension(''), '', Existing))
    or (Existing = '') or (CompareText(Existing, ArchiveClass('')) = 0);
end;

function IconAvailable: Boolean;
var
  Existing: String;
begin
  Result := (not RegQueryStringValue(HKCR, ArchiveExtension('') + '\DefaultIcon', '', Existing))
    or (Existing = '');
end;

procedure RemoveIfOurs(Key, Expected: String);
var
  Existing: String;
begin
  if RegQueryStringValue(HKCU, Key, '', Existing) and (CompareText(Existing, Expected) = 0) then
    RegDeleteValue(HKCU, Key, '');
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Key, Command: String;
begin
  if Step = usUninstall then begin
    Key := 'Software\Classes\' + ArchiveExtension('');
    if RegQueryStringValue(HKCU, 'Software\Classes\' + ArchiveClass('') + '\shell\open\command', '', Command)
      and (CompareText(Command, ExpandConstant('"{app}\ultrazip-desktop.exe" "%1"')) = 0) then begin
      RemoveIfOurs(Key, ArchiveClass(''));
      RemoveIfOurs(Key + '\DefaultIcon', ExpandConstant('"{app}\assets\ultrazip.ico",0'));
    end;
  end;
end;
