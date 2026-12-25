; CloneBio per-user Windows installer (NSIS 3, Unicode). Built by scripts/package-windows.ps1:
;   makensis /DVERSION=2.0.0 /DOUTFILE=dist\CloneBio-2.0.0-win-x64-setup.exe /DSTAGE=<folder with the files to install> /DICON=build\icon.ico /DSIDEBAR=build\installer-sidebar.bmp scripts\installer.nsi
;
; !! NEVER RUN. Written on a Mac without makensis and without Windows: nothing in this file has been compiled or executed.
; !! The first run on a real Windows machine (or the windows-latest CI job, which has makensis) is the first test. See docs/rust-rewrite/PACKAGING.md.
;
; What it has to do besides installing:
;   1. Be found by existing Electron 1.x installs that self-update through electron-updater: that updater downloads this file (named
;      CloneBio-<version>-win-x64-setup.exe, listed in latest.yml) and runs it as   setup.exe --updated [--force-run]   (interactive, per user).
;   2. Remove the previous Electron install silently first. electron-builder registered that install under
;        HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\<GUID>   (UninstallString, e.g. "<dir>\Uninstall CloneBio.exe" /currentuser)
;        HKCU\Software\<GUID>                                              (InstallLocation)
;      with GUID = uuid5(50e065bc-3134-11e6-9bab-38c9862bdaf3, "au.clonebio.app") = 2edd3ba1-7f9b-5f29-b363-d9bc11acf852
;      (checked against app-builder-lib's NsisTarget.js and the NSIS templates of the Electron build).
;      This installer writes the SAME keys, so afterwards Windows shows one CloneBio, and a later setup finds ours.
;   3. Keep the user's data: nothing under %APPDATA%\CloneBio is touched (the old uninstaller is run with --updated /KEEP_APP_DATA, as
;      electron-builder itself runs it when updating).
;   4. Launch the app at the end when run with --force-run (the Electron updater's "relaunch after install").

Unicode true
!ifndef VERSION
  !error "pass /DVERSION=x.y.z"
!endif
!ifndef OUTFILE
  !error "pass /DOUTFILE=path-to-setup.exe"
!endif
!ifndef STAGE
  !error "pass /DSTAGE=folder-with-the-files"
!endif

!define APP_NAME "CloneBio"
!define APP_EXE "CloneBio.exe"
!define APP_GUID "2edd3ba1-7f9b-5f29-b363-d9bc11acf852"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_GUID}"
!define INSTALL_KEY "Software\${APP_GUID}"
!define PROGID "CloneBio.Sequence"
!define UNINSTALLER "Uninstall CloneBio.exe"

Name "${APP_NAME}"
OutFile "${OUTFILE}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\${APP_NAME}"
InstallDirRegKey HKCU "${INSTALL_KEY}" "InstallLocation"
SetCompressor /SOLID lzma
ShowInstDetails nevershow
BrandingText "CloneBio ${VERSION}"

!include MUI2.nsh
!include FileFunc.nsh
!include WordFunc.nsh
!include LogicLib.nsh
!insertmacro GetParameters
!insertmacro GetOptions
!insertmacro GetParent
!insertmacro WordFind

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!ifdef SIDEBAR
  !define MUI_WELCOMEFINISHPAGE_BITMAP "${SIDEBAR}"
  !define MUI_UNWELCOMEFINISHPAGE_BITMAP "${SIDEBAR}"
!endif
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Run CloneBio"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "CloneBio"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright (c) Elliott Fourie"
VIAddVersionKey "FileDescription" "CloneBio setup"

Var ForceRun
Var OldUninstaller
Var OldDir

; ---- a file type: .ext -> CloneBio.Sequence (offered through OpenWithProgids so another program's default is not taken over) ----------
!macro AssocExt EXT
  WriteRegStr HKCU "Software\Classes\.${EXT}\OpenWithProgids" "${PROGID}" ""
!macroend
!macro UnassocExt EXT
  DeleteRegValue HKCU "Software\Classes\.${EXT}\OpenWithProgids" "${PROGID}"
!macroend
; The extension list is made by scripts/package-windows.ps1 from the SEQ_EXT and TRACE_EXT lines of scripts/package-native.sh (one list for
; both systems) into the file named by /DEXTS_NSH, which defines the macro ForEachExt (calls MACRO once per extension, without the dot).
!ifndef EXTS_NSH
  !error "pass /DEXTS_NSH=path-to-exts.nsh"
!endif
!include "${EXTS_NSH}"

Function .onInit
  ; --force-run (and --updated) come from electron-updater's quitAndInstall; /S makes the install silent
  StrCpy $ForceRun "0"
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "--force-run" $R1
  ${IfNot} ${Errors}
    StrCpy $ForceRun "1"
  ${EndIf}
  ; a silent install always starts the app again, as electron-builder's does when updating
  IfSilent 0 +2
    StrCpy $ForceRun "1"
  ClearErrors
FunctionEnd

; Removes an earlier install made with the same registry key that is NOT ours (the Electron build's). Ours carries the value NativeApp=1.
Function RemoveOldElectron
  ClearErrors
  ReadRegStr $0 HKCU "${UNINSTALL_KEY}" "NativeApp"
  ${If} $0 == "1"
    Return                                   ; our own earlier install: it is simply overwritten below
  ${EndIf}
  ReadRegStr $0 HKCU "${UNINSTALL_KEY}" "UninstallString"
  ${If} $0 == ""
    Return                                   ; nothing there
  ${EndIf}
  ; UninstallString is   "C:\...\Uninstall CloneBio.exe" /currentuser   : take the part inside the quotes
  ${WordFind} "$0" '"' "+2" $OldUninstaller
  ${If} ${Errors}
    StrCpy $OldUninstaller $0                ; no quotes: the whole value is the path
    ClearErrors
  ${EndIf}
  ${IfNot} ${FileExists} "$OldUninstaller"
    Return                                   ; the registry entry outlived its files: nothing to run
  ${EndIf}
  ReadRegStr $OldDir HKCU "${INSTALL_KEY}" "InstallLocation"
  ${If} $OldDir == ""
    ${GetParent} "$OldUninstaller" $OldDir
  ${EndIf}
  DetailPrint "Removing the previous CloneBio (the Electron version); your files and settings are kept"
  ; as electron-builder does: copy the uninstaller out of the folder it is about to delete, run it silently, keep user data, wait for it (_?=)
  CopyFiles /SILENT "$OldUninstaller" "$PLUGINSDIR\old-uninstaller.exe"
  ExecWait '"$PLUGINSDIR\old-uninstaller.exe" /S /KEEP_APP_DATA /currentuser --updated _?=$OldDir' $1
  ${If} ${Errors}
    ; it could not be run from the copy (a policy, say): try it where it is
    ClearErrors
    ExecWait '"$OldUninstaller" /S /KEEP_APP_DATA /currentuser --updated _?=$OldDir' $1
  ${EndIf}
  ; the uninstaller leaves itself and the folder behind when run with _?=
  Delete "$OldUninstaller"
  RMDir "$OldDir"
  ClearErrors
FunctionEnd

Section "Install"
  SetOutPath "$INSTDIR"
  InitPluginsDir
  Call RemoveOldElectron

  ; The in-app updater quits CloneBio right after starting this setup. Windows lets a running exe be renamed but not overwritten, so
  ; move an old copy aside (and try to delete it; if it is still running the leftover is removed by the next install).
  ClearErrors
  Rename "$INSTDIR\${APP_EXE}" "$INSTDIR\${APP_EXE}.old"
  Delete "$INSTDIR\${APP_EXE}.old"
  ClearErrors

  File /r "${STAGE}\*.*"
  WriteUninstaller "$INSTDIR\${UNINSTALLER}"

  ; Start Menu and desktop shortcuts, both named CloneBio
  CreateShortCut "$SMPROGRAMS\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  CreateShortCut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0

  ; the same registry keys the Electron build used (see the header), so a later setup finds this install
  WriteRegStr HKCU "${INSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${INSTALL_KEY}" "ShortcutName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "NativeApp" "1"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE},0"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Elliott Fourie"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\${UNINSTALLER}" /currentuser'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\${UNINSTALLER}" /currentuser /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1

  ; file types
  WriteRegStr HKCU "Software\Classes\${PROGID}" "" "Sequence file"
  WriteRegStr HKCU "Software\Classes\${PROGID}\DefaultIcon" "" "$INSTDIR\${APP_EXE},0"
  WriteRegStr HKCU "Software\Classes\${PROGID}\shell\open\command" "" '"$INSTDIR\${APP_EXE}" "%1"'
  !insertmacro ForEachExt AssocExt
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'   ; SHCNE_ASSOCCHANGED

SectionEnd

Function .onInstSuccess
  ${If} $ForceRun == "1"
    Exec '"$INSTDIR\${APP_EXE}"'
  ${EndIf}
FunctionEnd

Section "Uninstall"
  ; user data (%APPDATA%\CloneBio) is never removed here
  Delete "$INSTDIR\${APP_EXE}"
  RMDir /r "$INSTDIR\bin"
  RMDir /r "$INSTDIR\font-licences"
  Delete "$INSTDIR\*.txt"
  Delete "$INSTDIR\*.md"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\${UNINSTALLER}"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP_NAME}.lnk"
  Delete "$DESKTOP\${APP_NAME}.lnk"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "${INSTALL_KEY}"
  DeleteRegKey HKCU "Software\Classes\${PROGID}"
  !insertmacro ForEachExt UnassocExt
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd
