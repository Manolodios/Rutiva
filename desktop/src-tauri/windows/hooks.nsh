; Hooks NSIS para Rutiva (Tauri v2)
; Detiene rutiva-backend.exe antes de instalar/actualizar o desinstalar
; para evitar archivos bloqueados en Windows.

!macro NSIS_HOOK_PREINSTALL
  nsExec::Exec 'taskkill /F /T /IM rutiva-backend.exe'
  Pop $0
  Sleep 500
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::Exec 'taskkill /F /T /IM rutiva-backend.exe'
  Pop $0
  Sleep 500
!macroend
