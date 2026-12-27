{ Optional sparse identity for the Windows 11 first-level menu. The installer
  only ships this package when SignTool has validated its signature and trust. }
const
  MenuOwnerKey = 'Software\Hacksider\UltraZip';

function SupportsMenuIdentity: Boolean;
var
  OS: TWindowsVersion;
begin
  GetWindowsVersionEx(OS);
  Result := OS.Build >= 22000;
end;

function RunPackageCommand(Script: String): Boolean;
var
  Code: Integer;
begin
  Result := Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    '-NoLogo -NoProfile -NonInteractive -Command "$ErrorActionPreference=''Stop''; ' + Script + '"',
    ExpandConstant('{app}'), SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
  if not Result then
    Log('Windows package management returned ' + IntToStr(Code));
end;

procedure RemoveMenuIdentity;
var
  Owner: String;
begin
  if TestInstall or (not SupportsMenuIdentity) then exit;
  if not RegQueryStringValue(HKCU, MenuOwnerKey, 'MenuOwner', Owner) then exit;
  if CompareText(Owner, ExpandConstant('{app}')) <> 0 then exit;
  { Match the exact package name this installer recorded. Neither the install
    directory nor user-controlled registry data is interpolated into a command. }
  if RunPackageCommand(
    '$old=(Get-ItemProperty -LiteralPath ''HKCU:\Software\Hacksider\UltraZip'').MenuIdentity; ' +
    'Get-AppxPackage -Name ''Hacksider.UltraZip.Explorer'' | ' +
    'Where-Object { $_.PackageFullName -eq $old } | Remove-AppxPackage') then begin
    RegDeleteValue(HKCU, MenuOwnerKey, 'MenuOwner');
    RegDeleteValue(HKCU, MenuOwnerKey, 'MenuIdentity');
    RegDeleteKeyIfEmpty(HKCU, MenuOwnerKey);
  end;
end;

procedure CurStepChanged(Step: TSetupStep);
begin
  if (Step <> ssPostInstall) or TestInstall or (not SupportsMenuIdentity) then exit;
  RemoveMenuIdentity;
#ifdef MenuIdentity
  if WizardIsTaskSelected('explorermenu') then begin
    if RunPackageCommand(
      'Add-AppxPackage -Path ''.\UltraZip-{#AppVersion}-menu.msix'' -ExternalLocation $PWD.Path; ' +
      'if (-not (Get-AppxPackage -Name ''Hacksider.UltraZip.Explorer'' | ' +
      'Where-Object { $_.PackageFullName -eq ''{#MenuIdentity}'' })) { exit 1 }') then begin
      RegWriteStringValue(HKCU, MenuOwnerKey, 'MenuOwner', ExpandConstant('{app}'));
      RegWriteStringValue(HKCU, MenuOwnerKey, 'MenuIdentity', '{#MenuIdentity}');
    end else
      SuppressibleMsgBox('Windows could not register the first-level menu. ' +
        'UltraZip is available under Show more options in File Explorer.',
        mbInformation, MB_OK, IDOK);
  end;
#endif
end;
