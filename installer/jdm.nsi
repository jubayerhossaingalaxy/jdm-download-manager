; JDM NSIS installer script -- v0.6.21
; v0.6.21: unpacked extension folders in the install layout.
; v0.6.18: locked-driver fix. The WinDivert kernel service keeps
; WinDivert64.sys open, so overwriting it on upgrade failed with
; "Error opening file for writing" (owner screenshot 2026-12-30).
; Now: kill JDM + stop/delete the WinDivert service BEFORE extracting,
; SetOverwrite try for the bulk copy (a locked file never aborts the
; install), and driver files are handled one by one: skip when the
; installed copy already has the same SHA-256, rename the old copy
; aside when possible, otherwise extract to .new and schedule a
; reboot rename (Rename /REBOOTOK).
; Built on Linux with makensis (NSIS 3.09):  makensis installer/jdm.nsi
; Inno Setup script (jdm.iss) is kept for Windows builds; this NSIS script
; produces the install layout from dist/install-layout/JDM, including
; unpacked extension/chrome-edge and extension/firefox folders.
; Unsigned build: Windows SmartScreen will warn (More info -> Run anyway).
; Clean-room: own name/icon/words; no IDM installer assets are used.

Unicode True
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"

!define APP_NAME "Jubayer Download Manager"
!define APP_VERSION "0.6.21"
; SHA-256 of the staged official WinDivert 2.2.2 files (install-layout).
; Used to skip a locked driver that is already byte-identical.
!define HASH_WINDIVERT64_SYS "8DA085332782708D8767BCACE5327A6EC7283C17CFB85E40B03CD2323A90DDC2"
!define HASH_WINDIVERT32_SYS "2F43F4251BE4D72DD56C91BF6CCE475D379EB9BA6C4DDA2BE3022EA633D5E807"
!define HASH_WINDIVERT_DLL "C1E060EE19444A259B2162F8AF0F3FE8C4428A1C6F694DCE20DE194AC8D7D9A2"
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

; Kill JDM and stop/delete the WinDivert service so the driver files
; are not locked while extracting. Best effort: every step may fail
; (not running / not installed) without stopping the install. The
; driver section below recreates the service afterwards.
Function StopJdmAndWinDivert
  DetailPrint "Closing JDM and stopping the WinDivert service..."
  nsExec::ExecToLog 'taskkill /IM ${APP_EXE} /F'
  nsExec::ExecToLog 'taskkill /IM JDMMsgHost.exe /F'
  nsExec::ExecToLog 'taskkill /IM jdmBroker.exe /F'
  nsExec::ExecToLog 'taskkill /IM JDMGrHlp.exe /F'
  nsExec::ExecToLog 'taskkill /IM JDMIntegrator64.exe /F'
  nsExec::ExecToLog 'taskkill /IM MediumILStart.exe /F'
  nsExec::ExecToLog 'sc.exe stop WinDivert'
  Pop $0
  DetailPrint "sc stop WinDivert -> $0 (1062 = not running, ok)"
  Sleep 1500
  nsExec::ExecToLog 'sc.exe delete WinDivert'
  Pop $0
  DetailPrint "sc delete WinDivert -> $0 (1060 = not installed, ok)"
  Sleep 500
FunctionEnd

; Install one possibly-locked driver file without ever showing the
; Abort/Retry/Ignore "Error opening file for writing" dialog:
;  1. installed copy already identical (SHA-256) -> skip it;
;  2. old copy can be renamed aside -> extract fresh, drop the old;
;  3. still locked -> extract to .new, Rename /REBOOTOK schedules the
;     replacement for the next reboot (reboot flag is set for MUI).
!macro InstallDriverFile ID NAME HASH
  ${If} ${FileExists} "$INSTDIR\${NAME}"
    nsExec::ExecToStack `powershell.exe -NoProfile -Command "(Get-FileHash -Algorithm SHA256 -LiteralPath '$INSTDIR\${NAME}').Hash"`
    Pop $R8
    Pop $R9
    StrCpy $R9 $R9 64
    ${If} $R9 == "${HASH}"
      DetailPrint "${NAME} is already up to date (same SHA-256), skipping."
      Goto driver_done_${ID}
    ${EndIf}
    Delete /REBOOTOK "$INSTDIR\${NAME}.old"
    ClearErrors
    Rename "$INSTDIR\${NAME}" "$INSTDIR\${NAME}.old"
    ${If} ${Errors}
      DetailPrint "${NAME} is locked; scheduling replacement on reboot."
      SetOverwrite on
      File "/oname=${NAME}.new" "..\dist\install-layout\JDM\${NAME}"
      ClearErrors
      Rename /REBOOTOK "$INSTDIR\${NAME}.new" "$INSTDIR\${NAME}"
      Goto driver_done_${ID}
    ${EndIf}
  ${EndIf}
  SetOverwrite try
  File "..\dist\install-layout\JDM\${NAME}"
  Delete /REBOOTOK "$INSTDIR\${NAME}.old"
  driver_done_${ID}:
!macroend

Section "${APP_NAME} (main program)" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"
  ; Unlock everything first: running JDM + WinDivert service hold the
  ; exe/dll/sys files open (the v0.6.17 upgrade failure).
  Call StopJdmAndWinDivert
  ; Full install layout: staged files (exe/dll/help/Languages/Toolbar/
  ; extension/chrome-edge + extension/firefox unpacked folders).
  ; SetOverwrite try: a file that is still locked is skipped instead of
  ; aborting the whole install. Driver files are excluded here and
  ; installed by the macro below with hash-skip + reboot fallback.
  SetOverwrite try
  File /r /x WinDivert64.sys /x WinDivert32.sys /x WinDivert.dll "..\dist\install-layout\JDM\*.*"
  !insertmacro InstallDriverFile WinDivert64 WinDivert64.sys ${HASH_WINDIVERT64_SYS}
  !insertmacro InstallDriverFile WinDivert32 WinDivert32.sys ${HASH_WINDIVERT32_SYS}
  !insertmacro InstallDriverFile WinDivertDll WinDivert.dll ${HASH_WINDIVERT_DLL}
  SetOverwrite on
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
  Sleep 1500
  nsExec::ExecToLog 'sc.exe delete WinDivert'
  Sleep 500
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
  RMDir /r "$INSTDIR\extension"
  ; Driver files may still be locked by the kernel: delete on reboot
  ; instead of failing the uninstall.
  Delete /REBOOTOK "$INSTDIR\WinDivert64.sys"
  Delete /REBOOTOK "$INSTDIR\WinDivert32.sys"
  Delete /REBOOTOK "$INSTDIR\WinDivert.dll"
  Delete /REBOOTOK "$INSTDIR\WinDivert64.sys.old"
  Delete /REBOOTOK "$INSTDIR\WinDivert32.sys.old"
  Delete /REBOOTOK "$INSTDIR\WinDivert.dll.old"
  Delete "$INSTDIR\*.*"
  RMDir "$INSTDIR"
SectionEnd
