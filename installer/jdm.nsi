; JDM NSIS installer script -- v0.6.17
; Built on Linux with makensis (NSIS 3.09):  makensis installer/jdm.nsi
; Inno Setup script (jdm.iss) is kept for Windows builds; this NSIS script
; produces the same install layout from dist/install-layout/JDM (185 files).
; Unsigned build: Windows SmartScreen will warn (More info -> Run anyway).
; Clean-room: own name/icon/words; no IDM installer assets are used.

Unicode True
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"

!define APP_NAME "Jubayer Download Manager"
!define APP_VERSION "0.6.17"
!define APP_PUBLISHER "Jubayer Hossain"
!define APP_EXE "JDM.exe"
!define HOST_NAME "com.jubayerhossain.jdm"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\JDM"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "..\dist\JDM-Setup-v${APP_VERSION}.exe"
InstallDir "$PROGRAMFILES64\${APP_NAME}"
InstallDirRegKey HKLM "Software\${APP_NAME}" "InstallPath"
RequestExecutionLevel admin
SetCompressor /SOLID lzma
BrandingText "${APP_NAME} ${APP_VERSION}"
VIProductVersion "${APP_VERSION}.0"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "CompanyName" "${APP_PUBLISHER}"
VIAddVersionKey "FileDescription" "${APP_NAME} Setup"
VIAddVersionKey "FileVersion" "${APP_VERSION}.0"
VIAddVersionKey "ProductVersion" "${APP_VERSION}.0"
VIAddVersionKey "OriginalFilename" "JDM-Setup-v${APP_VERSION}.exe"
VIAddVersionKey "LegalCopyright" "Copyright (C) 2026 ${APP_PUBLISHER}"
!define MUI_ICON "..\resources\jdm.ico"
!define MUI_UNICON "..\resources\jdm.ico"
!define MUI_ABORTWARNING

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Launch ${APP_NAME}"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "${APP_NAME} needs 64-bit Windows 10 or later."
    Abort
  ${EndIf}
  SetRegView 64
FunctionEnd

Section "${APP_NAME} (main program)" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"
  ; Close a running JDM before replacing its files (best effort).
  nsExec::ExecToLog 'taskkill /IM ${APP_EXE} /F'
  nsExec::ExecToLog 'taskkill /IM JDMMsgHost.exe /F'
  ; Full install layout: 185 staged files (exe/dll/help/Languages/Toolbar).
  File /r "..\dist\install-layout\JDM\*.*"
  File "..\resources\jdm.ico"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKLM "Software\${APP_NAME}" "InstallPath" "$INSTDIR"
  WriteRegStr HKLM "Software\${APP_NAME}" "Version" "${APP_VERSION}"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayName" "${APP_NAME} ${APP_VERSION}"
  WriteRegStr HKLM "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKLM "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegStr HKLM "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\jdm.ico"
  WriteRegStr HKLM "${UNINST_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoRepair" 1
  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\jdm.ico"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\Uninstall.exe"
SectionEnd

Section "Desktop shortcut" SecDesktop
  CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\jdm.ico"
SectionEnd

Section "Browser integration (native messaging host)" SecBrowser
  ; Rewrite host JSONs with the real install path (JSON-escaped backslashes
  ; are written doubled below), then register for each browser.
  FileOpen $0 "$INSTDIR\JDMMsgHost.json" w
  FileWrite $0 '{$\r$\n  "name": "${HOST_NAME}",$\r$\n  "description": "${APP_NAME} native messaging host",$\r$\n  "path": "'
  StrCpy $1 "$INSTDIR\JDMMsgHost.exe"
  ; escape backslashes for JSON
  Push $1
  Call EscapeBackslashes
  Pop $1
  FileWrite $0 '$1",$\r$\n  "type": "stdio",$\r$\n  "allowed_origins": ["chrome-extension://agalliiflpkaalbonbmklgdkgihbnbgf/"]$\r$\n}$\r$\n'
  FileClose $0
  FileOpen $0 "$INSTDIR\JDMMsgHostMoz.json" w
  FileWrite $0 '{$\r$\n  "name": "${HOST_NAME}",$\r$\n  "description": "${APP_NAME} native messaging host",$\r$\n  "path": "'
  StrCpy $1 "$INSTDIR\JDMMsgHost.exe"
  Push $1
  Call EscapeBackslashes
  Pop $1
  FileWrite $0 '$1",$\r$\n  "type": "stdio",$\r$\n  "allowed_extensions": ["jdm@jubayerhossain.dev"]$\r$\n}$\r$\n'
  FileClose $0
  WriteRegStr HKLM "Software\Google\Chrome\NativeMessagingHosts\${HOST_NAME}" "" "$INSTDIR\JDMMsgHost.json"
  WriteRegStr HKLM "Software\Microsoft\Edge\NativeMessagingHosts\${HOST_NAME}" "" "$INSTDIR\JDMMsgHost.json"
  WriteRegStr HKLM "Software\BraveSoftware\Brave\NativeMessagingHosts\${HOST_NAME}" "" "$INSTDIR\JDMMsgHost.json"
  WriteRegStr HKLM "Software\Opera Software\Opera\NativeMessagingHosts\${HOST_NAME}" "" "$INSTDIR\JDMMsgHost.json"
  WriteRegStr HKLM "Software\Mozilla\NativeMessagingHosts\${HOST_NAME}" "" "$INSTDIR\JDMMsgHostMoz.json"
SectionEnd

Section "Network monitor driver (WinDivert, optional)" SecDriver
  ; Demand-start kernel service; failure is non-fatal (extension/clipboard
  ; capture still work, app reports driver unavailable honestly).
  nsExec::ExecToLog 'sc.exe create WinDivert binPath= "$INSTDIR\WinDivert64.sys" type= kernel start= demand DisplayName= "WinDivert"'
  Pop $0
  DetailPrint "sc create WinDivert -> $0 (1073 = already exists, ok)"
  nsExec::ExecToLog 'sc.exe start WinDivert'
  Pop $0
  DetailPrint "sc start WinDivert -> $0 (1056 = already running, ok)"
SectionEnd

Section /o "Start JDM with Windows" SecStartup
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Run" "JDM" '"$INSTDIR\${APP_EXE}"'
SectionEnd

Function EscapeBackslashes
  Exch $R0
  Push $R1
  Push $R2
  StrCpy $R1 ""
  ${Do}
    StrLen $R2 $R0
    ${If} $R2 == 0
      ${Break}
    ${EndIf}
    StrCpy $R2 $R0 1
    StrCpy $R0 $R0 "" 1
    ${If} $R2 == "\"
      StrCpy $R1 "$R1\\"
    ${Else}
      StrCpy $R1 "$R1$R2"
    ${EndIf}
  ${Loop}
  Pop $R2
  Pop $R1
  Exch $R1
FunctionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} "Main program, help, languages and toolbar (required)."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "Create a desktop shortcut."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecBrowser} "Register the native messaging host for Chrome, Edge, Brave, Opera and Firefox."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDriver} "Register the signed WinDivert driver service (admin). Optional; failure does not stop installation."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecStartup} "Launch JDM automatically when Windows starts."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  SetRegView 64
  nsExec::ExecToLog 'taskkill /IM ${APP_EXE} /F'
  nsExec::ExecToLog 'taskkill /IM JDMMsgHost.exe /F'
  nsExec::ExecToLog 'sc.exe stop WinDivert'
  nsExec::ExecToLog 'sc.exe delete WinDivert'
  DeleteRegKey HKLM "Software\Google\Chrome\NativeMessagingHosts\${HOST_NAME}"
  DeleteRegKey HKLM "Software\Microsoft\Edge\NativeMessagingHosts\${HOST_NAME}"
  DeleteRegKey HKLM "Software\BraveSoftware\Brave\NativeMessagingHosts\${HOST_NAME}"
  DeleteRegKey HKLM "Software\Opera Software\Opera\NativeMessagingHosts\${HOST_NAME}"
  DeleteRegKey HKLM "Software\Mozilla\NativeMessagingHosts\${HOST_NAME}"
  DeleteRegKey HKCU "Software\Google\Chrome\NativeMessagingHosts\${HOST_NAME}"
  DeleteRegKey HKCU "Software\Microsoft\Edge\NativeMessagingHosts\${HOST_NAME}"
  DeleteRegKey HKCU "Software\Mozilla\NativeMessagingHosts\${HOST_NAME}"
  DeleteRegValue HKLM "Software\Microsoft\Windows\CurrentVersion\Run" "JDM"
  DeleteRegKey HKLM "${UNINST_KEY}"
  DeleteRegKey HKLM "Software\${APP_NAME}"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"
  Delete "$DESKTOP\${APP_NAME}.lnk"
  ; Remove installed files; settings/history in %APPDATA%\JDM and downloaded
  ; files are never touched.
  RMDir /r "$INSTDIR\Languages"
  RMDir /r "$INSTDIR\Toolbar"
  Delete "$INSTDIR\*.*"
  RMDir "$INSTDIR"
SectionEnd
