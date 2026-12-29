; Hooks NSIS para Rutiva (Tauri v2)
; Al actualizar desde versiones anteriores que traian rutiva-backend.exe local,
; lo detiene y limpia los archivos locales obsoletos (rutiva-backend.exe, web/, landing/).

!macro NSIS_HOOK_PREINSTALL
  nsExec::Exec 'taskkill /F /T /IM rutiva-backend.exe'
  Pop $0
  Sleep 300
  Delete "$INSTDIR\rutiva-backend.exe"
  RMDir /r "$INSTDIR\web"
  RMDir /r "$INSTDIR\landing"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::Exec 'taskkill /F /T /IM rutiva-backend.exe'
  Pop $0
  Sleep 300
!macroend
