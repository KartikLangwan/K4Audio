; An in-app update passes its own PID, then exits through normal shutdown.
; Wait before Tauri's process check can force-close the app or overwrite files.
!macro NSIS_HOOK_PREINSTALL
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/K4WAITPID=" $1
  ${Unless} ${Errors}
    System::Call 'kernel32::OpenProcess(i 0x00100000, i 0, i r1) p .r2 ?e'
    Pop $3
    ${If} $2 != 0
      System::Call 'kernel32::WaitForSingleObject(p r2, i 60000) i .r3'
      System::Call 'kernel32::CloseHandle(p r2)'
    ${ElseIf} $3 == 87
      ; ERROR_INVALID_PARAMETER: the old process has already exited.
      StrCpy $3 0
    ${EndIf}
    ${If} $3 != 0
      SetErrorLevel 1
      Abort "K4 Audio is still closing. Open Setup again after the app exits."
    ${EndIf}
  ${EndUnless}
!macroend

; Set the original Windows shell identity on shortcuts owned by this install.
; The Tauri identifier still controls internal data and uninstaller paths.
!macro K4_REPAIR_SHORTCUT LinkPath
  !insertmacro IsShortcutTarget "${LinkPath}" "$INSTDIR\${MAINBINARYNAME}.exe"
  Pop $6
  ${If} $6 == 1
    !define K4_TAURI_ID "${BUNDLEID}"
    !undef BUNDLEID
    !define BUNDLEID "KartikLangwan.K4Audio"
    !insertmacro SetLnkAppUserModelId "${LinkPath}"
    !undef BUNDLEID
    !define BUNDLEID "${K4_TAURI_ID}"
    !undef K4_TAURI_ID
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro K4_REPAIR_SHORTCUT "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  !if "${STARTMENUFOLDER}" != ""
    !insertmacro K4_REPAIR_SHORTCUT "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
  !endif
  !insertmacro K4_REPAIR_SHORTCUT "$DESKTOP\${PRODUCTNAME}.lnk"
!macroend

!macro NSIS_HOOK_PREFINISHPAGE
  Function K4CreateDesktopShortcut
    Call CreateOrUpdateDesktopShortcut
    !insertmacro K4_REPAIR_SHORTCUT "$DESKTOP\${PRODUCTNAME}.lnk"
  FunctionEnd
  !undef MUI_FINISHPAGE_SHOWREADME_FUNCTION
  !define MUI_FINISHPAGE_SHOWREADME_FUNCTION K4CreateDesktopShortcut
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "K4Audio"
    ${If} $0 == '$\"$INSTDIR\${MAINBINARYNAME}.exe$\" --startup'
      DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "K4Audio"
    ${EndIf}
  ${EndIf}
!macroend
