; Tauri runs these macros at fixed points of the installer (https://v2.tauri.app/distribute/windows-installer/#installer-hooks).

; Liqlip is in the settings of the AI agents on this computer (docs/mcp.md). It leaves with the app:
; an agent must not go on starting a program that is gone. An update runs the uninstaller, too, and
; keeps everything.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    nsExec::Exec '"$INSTDIR\liqlip.exe" --mcp-forget'
    Pop $0
  ${EndIf}
!macroend
