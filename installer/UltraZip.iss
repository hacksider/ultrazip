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
Name: "explorermenu"; Description: "Add UltraZip to the File Explorer right-click menu"
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "{#BundleDir}\ultrazip-desktop.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BundleDir}\ultrazip.exe"; DestDir: "{app}"; Flags: ignoreversion
; A versioned DLL lets setup upgrade while an Explorer window still has the old one loaded.
Source: "{#BundleDir}\UltraZip-{#AppVersion}-explorer.dll"; DestDir: "{app}"; Flags: replacesameversion
#ifdef MenuManifest
; Isolated tests inspect the manifest on any build host without registering it.
Source: "{#MenuManifest}"; DestDir: "{app}\ExplorerMenu"; Flags: ignoreversion; Tasks: explorermenu; Check: TestInstall or SupportsLocalMenu
#else
Source: "{#BundleDir}\UltraZip-{#AppVersion}-menu.msix"; DestDir: "{app}"; Flags: ignoreversion
#endif
Source: "{#BundleDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BundleDir}\GUIDE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BundleDir}\BETLOG.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BundleDir}\BENCHMARKS.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BundleDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BundleDir}\THIRD_PARTY.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BundleDir}\SHA256SUMS.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BundleDir}\assets\*"; DestDir: "{app}\assets"; Flags: ignoreversion
Source: "{#BundleDir}\docs\*.png"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "{#BundleDir}\benchmarks\*.csv"; DestDir: "{app}\benchmarks"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\UltraZip"; Filename: "{app}\ultrazip-desktop.exe"; Check: not TestInstall
Name: "{userdesktop}\UltraZip"; Filename: "{app}\ultrazip-desktop.exe"; Tasks: desktopicon; Check: not TestInstall

[Registry]
; One native cascading command handles files, folders and multiple selections.
; Only the dedicated UltraZip command and COM class are removed on opt-out.
Root: HKCU; Subkey: "{code:MenuKey|handler}"; ValueType: string; ValueData: "UltraZip Explorer menu"; Tasks: explorermenu; Flags: uninsdeletekey
Root: HKCU; Subkey: "{code:MenuKey|handler}\InprocServer32"; ValueType: string; ValueData: "{app}\UltraZip-{#AppVersion}-explorer.dll"; Tasks: explorermenu
Root: HKCU; Subkey: "{code:MenuKey|handler}\InprocServer32"; ValueType: string; ValueName: "ThreadingModel"; ValueData: "Apartment"; Tasks: explorermenu
Root: HKCU; Subkey: "{code:MenuKey|handler}"; Flags: deletekey; Tasks: not explorermenu
Root: HKCU; Subkey: "{code:MenuKey|file}"; ValueType: string; ValueName: "MUIVerb"; ValueData: "UltraZip"; Tasks: explorermenu; Flags: uninsdeletekey
Root: HKCU; Subkey: "{code:MenuKey|file}"; ValueType: string; ValueName: "ExplorerCommandHandler"; ValueData: "{code:MenuClass}"; Tasks: explorermenu
Root: HKCU; Subkey: "{code:MenuKey|file}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: explorermenu
Root: HKCU; Subkey: "{code:MenuKey|file}"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\assets\ultrazip.ico"",0"; Tasks: explorermenu
Root: HKCU; Subkey: "{code:MenuKey|file}"; ValueType: string; ValueName: "NeverDefault"; Tasks: explorermenu
Root: HKCU; Subkey: "{code:MenuKey|file}"; Flags: deletekey; Tasks: not explorermenu
Root: HKCU; Subkey: "{code:MenuKey|folder}"; ValueType: string; ValueName: "MUIVerb"; ValueData: "UltraZip"; Tasks: explorermenu; Flags: uninsdeletekey
Root: HKCU; Subkey: "{code:MenuKey|folder}"; ValueType: string; ValueName: "ExplorerCommandHandler"; ValueData: "{code:MenuClass}"; Tasks: explorermenu
Root: HKCU; Subkey: "{code:MenuKey|folder}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: explorermenu
Root: HKCU; Subkey: "{code:MenuKey|folder}"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\assets\ultrazip.ico"",0"; Tasks: explorermenu
Root: HKCU; Subkey: "{code:MenuKey|folder}"; ValueType: string; ValueName: "NeverDefault"; Tasks: explorermenu
Root: HKCU; Subkey: "{code:MenuKey|folder}"; Flags: deletekey; Tasks: not explorermenu
Root: HKCU; Subkey: "{code:MenuKey|drop}"; ValueType: string; ValueData: "{code:MenuClass}"; Tasks: explorermenu; Flags: uninsdeletekey
Root: HKCU; Subkey: "{code:MenuKey|drop}"; Flags: deletekey; Tasks: not explorermenu

; Use a per-user ProgID. Keep existing handlers, manual icon overrides and
; Windows UserChoice intact. Only an unclaimed extension gets a default.
Root: HKCU; Subkey: "Software\Classes\{code:ArchiveClass}"; ValueType: string; ValueName: ""; ValueData: "UltraZip BETLOG archive"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{code:ArchiveClass}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\assets\ultrazip.ico"",0"
Root: HKCU; Subkey: "Software\Classes\{code:ArchiveClass}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\ultrazip-desktop.exe"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\{code:ArchiveExtension}"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\{code:ArchiveExtension}"; ValueType: string; ValueName: ""; ValueData: "{code:ArchiveClass}"; Check: ExtensionAvailable
Root: HKCU; Subkey: "Software\Classes\{code:ArchiveExtension}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\assets\ultrazip.ico"",0"; Flags: uninsdeletekeyifempty; Check: IconAvailable
Root: HKCU; Subkey: "Software\Classes\{code:ArchiveExtension}\OpenWithProgids"; ValueType: string; ValueName: "{code:ArchiveClass}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty

; Offer UltraZip as a candidate. Only Windows changes the user's choice.
Root: HKCU; Subkey: "{code:AppKey|RegisteredApplications}"; ValueType: string; ValueName: "UltraZip"; ValueData: "{code:AppKey|Hacksider\UltraZip\Capabilities}"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "{code:AppKey|Hacksider\UltraZip}"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "{code:AppKey|Hacksider\UltraZip\Capabilities}"; ValueType: string; ValueName: "ApplicationName"; ValueData: "UltraZip"; Flags: uninsdeletekey
Root: HKCU; Subkey: "{code:AppKey|Hacksider\UltraZip\Capabilities}"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Create, browse, test and extract compressed files and archives."
Root: HKCU; Subkey: "{code:AppKey|Hacksider\UltraZip\Capabilities}"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: """{app}\ultrazip-desktop.exe"",0"
Root: HKCU; Subkey: "{code:AppKey|Hacksider\UltraZip\Capabilities\FileAssociations}"; ValueType: string; ValueName: "{code:ArchiveExtension}"; ValueData: "{code:ArchiveClass}"

; Compound TAR names use their outermost suffix in Windows.
#dim ArchiveTypes[22] {"zip", "rar", "7z", "cab", "tar", "gz", "bz2", "xz", "zst", "lz4", "br", "lzma", "tgz", "tbz", "tbz2", "txz", "tzst", "tlz", "zstd", "zipx", "cbz", "cbr"}
#define TypeIndex
#sub RegisterArchive
  #define Ext ArchiveTypes[TypeIndex]
  #define ProgId "UltraZip." + Ext
Root: HKCU; Subkey: "{code:AppKey|Hacksider\UltraZip\Capabilities\FileAssociations}"; ValueType: string; ValueName: ".{#Ext}"; ValueData: "{#ProgId}"
Root: HKCU; Subkey: "{code:AppKey|Classes\{#ProgId}}"; ValueType: string; ValueData: "UltraZip {#UpperCase(Ext)} archive"; Flags: uninsdeletekey
Root: HKCU; Subkey: "{code:AppKey|Classes\{#ProgId}\DefaultIcon}"; ValueType: string; ValueData: """{app}\assets\ultrazip.ico"",0"
Root: HKCU; Subkey: "{code:AppKey|Classes\{#ProgId}\shell\open\command}"; ValueType: string; ValueData: """{app}\ultrazip-desktop.exe"" ""%1"""
Root: HKCU; Subkey: "{code:AppKey|Classes\.{#Ext}}"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "{code:AppKey|Classes\.{#Ext}\OpenWithProgids}"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
#endsub
#for {TypeIndex = 0; TypeIndex < DimOf(ArchiveTypes); TypeIndex++} RegisterArchive

[Run]
Filename: "{app}\ultrazip-desktop.exe"; Description: "Open UltraZip"; Flags: nowait postinstall skipifsilent; Check: not TestInstall

[Code]
function TestInstall: Boolean;
begin
  Result := ExpandConstant('{param:ULTRAZIPTEST|0}') = '1';
end;

#include "Identity.iss"

function ProductId(Param: String): String;
begin
  Result := 'hacksider.UltraZip';
  if TestInstall then
    Result := Result + '.IsolatedTest';
end;

function MenuClass(Param: String): String;
begin
  Result := '{1881ECEB-46A5-4CDF-8DA5-E7A3280823A2}';
end;

function AppKey(Param: String): String;
begin
  Result := 'Software\';
  if TestInstall then
    Result := Result + 'Classes\' + ExtractFileName(ExpandConstant('{app}')) + '\';
  Result := Result + Param;
end;

function MenuKey(Param: String): String;
begin
  Result := 'Software\Classes\';
  if TestInstall then
    Result := Result + ExtractFileName(ExpandConstant('{app}')) + '\';
  if Param = 'handler' then
    Result := Result + 'CLSID\' + MenuClass('')
  else if Param = 'file' then
    Result := Result + '*\shell\UltraZip.Archive'
  else if Param = 'drop' then
    Result := Result + 'Directory\shellex\DragDropHandlers\UltraZip'
  else
    Result := Result + 'Directory\shell\UltraZip.Archive';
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
    RemoveMenuIdentity;
    Key := 'Software\Classes\' + ArchiveExtension('');
    if RegQueryStringValue(HKCU, 'Software\Classes\' + ArchiveClass('') + '\shell\open\command', '', Command)
      and (CompareText(Command, ExpandConstant('"{app}\ultrazip-desktop.exe" "%1"')) = 0) then begin
      RemoveIfOurs(Key, ArchiveClass(''));
      RemoveIfOurs(Key + '\DefaultIcon', ExpandConstant('"{app}\assets\ultrazip.ico",0'));
    end;
  end;
end;
