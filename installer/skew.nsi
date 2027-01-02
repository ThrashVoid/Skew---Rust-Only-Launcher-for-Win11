; The setup of Skew. For the current user only, so Windows does not ask for an administrator.
; The first page is the folder (%LOCALAPPDATA%\Programs\Skew, or where it already is), then it copies two files,
; adds shortcuts, an uninstaller and an entry in Installed apps, and opens Skew.
; Everything that concerns Windows itself, such as giving the taskbar back, is done by skew.exe.
;   makensis -DEXE=/full/path/skew.exe -DFILES=/full/path/skewfiles.exe -DVERSION=0.1.2 -DOUTFILE=/full/path/Skew-Setup.exe installer/skew.nsi
; Only its two programs, without installing anything, which is how Skew updates itself: Skew-Setup.exe /S /UNPACK="folder"
; Without questions: Skew-Setup.exe /S [/D=folder], "Uninstall Skew.exe" /S [/PURGE]. /PURGE deletes the settings too.
Unicode true
!ifndef EXE | FILES | VERSION | OUTFILE
  !error "Pass -DEXE, -DFILES, -DVERSION and -DOUTFILE"
!endif
!define APP "Skew"
!define REMOVER "Uninstall ${APP}.exe"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP}"
; Paths start at the folder of this script.
!define ICO "../crates/shell/res/skew.ico"

!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

Name "${APP}"
OutFile "${OUTFILE}"
RequestExecutionLevel user
ManifestDPIAware true
InstallDir "$LOCALAPPDATA\Programs\${APP}"
; An update goes where Skew is.
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"
SetCompressor /SOLID lzma
ShowInstDetails nevershow
ShowUninstDetails nevershow
BrandingText "${APP} ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "CompanyName" "ThrashVoid"
VIAddVersionKey "LegalCopyright" "GNU GPL, version 3"

!define MUI_ICON "${ICO}"
!define MUI_UNICON "${ICO}"
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
; The languages of Skew. NSIS brings all of these texts along and takes the one Windows is set to.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Czech"
!insertmacro MUI_LANGUAGE "German"
!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "French"
!insertmacro MUI_LANGUAGE "Hungarian"
!insertmacro MUI_LANGUAGE "Italian"
!insertmacro MUI_LANGUAGE "Japanese"
!insertmacro MUI_LANGUAGE "Korean"
!insertmacro MUI_LANGUAGE "Polish"
!insertmacro MUI_LANGUAGE "PortugueseBR"
!insertmacro MUI_LANGUAGE "Russian"
!insertmacro MUI_LANGUAGE "Turkish"
!insertmacro MUI_LANGUAGE "Vietnamese"
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "TradChinese"

Var Before

; Folders of administrators cannot be written to. The button to go on stays grey for them.
!macro Not folder
  StrLen $1 "${folder}"
  StrCpy $2 "$INSTDIR" $1
  ${If} "${folder}" != ""
  ${AndIf} $2 == "${folder}"
    Abort
  ${EndIf}
!macroend
Function .onVerifyInstDir
  !insertmacro Not "$PROGRAMFILES"
  !insertmacro Not "$PROGRAMFILES64"
  !insertmacro Not "$WINDIR"
FunctionEnd

Section "-Room" Room
  ReadRegStr $Before HKCU "${UNINST_KEY}" "InstallLocation"
  ; The new program ends the one that runs, wherever that was started from, and waits for its file.
  ; If that does not work it says why, and nothing has been changed.
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  File "/oname=skew.exe" "${EXE}"
  StrCpy $1 ""
  ${If} ${Silent}
    StrCpy $1 " --quiet"
  ${EndIf}
  ExecWait '"$PLUGINSDIR\skew.exe" --make-room "$INSTDIR\skew.exe"$1' $0
  ${If} $0 != 0
    SetErrorLevel 2
    Abort
  ${EndIf}
SectionEnd

; A file that has just been used can still be held for a moment, by what watches over the taskbar or by a virus scanner. Whatever is
; still held after five seconds goes with the next start of Windows.
!macro Away file
  StrCpy $0 0
  ${Do}
    ClearErrors
    Delete "${file}"
    ${IfNot} ${Errors}
      ${Break}
    ${EndIf}
    Sleep 250
    IntOp $0 $0 + 1
  ${LoopUntil} $0 >= 20
  Delete /REBOOTOK "${file}"
!macroend

Section "Install" Main
  SetOutPath "$INSTDIR"
  File "/oname=skew.exe" "${EXE}"
  File "/oname=skewfiles.exe" "${FILES}"
  ; Over the one before, which a virus scanner may be reading. A try that fails deletes the file, so there is always another.
  StrCpy $0 0
  ${Do}
    ClearErrors
    WriteUninstaller "$INSTDIR\${REMOVER}"
    ${IfNot} ${Errors}
    ${AndIf} ${FileExists} "$INSTDIR\${REMOVER}"
      ${Break}
    ${EndIf}
    Sleep 250
    IntOp $0 $0 + 1
  ${LoopUntil} $0 >= 40
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\skew.exe"
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\skew.exe"
  CreateDirectory "$SMPROGRAMS\${APP} extras"
  CreateShortcut "$SMPROGRAMS\${APP} extras\Uninstall ${APP}.lnk" "$INSTDIR\${REMOVER}"

  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "ThrashVoid"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\skew.exe"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\${REMOVER}"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\${REMOVER}" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  SectionGetSize ${Main} $0
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" $0
  ExecWait '"$INSTDIR\skew.exe" --set-up'

  ; Moved to another folder: the copy before is not needed any more. Other files there stay.
  ${If} $Before != ""
  ${AndIf} $Before != $INSTDIR
    !insertmacro Away "$Before\skew.exe"
    !insertmacro Away "$Before\skewfiles.exe"
    !insertmacro Away "$Before\skewfiles.old.exe"
    Delete "$Before\${REMOVER}"
    RMDir /r "$Before\skew.update"
    RMDir "$Before"
  ${EndIf}
  ${IfNot} ${Silent}
    Exec '"$INSTDIR\skew.exe"'
    SetAutoClose true
  ${EndIf}
SectionEnd

Function .onInit
  ; What is only unpacked to end the one that runs takes no room.
  SectionSetSize ${Room} 0
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UNPACK=" $1
  ${IfNot} ${Errors}
    SetSilent silent
    SetOverwrite try
    SetOutPath "$1"
    ClearErrors
    File "/oname=skew.exe" "${EXE}"
    File "/oname=skewfiles.exe" "${FILES}"
    SetOverwrite on
    ${If} ${Errors}
      SetErrorLevel 2
    ${Else}
      SetErrorLevel 0
    ${EndIf}
    ; Not the folder it stands in, which could not be deleted then.
    SetOutPath "$TEMP"
    Quit
  ${EndIf}
  ClearErrors
FunctionEnd

Section "Uninstall"
  ; Skew gives the taskbar, folders and everything else back to Windows, and asks about settings.
  StrCpy $1 ""
  ${If} ${Silent}
    StrCpy $1 " --quiet"
  ${EndIf}
  ${GetParameters} $2
  ClearErrors
  ${GetOptions} $2 "/PURGE" $3
  ${IfNot} ${Errors}
    StrCpy $1 "$1 --purge"
  ${EndIf}
  ${If} ${FileExists} "$INSTDIR\skew.exe"
    ExecWait '"$INSTDIR\skew.exe" --uninstall --setup$1' $0
    ${If} $0 != 0
      SetErrorLevel 2
      Abort
    ${EndIf}
  ${EndIf}
  ; What watches over the taskbar is the same file and ends a little later.
  StrCpy $0 0
  ${Do}
    ClearErrors
    Delete "$INSTDIR\skew.exe"
    ${IfNot} ${Errors}
      ${Break}
    ${EndIf}
    Sleep 250
    IntOp $0 $0 + 1
    ; Longer than that means that somebody has started Skew meanwhile, as Windows does a while after signing in.
    ${If} $0 == 30
    ${OrIf} $0 == 60
      StrCpy $3 $1
      ${IfNot} ${Silent}
        ; The questions have been answered.
        StrCpy $3 " --quiet"
      ${EndIf}
      ExecWait '"$INSTDIR\skew.exe" --uninstall --setup$3'
    ${EndIf}
  ${LoopUntil} $0 > 80
  Delete /REBOOTOK "$INSTDIR\skew.exe"
  Delete /REBOOTOK "$INSTDIR\skewfiles.exe"
  Delete /REBOOTOK "$INSTDIR\skewfiles.old.exe"
  RMDir /r "$INSTDIR\skew.update"
  Delete "$INSTDIR\${REMOVER}"
  ; Only if nothing else is in it.
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}.lnk"
  Delete "$DESKTOP\${APP}.lnk"
  Delete "$SMPROGRAMS\${APP} extras\Uninstall ${APP}.lnk"
  RMDir "$SMPROGRAMS\${APP} extras"
  DeleteRegKey HKCU "${UNINST_KEY}"
SectionEnd
