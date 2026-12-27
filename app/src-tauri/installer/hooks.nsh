; What Tauri's Windows installer does not know about Miroar. Included at the top of its script:
; a macro may use what that script defines later, plain code may not.

!define MUI_CUSTOMFUNCTION_GUIINIT PrepareSetup

; The exit code of `miroar.exe --prepare-uninstall` (`UNINSTALL_READY` in host/boot.rs)
!define UNINSTALL_READY 76
!define SERVICE_KEY "SYSTEM\CurrentControlSet\Services\MiroarHost"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define FRENCH 1036

; Tauri's own default, %LOCALAPPDATA%\Miroar, holds the logs. This folder is also where the app
; puts itself back when the start with Windows is turned off (host/start_mode.rs).
!macro UseProgramsFolder
  ${If} $INSTDIR == "$LOCALAPPDATA\${PRODUCTNAME}"
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\${PRODUCTNAME}"
  ${EndIf}
!macroend

; Any copy the user runs, wherever it is: Miroar runs once, so a copy left open would show up in
; place of the installed one. The host started with Windows runs as the system and goes on.
!macro CloseMiroar
  nsis_tauri_utils::FindProcessCurrentUser "${MAINBINARYNAME}.exe"
  Pop $0
  ${If} $0 = 0
    ${If} $PassiveMode <> 1
      nsis_tauri_utils::StrReplace "$(appRunningOkKill)" "{{product_name}}" "${PRODUCTNAME}"
      Pop $1
      ${If} ${Cmd} `MessageBox MB_OKCANCEL|MB_ICONINFORMATION "$1" /SD IDOK IDCANCEL`
        Abort
      ${EndIf}
    ${EndIf}
    nsis_tauri_utils::KillProcessCurrentUser "${MAINBINARYNAME}.exe"
    Pop $0
    Sleep 500
  ${EndIf}
!macroend

; Not about the finish page: the first hook where a function can use Tauri's variables
!macro NSIS_HOOK_PREFINISHPAGE
  Function PrepareSetup
    !insertmacro UseProgramsFolder
    ; Over another version, Tauri offers to uninstall it first: the uninstaller, which inherits
    ; this variable, then knows that Miroar comes back.
    ReadRegStr $0 SHCTX "${UNINSTKEY}" "DisplayVersion"
    ${If} $0 != ""
    ${AndIf} $0 != "${VERSION}"
      System::Call 'kernel32::SetEnvironmentVariable(t "MIROAR_REINSTALL", t "1")'
    ${EndIf}
  FunctionEnd
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro UseProgramsFolder
  SetOutPath $INSTDIR
  !insertmacro CloseMiroar
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; The app only turns its start at sign-in on at its very first run, before it has settings
  ReadRegDWORD $0 SHCTX "${MANUPRODUCTKEY}" "StartAtSignIn"
  ${If} $0 = 1
    WriteRegStr HKCU "${RUN_KEY}" "${PRODUCTNAME}" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" --hidden"
  ${EndIf}
  DeleteRegValue SHCTX "${MANUPRODUCTKEY}" "StartAtSignIn"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro CloseMiroar
  Delete "$INSTDIR\${MAINBINARYNAME}.exe.old"

  ReadEnvStr $0 "MIROAR_REINSTALL"
  ${If} $0 == "1"
    ; Keeps the start at sign-in and the shortcuts
    StrCpy $UpdateMode 1
  ${Else}
    ReadRegStr $0 HKLM "${SERVICE_KEY}" "ImagePath"
    ${If} $0 != ""
      ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --prepare-uninstall' $0
      ${If} $0 <> ${UNINSTALL_READY}
        ${If} $LANGUAGE = ${FRENCH}
          StrCpy $1 "Miroar démarre avec Windows : le désinstaller demande les droits administrateur.$\n$\nRien n'a été supprimé. Relancez la désinstallation et acceptez la demande de Windows, ou choisissez d'abord $\"À la main$\" pour $\"L'hôte répond à partir de$\" dans les réglages de Miroar."
        ${Else}
          StrCpy $1 "Miroar starts with Windows: removing it needs administrator rights.$\n$\nNothing was removed. Uninstall again and accept the Windows prompt, or first set $\"The host answers from$\" to $\"By hand$\" in Miroar's settings."
        ${EndIf}
        MessageBox MB_OK|MB_ICONEXCLAMATION "$1" /SD IDOK
        Abort
      ${EndIf}
    ${EndIf}
    ; Tauri removes this entry; a later install brings it back
    ReadRegStr $0 HKCU "${RUN_KEY}" "${PRODUCTNAME}"
    ${If} $0 != ""
      WriteRegDWORD SHCTX "${MANUPRODUCTKEY}" "StartAtSignIn" 1
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Tauri only removes the folders named after the app's identifier
  ${If} $DeleteAppDataCheckboxState = 1
    SetShellVarContext current
    RMDir /r "$APPDATA\${PRODUCTNAME}"
    RMDir /r "$LOCALAPPDATA\${PRODUCTNAME}"
  ${EndIf}
!macroend
