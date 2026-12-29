; JDM Inno Setup script -- Phase 3, v0.3.0
; Compile on Windows with Inno Setup 6 (free):
;   installer\build.ps1            (recommended: builds + stages + hashes)
;   ISCC.exe installer\jdm.iss     (manual; needs dist\JDM.exe staged first)
; Version can be overridden by build.ps1:  ISCC /DMyAppVersion=0.3.0 jdm.iss
; Unsigned build: Windows SmartScreen will warn (More info -> Run anyway).
; Clean-room: own name/icon/words; no IDM installer assets are used.

#define MyAppName "Jubayer Download Manager"
#ifndef MyAppVersion
  #define MyAppVersion "0.3.0"
#endif
#define MyAppPublisher "Jubayer Hossain"
#define MyAppExeName "JDM.exe"
#define MyMsgHostExeName "jdm-msghost.exe"
#define MyNativeHostName "com.jubayerhossain.jdm"

; Optional payloads are included only when staged in dist\ / extension\dist\
; at compile time, so the script still compiles (app-only) before the
; extension/msghost build exists. build.ps1 stages all of them for release.
#define DistDir AddBackslash(SourcePath) + "..\dist\"
#define ExtDistDir AddBackslash(SourcePath) + "..\extension\dist\"
#define HasMsgHost FileExists(DistDir + "JDMMsgHost.exe")
#define HasChromeExt FileExists(ExtDistDir + "chrome-edge\manifest.json")
#define HasFirefoxExt FileExists(ExtDistDir + "firefox\manifest.json")
#define HasBrowser (HasMsgHost || HasChromeExt || HasFirefoxExt)

#if !FileExists(DistDir + "JDM.exe")
  #error dist\JDM.exe not found -- run installer\build.ps1 (or stage the exe) before compiling jdm.iss
#endif
#if !HasMsgHost
  #pragma warning "dist\JDMMsgHost.exe not staged: installer will have no native-messaging host"
#endif
#if !HasChromeExt && !HasFirefoxExt
  #pragma warning "extension\dist not staged: installer will have no browser extension files"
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
; --- main program (always) ---
Source: "..\dist\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion; Components: main
Source: "..\resources\jdm.ico"; DestDir: "{app}"; Flags: ignoreversion; Components: main
Source: "..\resources\jdm-256.png"; DestDir: "{app}"; Flags: ignoreversion; Components: main
Source: "..\README.md"; DestDir: "{app}"; DestName: "README.md"; Flags: ignoreversion; Components: main
#if HasMsgHost
; --- native messaging host (only when dist\JDMMsgHost.exe was staged) ---
Source: "..\dist\JDMMsgHost.exe"; DestDir: "{app}"; DestName: "{#MyMsgHostExeName}"; Flags: ignoreversion; Components: browser\msghost
Source: "..\extension\native-host\com.jubayerhossain.jdm.chrome.json"; DestDir: "{app}\native-host"; Flags: ignoreversion; Components: browser\msghost
Source: "..\extension\native-host\com.jubayerhossain.jdm.firefox.json"; DestDir: "{app}\native-host"; Flags: ignoreversion; Components: browser\msghost
#endif
#if HasChromeExt
; --- extension files (only when extension\dist was built) ---
Source: "..\extension\dist\chrome-edge\*"; DestDir: "{app}\extension\chrome-edge"; Flags: ignoreversion recursesubdirs createallsubdirs; Components: browser\extension
#endif
#if HasFirefoxExt
Source: "..\extension\dist\firefox\*"; DestDir: "{app}\extension\firefox"; Flags: ignoreversion recursesubdirs createallsubdirs; Components: browser\extension
#endif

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
Root: HKLM; Subkey: "Software\Google\Chrome\NativeMessagingHosts\{#MyNativeHostName}"; ValueType: string; ValueName: ""; ValueData: "{app}\native-host\com.jubayerhossain.jdm.chrome.json"; Flags: uninsdeletekey; Components: browser\msghost
Root: HKLM; Subkey: "Software\Microsoft\Edge\NativeMessagingHosts\{#MyNativeHostName}"; ValueType: string; ValueName: ""; ValueData: "{app}\native-host\com.jubayerhossain.jdm.chrome.json"; Flags: uninsdeletekey; Components: browser\msghost
Root: HKLM; Subkey: "Software\Mozilla\NativeMessagingHosts\{#MyNativeHostName}"; ValueType: string; ValueName: ""; ValueData: "{app}\native-host\com.jubayerhossain.jdm.firefox.json"; Flags: uninsdeletekey; Components: browser\msghost
#endif

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Launch {#MyAppName}"; Flags: nowait postinstall skipifsilent; Components: main
#if HasChromeExt || HasFirefoxExt
; Honest browser step: Chrome/Edge policy does not allow silently forcing
; an extension, so offer to open the staged extension folder and let the
; user add it in one click (load unpacked / about:debugging for Firefox).
Filename: "{win}\explorer.exe"; Parameters: """{app}\extension"""; Description: "Open the browser extension folder (add it in Chrome/Edge/Firefox)"; Flags: nowait postinstall skipifsilent unchecked; Components: browser\extension
#endif

[UninstallDelete]
; Our own staged subfolders (registry keys/values are removed via the
; uninsdelete flags above; shortcuts via [Icons]). Downloaded files are
; never touched. Settings/history survive unless the user says otherwise
; in the uninstall prompt below.
Type: filesandordirs; Name: "{app}\extension"
Type: filesandordirs; Name: "{app}\native-host"

[Code]
// Rewrite the native-host JSON "path" from the placeholder default
// (C:\Program Files\Jubayer Download Manager\jdm-msghost.exe, as shipped in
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
       'C:\\Program Files\\Jubayer Download Manager\\jdm-msghost.exe',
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
      '{app}\native-host\com.jubayerhossain.jdm.chrome.json'));
    RewriteNativeHostJson(ExpandConstant(
      '{app}\native-host\com.jubayerhossain.jdm.firefox.json'));
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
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
