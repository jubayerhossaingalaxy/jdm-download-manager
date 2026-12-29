; JDM Inno Setup script skeleton (Phase 1 v0.1.0)
; Compile on Windows with Inno Setup 6: ISCC.exe installer\jdm.iss
; Unsigned build: Windows SmartScreen will warn (More info -> Run anyway).
#define MyAppName "Jubayer Download Manager"
#define MyAppVersion "0.1.0"
#define MyAppPublisher "Jubayer Hossain"
#define MyAppExeName "JDM.exe"

[Setup]
AppId={{8F3A2C41-6B7D-4E91-9A20-4A444D000001}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={autopf}\JDM
DefaultGroupName=JDM
DisableProgramGroupPage=yes
OutputDir=..\dist
OutputBaseFilename=JDM-Setup
SetupIconFile=..\resources\jdm.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=admin

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"
Name: "startup"; Description: "Start JDM with Windows"; GroupDescription: "Startup:"; Flags: unchecked

[Files]
Source: "..\dist\JDM.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\resources\jdm.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Jubayer Download Manager"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\jdm.ico"
Name: "{autodesktop}\Jubayer Download Manager"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\jdm.ico"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "JDM"; ValueData: """{app}\{#MyAppExeName}"""; Flags: uninsdeletevalue; Tasks: startup

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Launch Jubayer Download Manager"; Flags: nowait postinstall skipifsilent
