; The installer's own steps, for the current user,
; with no admin. argosd starts at logon through the window's --argosd, which opens no window and no
; console. Installing or removing over a running argosd stops it first: its sessions close, and come
; back as closed rows with "retomar". The accounts proxy (W2) starts at logon through the window's
; --contas, which starts it only for an account with its queue in %USERPROFILE%\.argos\contas; it is
; stopped the same way, by its embedded Python's own path, never any other Python of his.

!define ARGOS_RUN "Software\Microsoft\Windows\CurrentVersion\Run"

!define ARGOS_STOP_PROXY `powershell -NoProfile -NonInteractive -Command "Get-Process pythonw -ErrorAction SilentlyContinue | Where-Object { $$_.Path -like '$INSTDIR\python\*' } | Stop-Process -Force"`

!macro NSIS_HOOK_PREINSTALL
  nsExec::Exec 'taskkill /F /IM argosd.exe'
  nsExec::Exec ${ARGOS_STOP_PROXY}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr HKCU "${ARGOS_RUN}" "Argos" '"$INSTDIR\argos.exe" --argosd'
  Exec '"$INSTDIR\argos.exe" --argosd'
  WriteRegStr HKCU "${ARGOS_RUN}" "ArgosContas" '"$INSTDIR\argos.exe" --contas'
  Exec '"$INSTDIR\argos.exe" --contas'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  DeleteRegValue HKCU "${ARGOS_RUN}" "Argos"
  DeleteRegValue HKCU "${ARGOS_RUN}" "ArgosContas"
  nsExec::Exec 'taskkill /F /IM argosd.exe'
  nsExec::Exec ${ARGOS_STOP_PROXY}
!macroend
