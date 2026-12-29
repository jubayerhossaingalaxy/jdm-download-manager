; JDM Inno Setup script -- v0.6.9 install-layout
; Compile on Windows with Inno Setup 6 (free):
;   installer\build.ps1            (recommended: builds + stages + hashes)
;   ISCC.exe installer\jdm.iss     (manual; needs dist\JDM.exe staged first)
; Version can be overridden by build.ps1:  ISCC /DMyAppVersion=0.6.9 jdm.iss
; Unsigned build: Windows SmartScreen will warn (More info -> Run anyway).
; Clean-room: own name/icon/words; no IDM installer assets are used.
; WinDivert driver files are vendor-staged under installer\vendor\windivert\
; (official signed release only, never committed -- see that folder's
; README.md). Absent vendor files = warning + app-only installer; the
; extension + clipboard capture still work, network monitoring honestly
; reports unavailable. build.ps1 -RequireWinDivert makes absence fatal.

#define MyAppName "Jubayer Download Manager"
#ifndef MyAppVersion
  #define MyAppVersion "0.6.9"
#endif
#define MyAppPublisher "Jubayer Hossain"
#define MyAppExeName "JDM.exe"
#define MyMsgHostExeName "JDMMsgHost.exe"
#define MyNativeHostName "com.jubayerhossain.jdm"

; Optional payloads are included only when staged in dist\ / extension\dist\
; at compile time, so the script still compiles (app-only) before the
; extension/msghost build exists. build.ps1 stages all of them for release.
#define DistDir AddBackslash(SourcePath) + "..\dist\"
#define ExtDistDir AddBackslash(SourcePath) + "..\extension\dist\"
#define HasMsgHost FileExists(DistDir + "install-layout\JDM\JDMMsgHost.exe")
#define HasChromeExt FileExists(DistDir + "install-layout\JDM\JDMChromeExt.crx")
#define HasFirefoxExt FileExists(DistDir + "install-layout\JDM\jdmfirefox.xpi")
#define HasBrowser (HasMsgHost || HasChromeExt || HasFirefoxExt)

; WinDivert vendor sets (installer\vendor\windivert\<arch>\). A set counts
; only when BOTH the DLL and the signed .sys are staged; .cat/.inf are
; optional include-if-provided files (upstream's install mechanism needs
; only DLL + .sys beside the exe). License: first of LICENSE /
; LICENSE.txt / WinDivert-license.txt in the vendor root.
#define VendorDir AddBackslash(SourcePath) + "vendor\windivert\"
#define HasWinDivertX64 (FileExists(VendorDir + "x64\WinDivert.dll") && FileExists(VendorDir + "x64\WinDivert64.sys"))
#define HasWinDivertArm64 (FileExists(VendorDir + "arm64\WinDivert.dll") && FileExists(VendorDir + "arm64\WinDivertARM64.sys"))
#define HasWinDivert (HasWinDivertX64 || HasWinDivertArm64)
#define HasWinDivertX64Cat FileExists(VendorDir + "x64\WinDivert64.cat")
#define HasWinDivertX64Inf FileExists(VendorDir + "x64\windivert64.inf")
#define HasWinDivertArm64Cat FileExists(VendorDir + "arm64\WinDivertARM64.cat")
#define HasWinDivertArm64Inf FileExists(VendorDir + "arm64\windivertarm64.inf")
#if FileExists(VendorDir + "LICENSE")
  #define WinDivertLicenseFile "LICENSE"
#elif FileExists(VendorDir + "LICENSE.txt")
  #define WinDivertLicenseFile "LICENSE.txt"
#elif FileExists(VendorDir + "WinDivert-license.txt")
  #define WinDivertLicenseFile "WinDivert-license.txt"
#endif

#if !FileExists(DistDir + "install-layout\JDM\JDM.exe")
  #error staged layout not found -- run scripts/package-install-layout.py before compiling jdm.iss
#endif
#if !HasMsgHost
  #pragma warning "dist\JDMMsgHost.exe not staged: installer will have no native-messaging host"
#endif
#if !HasChromeExt && !HasFirefoxExt
  #pragma warning "extension\dist not staged: installer will have no browser extension files"
#endif
#if !HasWinDivert
  #pragma warning "WinDivert vendor files not staged (installer\vendor\windivert\): installer will have NO network-monitor driver; extension + clipboard capture still work. See installer\vendor\windivert\README.md"
#endif
#if (FileExists(VendorDir + "x64\WinDivert.dll") != FileExists(VendorDir + "x64\WinDivert64.sys"))
  #pragma warning "WinDivert x64 set is partial (DLL and WinDivert64.sys must both be staged): x64 driver skipped"
#endif
#if (FileExists(VendorDir + "arm64\WinDivert.dll") != FileExists(VendorDir + "arm64\WinDivertARM64.sys"))
  #pragma warning "WinDivert ARM64 set is partial (DLL and WinDivertARM64.sys must both be staged): ARM64 driver skipped"
#endif
#if HasWinDivert && !Defined(WinDivertLicenseFile)
  #pragma warning "WinDivert driver staged but no LICENSE file in installer\vendor\windivert\: stage the upstream license before a release build (LGPLv3 option)"
#endif

[Setup]
; AppId is stable across versions so upgrades replace the old install and
; keep settings. Do not change it.
AppId={{8F3A2C41-6B7D-4E91-9A20-4A444D000001}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppComments=Clean-room native download manager (Rust + Win32/Direct2D).
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
AllowNoIcons=yes
OutputDir=..\dist
OutputBaseFilename=JDM-Setup
SetupIconFile=..\resources\jdm.ico
UninstallDisplayIcon={app}\jdm.ico
UninstallDisplayName={#MyAppName} {#MyAppVersion}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Admin once at install (Program Files + HKLM native-host registration);
; the app itself runs as a normal user afterwards.
PrivilegesRequired=admin
MinVersion=10.0.10240
; Close a running JDM before replacing its files; do not relaunch it for
; the user (the post-install "Launch" checkbox covers that).
CloseApplications=yes
CloseApplicationsFilter={#MyAppExeName},{#MyMsgHostExeName}
RestartApplications=no
; Version resource of JDM-Setup.exe itself (filename stays the same across
; releases, so the version must be readable from file properties).
VersionInfoVersion={#MyAppVersion}.0
VersionInfoProductVersion={#MyAppVersion}.0
VersionInfoCompany={#MyAppPublisher}
VersionInfoProductName={#MyAppName}
VersionInfoDescription={#MyAppName} Setup
VersionInfoCopyright=Copyright (C) 2026 {#MyAppPublisher}
VersionInfoOriginalFileName=JDM-Setup.exe

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Types]
Name: "full"; Description: "Full installation"
Name: "compact"; Description: "Compact installation (app only)"
Name: "custom"; Description: "Custom installation"; Flags: iscustom

[Components]
Name: "main"; Description: "{#MyAppName} (main program)"; Types: full compact custom; Flags: fixed
#if HasWinDivert
; Mandatory per owner decision, so fixed in every type -- but only present
; at all when vendor files were staged (see warning above). If the driver
; service fails at install time the install continues honestly (see
; InstallWinDivertDriver in [Code]); extension + clipboard still work.
Name: "driver"; Description: "Network monitor driver (WinDivert, signed)"; Types: full compact custom; Flags: fixed
#endif
#if HasBrowser
Name: "browser"; Description: "Browser integration (Chrome / Edge / Firefox)"; Types: full custom
#endif
#if HasMsgHost
Name: "browser\msghost"; Description: "Native messaging host ({#MyMsgHostExeName})"; Types: full custom
#endif
#if HasChromeExt || HasFirefoxExt
Name: "browser\extension"; Description: "Browser extension files"; Types: full custom
#endif

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"
Name: "startup"; Description: "Start JDM with Windows"; GroupDescription: "Startup:"; Flags: unchecked

[Files]
; --- full install layout (docs/JDM-FULL-TREE-COLOR.txt), staged by
; scripts/package-install-layout.py into dist\install-layout\JDM\ ---
; Uninstall.exe is created by Inno Setup itself at install time.
Source: "..\dist\install-layout\JDM\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs; Components: main
Source: "..\resources\jdm.ico"; DestDir: "{app}"; Flags: ignoreversion; Components: main

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\jdm.ico"; Components: main
Name: "{group}\Uninstall {#MyAppName}"; Filename: "{uninstallexe}"; Components: main
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\jdm.ico"; Tasks: desktopicon; Components: main

[Registry]
; Install location/version, removed on uninstall.
Root: HKLM; Subkey: "Software\{#MyAppName}"; ValueType: string; ValueName: "InstallPath"; ValueData: "{app}"; Flags: uninsdeletekey; Components: main
Root: HKLM; Subkey: "Software\{#MyAppName}"; ValueType: string; ValueName: "Version"; ValueData: "{#MyAppVersion}"; Flags: uninsdeletekey; Components: main
; Auto-start. HKLM (not HKCU): the installer runs elevated, so HKCU would
; land in the installing admin's hive, not necessarily the user's.
Root: HKLM; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "JDM"; ValueData: """{app}\{#MyAppExeName}"""; Flags: uninsdeletevalue; Tasks: startup
#if HasMsgHost
; Native messaging host registration (Chrome / Edge share the Chrome JSON,
; Firefox uses its own). The JSON "path" is rewritten to the real {app}
; in [Code] after install, so a custom install folder still works.
Root: HKLM; Subkey: "Software\Google\Chrome\NativeMessagingHosts\{#MyNativeHostName}"; ValueType: string; ValueName: ""; ValueData: "{app}\JDMMsgHost.json"; Flags: uninsdeletekey; Components: browser\msghost
Root: HKLM; Subkey: "Software\Microsoft\Edge\NativeMessagingHosts\{#MyNativeHostName}"; ValueType: string; ValueName: ""; ValueData: "{app}\JDMMsgHost.json"; Flags: uninsdeletekey; Components: browser\msghost
Root: HKLM; Subkey: "Software\Mozilla\NativeMessagingHosts\{#MyNativeHostName}"; ValueType: string; ValueName: ""; ValueData: "{app}\JDMMsgHostMoz.json"; Flags: uninsdeletekey; Components: browser\msghost
#endif

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Launch {#MyAppName}"; Flags: nowait postinstall skipifsilent; Components: main
#if HasChromeExt || HasFirefoxExt
; Honest browser step: Chrome/Edge policy does not allow silently forcing
; an extension, so offer to open the staged extension folder and let the
; user add it in one click (load unpacked / about:debugging for Firefox).
Filename: "{win}\explorer.exe"; Parameters: """{app}"""; Description: "Open the browser extension folder (add it in Chrome/Edge/Firefox)"; Flags: nowait postinstall skipifsilent unchecked; Components: browser\extension
#endif

[UninstallDelete]
; Our own staged subfolders (registry keys/values are removed via the
; uninsdelete flags above; shortcuts via [Icons]). Downloaded files are
; never touched. Settings/history survive unless the user says otherwise
; in the uninstall prompt below.
Type: filesandordirs; Name: "{app}\Languages"
Type: filesandordirs; Name: "{app}\Toolbar"

[Code]
// --- WinDivert driver service ---------------------------------------------
// Architecture detection for the [Files] Check parameters and the service
// registration below. The Inno Setup process itself is 32-bit, so on ARM64
// Windows it runs emulated: PROCESSOR_ARCHITECTURE then reports the
// emulated arch and PROCESSOR_ARCHITEW6432 reports the real one (ARM64).
function IsArm64Windows: Boolean;
begin
  Result := (Uppercase(GetEnv('PROCESSOR_ARCHITEW6432')) = 'ARM64') or
            (Uppercase(GetEnv('PROCESSOR_ARCHITECTURE')) = 'ARM64');
end;

function IsX64Windows: Boolean;
begin
  // ArchitecturesAllowed=x64compatible already excludes 32-bit Windows,
  // so "not ARM64" here means native x64.
  Result := not IsArm64Windows;
end;

function WinDivertSysPath: String;
begin
  if IsArm64Windows then
    Result := ExpandConstant('{app}\WinDivertARM64.sys')
  else
    Result := ExpandConstant('{app}\WinDivert64.sys');
end;

// Register + validate the demand-start kernel service "WinDivert" (the
// upstream-fixed service name) with sc.exe. Honest failure contract: any
// failure is logged, shown once as a warning (never in silent mode), and
// installation CONTINUES -- browser extension + clipboard capture keep
// working and jdm-netmon reports DriverUnavailable. This procedure must
// never abort the install or claim the driver works when it does not.
procedure InstallWinDivertDriver;
var
  SysPath, ScExe: String;
  ResultCode: Integer;
  CreateOk, StartOk: Boolean;
begin
  SysPath := WinDivertSysPath;
  if not FileExists(SysPath) then
  begin
    Log('JDM: WinDivert driver file not installed (' + SysPath +
        '); network monitoring unavailable, extension + clipboard active');
    Exit;
  end;
  ScExe := ExpandConstant('{sys}\sc.exe');
  // Note the required space after each "key=" in sc.exe syntax.
  CreateOk := Exec(ScExe,
    'create WinDivert binPath= "' + SysPath +
    '" type= kernel start= demand DisplayName= "WinDivert"',
    '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  // 0 = created; 1073 = service already exists (e.g. another WinDivert
  // app, or a repair install) -- reuse it, do not fight over it.
  CreateOk := CreateOk and ((ResultCode = 0) or (ResultCode = 1073));
  Log('JDM: sc create WinDivert -> ' + IntToStr(ResultCode));
  StartOk := False;
  if CreateOk then
  begin
    StartOk := Exec(ScExe, 'start WinDivert', '', SW_HIDE,
      ewWaitUntilTerminated, ResultCode);
    // 0 = started (validates the signed .sys loads); 1056 = already
    // running. The driver may stop itself again when idle -- that is
    // upstream's on-demand design, not a failure.
    StartOk := StartOk and ((ResultCode = 0) or (ResultCode = 1056));
    Log('JDM: sc start WinDivert -> ' + IntToStr(ResultCode));
  end;
  if not (CreateOk and StartOk) then
  begin
    Log('JDM: WinDivert driver service could not be installed/started; ' +
        'continuing without network monitoring');
    if not WizardSilent then
      MsgBox('The WinDivert network-monitor driver could not be started.' +
             #13#10 + 'JDM is installed and browser extension + clipboard ' +
             'capture will work, but network monitoring will be ' +
             'unavailable until the driver problem is fixed (for example ' +
             'by repairing this installation as administrator).',
             mbInformation, MB_OK);
  end;
end;

// Stop + delete the driver service before uninstall removes its files.
// Failures are logged and ignored (1062 = not started, 1060 = no such
// service are both fine). The service name is shared with other WinDivert
// apps; one of those re-installs it on its next elevated WinDivertOpen(),
// per upstream's on-demand design.
procedure RemoveWinDivertDriver;
var
  ScExe: String;
  ResultCode: Integer;
begin
  ScExe := ExpandConstant('{sys}\sc.exe');
  if Exec(ScExe, 'stop WinDivert', '', SW_HIDE, ewWaitUntilTerminated,
          ResultCode) then
    Log('JDM: sc stop WinDivert -> ' + IntToStr(ResultCode));
  if Exec(ScExe, 'delete WinDivert', '', SW_HIDE, ewWaitUntilTerminated,
          ResultCode) then
    Log('JDM: sc delete WinDivert -> ' + IntToStr(ResultCode));
end;

// Rewrite the native-host JSON "path" from the placeholder default
// (C:\Program Files\Jubayer Download Manager\JDMMsgHost.exe, as shipped in
// extension\native-host\*.json) to the actual install folder, JSON-escaped.
procedure RewriteNativeHostJson(const FileName: String);
var
  Content, RealPath: String;
begin
  if not FileExists(FileName) then
    Exit;
  if not LoadStringFromFile(FileName, Content) then
  begin
    Log('JDM: could not read ' + FileName + ' to fix native-host path');
    Exit;
  end;
  RealPath := ExpandConstant('{app}\{#MyMsgHostExeName}');
  StringChangeEx(RealPath, '\', '\\', True);
  if StringChangeEx(Content,
       'C:\\Program Files\\Jubayer Download Manager\\JDMMsgHost.exe',
       RealPath, True) = 0 then
    Log('JDM: native-host placeholder path not found in ' + FileName);
  if not SaveStringToFile(FileName, Content, False) then
    Log('JDM: could not write ' + FileName + ' after fixing native-host path');
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    RewriteNativeHostJson(ExpandConstant(
      '{app}\JDMMsgHost.json'));
    RewriteNativeHostJson(ExpandConstant(
      '{app}\JDMMsgHostMoz.json'));
    // Files are in place; register/validate the driver service. Failure
    // inside is honest and non-fatal by design (see procedure above).
    InstallWinDivertDriver;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    // Before files are deleted: stop + delete the driver service so the
    // .sys is not locked / left registered pointing at a removed folder.
    RemoveWinDivertDriver;
  if CurUninstallStep = usPostUninstall then
  begin
    // Settings/history live in %APPDATA%\JDM, spool in %LOCALAPPDATA%\JDM.
    // Keep them by default (silent uninstall always keeps them); only an
    // explicit "No" deletes them. Note: elevated uninstall resolves these
    // constants for the admin account running the uninstaller.
    if not UninstallSilent then
    begin
      if MsgBox('Keep your JDM settings and download history?' + #13#10 +
                'Choose No to delete them as well. Downloaded files are ' +
                'never deleted either way.',
                mbConfirmation, MB_YESNO) = IDNO then
      begin
        DelTree(ExpandConstant('{userappdata}\JDM'), True, True, True);
        DelTree(ExpandConstant('{localappdata}\JDM'), True, True, True);
      end;
    end;
  end;
end;
