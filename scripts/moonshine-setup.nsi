; Moonshine per-user Windows installer (NSIS 3.x / MUI2)
; Built by scripts\build-release.ps1 with:
;   /DVERSION=x.y.z /DPAYLOAD=<staged-moonshine-win64-dir> /DICON=<icon.ico> /DOUTFILE=<Moonshine-Setup.exe>
;
; Installs into %LOCALAPPDATA%\Moonshine (no admin / UAC required) so Moonshine's
; built-in self-updater can update Moonshine.exe and moonshine-runtime.exe in place.

Unicode True

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "nsDialogs.nsh"
!include "FileFunc.nsh"
!include "WordFunc.nsh"

!ifndef VERSION
  !error "VERSION must be defined (/DVERSION=x.y.z)"
!endif
!ifndef PAYLOAD
  !error "PAYLOAD must be defined (/DPAYLOAD=path)"
!endif
!ifndef ICON
  !error "ICON must be defined (/DICON=path)"
!endif
!ifndef VCRUNTIME
  !error "VCRUNTIME must be defined (/DVCRUNTIME=folder with the x64 msvcp140.dll)"
!endif
!ifndef OUTFILE
  !error "OUTFILE must be defined (/DOUTFILE=path)"
!endif

; Overridable so a test build can be installed next to the real one.
!ifndef APP_NAME
  !define APP_NAME "Moonshine"
!endif
; The app's identifier in tauri.conf.json, which names its folder in AppData.
!ifndef DATA_NAME
  !define DATA_NAME "com.memez.moonshine"
!endif
!define PUBLISHER "MemeZ"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_NAME}"
!define APP_KEY "Software\${APP_NAME}"

Name "${APP_NAME} ${VERSION}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\${APP_NAME}"
InstallDirRegKey HKCU "${APP_KEY}" "InstallDir"
BrandingText "${APP_NAME} ${VERSION}"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ShowInstDetails show
ShowUnInstDetails show

; Modern UI configuration
!define MUI_ABORTWARNING
!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${__FILEDIR__}\setup-side.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "${__FILEDIR__}\setup-side.bmp"
!define MUI_WELCOMEPAGE_TITLE "Install ${APP_NAME} ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "This installs ${APP_NAME} into your user folder. No administrator rights are needed.$\r$\n$\r$\nWhen it finishes, start ${APP_NAME} from the Desktop or Start Menu shortcut to set up your game files and play."
!define MUI_FINISHPAGE_RUN "$INSTDIR\Moonshine.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Launch ${APP_NAME}"
!define MUI_FINISHPAGE_NOAUTOCLOSE

Var InstalledVersion
Var FirstChoice
Var SecondChoice
Var RemoveAll
Var LinkLeft

!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfInstalled
!insertmacro MUI_PAGE_WELCOME
Page custom InstalledPage InstalledPageLeave
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfInstalled
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE CheckFolder
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

UninstPage custom un.ChoicePage un.ChoicePageLeave
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH

!insertmacro MUI_LANGUAGE "English"

; Two radio buttons, each with a line of explanation below it.
!macro ChoicePair FIRST FIRST_TEXT SECOND SECOND_TEXT
  ${NSD_CreateRadioButton} 0 34u 100% 12u "${FIRST}"
  Pop $FirstChoice
  ${NSD_CreateLabel} 12u 47u 95% 26u "${FIRST_TEXT}"
  Pop $0
  ${NSD_CreateRadioButton} 0 78u 100% 12u "${SECOND}"
  Pop $SecondChoice
  ${NSD_CreateLabel} 12u 91u 95% 42u "${SECOND_TEXT}"
  Pop $0
!macroend

; Windows refuses to open a running program for writing.
!macro CloseAppFunction UN
Function ${UN}CloseApp
  ${Do}
    StrCpy $1 ""
    ${If} ${FileExists} "$INSTDIR\Moonshine.exe"
      ClearErrors
      FileOpen $0 "$INSTDIR\Moonshine.exe" a
      ${If} ${Errors}
        StrCpy $1 "busy"
      ${Else}
        FileClose $0
      ${EndIf}
    ${EndIf}
    ${If} ${FileExists} "$INSTDIR\moonshine-runtime.exe"
      ClearErrors
      FileOpen $0 "$INSTDIR\moonshine-runtime.exe" a
      ${If} ${Errors}
        StrCpy $1 "busy"
      ${Else}
        FileClose $0
      ${EndIf}
    ${EndIf}
    ${If} $1 == ""
      Return
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${APP_NAME} is running. Close it and the game, then choose Retry." /SD IDCANCEL IDRETRY +3
      SetErrorLevel 2
      Quit
  ${Loop}
FunctionEnd
!macroend
!insertmacro CloseAppFunction ""
!insertmacro CloseAppFunction "un."

Function .onInit
  System::Call 'kernel32::CreateMutex(p 0, i 0, t "${APP_NAME}Setup") p .r1 ?e'
  Pop $0
  ${If} $0 = 183 ; ERROR_ALREADY_EXISTS
    MessageBox MB_OK|MB_ICONEXCLAMATION "${APP_NAME} Setup is already open." /SD IDOK
    SetErrorLevel 2
    Quit
  ${EndIf}

  ; One install per user. A second folder would share the settings and saves of
  ; the first, so an existing install is updated where it is, whatever /D= says.
  ReadRegStr $0 HKCU "${APP_KEY}" "InstallDir"
  ${If} $0 != ""
  ${AndIf} ${FileExists} "$0\Moonshine.exe"
    StrCpy $INSTDIR $0
    ReadRegStr $InstalledVersion HKCU "${UNINSTALL_KEY}" "DisplayVersion"
    ${If} $InstalledVersion == ""
      StrCpy $InstalledVersion "unknown"
    ${EndIf}
  ${ElseIf} ${Silent}
    Call CheckFolder
  ${EndIf}
FunctionEnd

Function SkipIfInstalled
  ${If} $InstalledVersion != ""
    Abort
  ${EndIf}
FunctionEnd

; Uninstalling removes folders such as "mods" by name, so Moonshine needs a folder
; of its own. The lock file marks one that an earlier install left behind.
Function CheckFolder
  ${DirState} "$INSTDIR" $0
  ${If} $0 = 1
  ${AndIfNot} ${FileExists} "$INSTDIR\Moonshine.exe"
  ${AndIfNot} ${FileExists} "$INSTDIR\.moonshine-install.lock"
    ${If} ${Silent}
      SetErrorLevel 2
      Quit
    ${EndIf}
    MessageBox MB_OK|MB_ICONEXCLAMATION "This folder already has other files in it. Choose an empty or new folder for ${APP_NAME}."
    Abort
  ${EndIf}
FunctionEnd

; 1.0.0-beta.5 becomes 1.0.0.5 and 1.0.0 becomes 1.0.0.99999, above its betas.
!macro ComparableVersion OUT VALUE
  ${WordFind} "${VALUE}" "-beta." "E+1{" $R0
  ${If} ${Errors}
    StrCpy ${OUT} "${VALUE}.99999"
  ${Else}
    ${WordReplace} "${VALUE}" "-beta." "." "+" ${OUT}
  ${EndIf}
!macroend

Function InstalledPage
  ${If} $InstalledVersion == ""
    Abort
  ${EndIf}
  !insertmacro MUI_HEADER_TEXT "${APP_NAME} is already installed" "Update it or remove it. Only one copy can be installed."
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateLabel} 0 0 100% 24u "Installed: version $InstalledVersion$\r$\n$INSTDIR"
  Pop $0

  ClearErrors
  !insertmacro ComparableVersion $2 $InstalledVersion
  ClearErrors
  !insertmacro ComparableVersion $3 "${VERSION}"
  ${VersionCompare} $3 $2 $4
  ${If} $InstalledVersion == "${VERSION}"
    StrCpy $5 "Reinstall version ${VERSION}"
  ${ElseIf} $InstalledVersion != "unknown"
  ${AndIf} $4 = 2
    StrCpy $5 "Go back to version ${VERSION}"
  ${Else}
    StrCpy $5 "Update to version ${VERSION}"
  ${EndIf}
  !insertmacro ChoicePair "$5" "Your settings, saves, prepared shaders, runtimes and mods stay as they are." \
    "Uninstall ${APP_NAME}" "Next you choose whether to keep your saves and settings or remove everything."
  ${NSD_Check} $FirstChoice
  ${NSD_SetFocus} $FirstChoice
  GetDlgItem $0 $HWNDPARENT 3
  EnableWindow $0 0
  nsDialogs::Show
FunctionEnd

Function InstalledPageLeave
  ${NSD_GetState} $SecondChoice $0
  ${If} $0 = ${BST_CHECKED}
    ; This setup's own uninstaller: the installed one may be older.
    InitPluginsDir
    WriteUninstaller "$PLUGINSDIR\Uninstall.exe"
    HideWindow
    ExecWait '"$PLUGINSDIR\Uninstall.exe" _?=$INSTDIR'
    Quit
  ${EndIf}
FunctionEnd

Section "Install" SecInstall
  Call CloseApp
  SetOutPath "$INSTDIR"

  ; Copy only the release payload; never delete user-downloaded runtimes
  ; (dlss, fsr, streamline, D3D12, xess, mfg, mods, bindings.ini) on upgrade.
  File /r "${PAYLOAD}\*.*"

  ; Versions before 2.0 ran the save editor from a folder of Python files.
  System::Call 'kernel32::GetFileAttributes(t "$INSTDIR\save-editor") i .r0'
  IntOp $1 $0 & 0x400 ; FILE_ATTRIBUTE_REPARSE_POINT
  ${If} $0 <> -1
  ${AndIf} $1 = 0
    RMDir /r "$INSTDIR\save-editor"
  ${EndIf}

  ; Windows does not come with the Visual C++ runtime. Put it beside the app only
  ; where the PC has none, so a newer one that Windows Update services is used.
  ; This installer is 32-bit: Sysnative is the 64-bit System32.
  ${IfNot} ${FileExists} "$WINDIR\Sysnative\msvcp140.dll"
  ${OrIfNot} ${FileExists} "$WINDIR\Sysnative\vcruntime140.dll"
  ${OrIfNot} ${FileExists} "$WINDIR\Sysnative\vcruntime140_1.dll"
    File "${VCRUNTIME}\msvcp140.dll"
    File "${VCRUNTIME}\vcruntime140.dll"
    File "${VCRUNTIME}\vcruntime140_1.dll"
  ${EndIf}

  ; Save install dir for future upgrades
  WriteRegStr HKCU "${APP_KEY}" "InstallDir" "$INSTDIR"

  ; Write uninstaller and HKCU Add/Remove Programs metadata
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Size of the files this installer ships, in KB. Measuring $INSTDIR instead
  ; would walk every runtime, mod and cache the user keeps there, which takes
  ; minutes on an upgrade and delays the shortcuts and registry entries below.
  SectionGetSize ${SecInstall} $0

  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\Moonshine.exe,0"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" $0

  ; Start Menu and Desktop shortcuts (WorkingDirectory = $INSTDIR)
  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\Moonshine.exe" "" "$INSTDIR\Moonshine.exe" 0
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortCut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\Moonshine.exe" "" "$INSTDIR\Moonshine.exe" 0
SectionEnd

Function un.onInit
  ; Unattended: Uninstall.exe /S keeps saves and settings, /S /ALL removes everything.
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/ALL" $1
  ${IfNot} ${Errors}
    StrCpy $RemoveAll 1
  ${EndIf}
FunctionEnd

Function un.ChoicePage
  !insertmacro MUI_HEADER_TEXT "Uninstall ${APP_NAME}" "Choose what to remove from this PC."
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateLabel} 0 0 100% 24u "${APP_NAME} will be removed from:$\r$\n$INSTDIR"
  Pop $0
  !insertmacro ChoicePair "Keep my saves and settings" "Removes the app. Saves, settings, prepared shaders, runtimes and mods stay for the next install." \
    "Remove everything" "Also deletes your saves and their backups, settings, prepared shaders, logs, runtimes and mods. Your game files are not touched, and folders you chose yourself for saves or shaders are left."
  ${If} $RemoveAll = 1
    ${NSD_Check} $SecondChoice
  ${Else}
    ${NSD_Check} $FirstChoice
  ${EndIf}
  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${WM_SETTEXT} 0 "STR:&Uninstall"
  nsDialogs::Show
FunctionEnd

Function un.ChoicePageLeave
  StrCpy $RemoveAll 0
  ${NSD_GetState} $SecondChoice $0
  ${If} $0 = ${BST_CHECKED}
    MessageBox MB_YESNO|MB_DEFBUTTON2|MB_ICONEXCLAMATION "Delete your ${APP_NAME} saves, settings and mods for good? This cannot be undone." IDYES +2
      Abort
    StrCpy $RemoveAll 1
  ${EndIf}
FunctionEnd

; RMDir /r goes through junctions and links and empties the folder behind them, which
; may be a mod collection or a cache on another drive. Take the links out first.
Function un.RemoveLinks
  Exch $0
  Push $1
  Push $2
  Push $3
  System::Call 'kernel32::GetFileAttributes(t "$0") i .r3'
  IntOp $2 $3 & 0x400 ; FILE_ATTRIBUTE_REPARSE_POINT
  ${If} $3 <> -1
  ${AndIf} $2 <> 0
    RMDir "$0"
    ${If} ${FileExists} "$0"
      StrCpy $LinkLeft 1
    ${EndIf}
  ${Else}
    FindFirst $1 $2 "$0\*.*"
    ${DoWhile} $2 != ""
      ${If} $2 != "."
      ${AndIf} $2 != ".."
        System::Call 'kernel32::GetFileAttributes(t "$0\$2") i .r3'
        IntOp $3 $3 & 0x10 ; FILE_ATTRIBUTE_DIRECTORY
        ${If} $3 <> 0
          Push "$0\$2"
          Call un.RemoveLinks
        ${EndIf}
      ${EndIf}
      FindNext $1 $2
    ${Loop}
    FindClose $1
  ${EndIf}
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

; The app's web view can hold its files for a moment after the app has closed.
Function un.RemoveFolder
  Exch $0
  Push $1
  StrCpy $LinkLeft 0
  Push $0
  Call un.RemoveLinks
  ${If} $LinkLeft = 1
    DetailPrint "Left because a linked folder in it could not be removed: $0"
  ${Else}
    ${For} $1 1 5
      RMDir /r "$0"
      ${IfNot} ${FileExists} "$0\*.*"
        ${ExitFor}
      ${EndIf}
      Sleep 1000
    ${Next}
  ${EndIf}
  Pop $1
  Pop $0
FunctionEnd
!macro RemoveFolder PATH
  Push "${PATH}"
  Call un.RemoveFolder
!macroend

Section "Uninstall"
  Call un.CloseApp

  ; Remove shortcuts
  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"

  ; Remove only files/folders installed by Moonshine (preserve user files if any)
  !include "${UNINSTALL_FILES}"
  Delete "$INSTDIR\msvcp140.dll"
  Delete "$INSTDIR\vcruntime140.dll"
  Delete "$INSTDIR\vcruntime140_1.dll"
  Delete "$INSTDIR\Uninstall.exe"
  Delete "$INSTDIR\Moonshine.exe.old"
  Delete "$INSTDIR\moonshine-runtime.exe.old"

  ; Only in the folder Setup registered: this program may have been copied elsewhere.
  ReadRegStr $2 HKCU "${APP_KEY}" "InstallDir"
  ${If} $RemoveAll = 1
  ${AndIf} $2 == $INSTDIR
    DetailPrint "Removing saves, settings, runtimes and mods"
    !insertmacro RemoveFolder "$APPDATA\${DATA_NAME}"
    !insertmacro RemoveFolder "$LOCALAPPDATA\${DATA_NAME}"
    !insertmacro RemoveFolder "$INSTDIR\D3D12"
    !insertmacro RemoveFolder "$INSTDIR\dlss"
    !insertmacro RemoveFolder "$INSTDIR\dlss-nr-compat"
    !insertmacro RemoveFolder "$INSTDIR\dlss-int8"
    !insertmacro RemoveFolder "$INSTDIR\fsr"
    !insertmacro RemoveFolder "$INSTDIR\xess"
    !insertmacro RemoveFolder "$INSTDIR\streamline"
    !insertmacro RemoveFolder "$INSTDIR\mfg"
    !insertmacro RemoveFolder "$INSTDIR\mods"
    !insertmacro RemoveFolder "$INSTDIR\benchmarks"
    !insertmacro RemoveFolder "$INSTDIR\shader-replace"
    Delete "$INSTDIR\SDL3.dll"
    Delete "$INSTDIR\sdl3-license.txt"
    Delete "$INSTDIR\bindings.ini"
    Delete "$INSTDIR\.moonshine-install.lock"
    ; Shaders of other versions that an in-app update moved aside.
    FindFirst $0 $1 "$INSTDIR\moonshine-previous-shaders-*"
    ${DoWhile} $1 != ""
      !insertmacro RemoveFolder "$INSTDIR\$1"
      FindNext $0 $1
    ${Loop}
    FindClose $0
    DeleteRegValue HKCU "Software\Microsoft\DirectX\UserGpuPreferences" "$INSTDIR\moonshine-runtime.exe"
  ${EndIf}
  RMDir "$INSTDIR\shader-replace"
  RMDir "$INSTDIR\scripts"
  RMDir "$INSTDIR\linux"
  RMDir "$INSTDIR\licenses"
  RMDir "$INSTDIR"

  ; Clean registry entries
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "${APP_KEY}"
SectionEnd
