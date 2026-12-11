; O app fica escondido na bandeja ao fechar a janela, então o instalador (e o desinstalador)
; encerram o processo sozinhos antes de checar se ele está rodando. Tenta pelo nome do
; binário e pelo nome do produto, com taskkill e depois PowerShell, e registra o resultado
; no log do instalador (Mostrar detalhes) para diagnóstico.
!macro MUSIX_KILL_APP
  nsExec::ExecToStack 'taskkill /F /T /IM "${MAINBINARYNAME}.exe"'
  Pop $0
  Pop $1
  DetailPrint "taskkill ${MAINBINARYNAME}.exe: codigo $0 $1"
  nsExec::ExecToStack 'taskkill /F /T /IM "${PRODUCTNAME}.exe"'
  Pop $0
  Pop $1
  DetailPrint "taskkill ${PRODUCTNAME}.exe: codigo $0 $1"
  nsExec::ExecToStack 'powershell -NoProfile -WindowStyle Hidden -Command "Get-Process | Where-Object { $$_.Name -in @(\"${MAINBINARYNAME}\",\"${PRODUCTNAME}\") } | Stop-Process -Force -ErrorAction SilentlyContinue"'
  Pop $0
  Pop $1
  Sleep 1500
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro MUSIX_KILL_APP
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro MUSIX_KILL_APP
!macroend
