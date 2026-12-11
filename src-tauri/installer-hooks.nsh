; Por que isto existe: o instalador do Tauri checa, pelo Restart Manager do Windows, se algum
; processo está com o executável aberto. Se achar um que não consegue fechar (permissão negada,
; por exemplo antivírus, indexador ou processo de outra sessão), ele aborta com "Insufficient
; permissions to close MUSIX", mesmo sem o MUSIX estar rodando. Aqui o executável antigo é
; encerrado (taskkill) e RENOMEADO antes da checagem: o Windows deixa renomear um .exe em uso,
; e a checagem passa a olhar um caminho que não existe mais. O .old é apagado depois.

!macro MUSIX_KILL_APP
  nsExec::ExecToStack 'taskkill /F /T /IM "${MAINBINARYNAME}.exe"'
  Pop $0
  Pop $1
  DetailPrint "taskkill ${MAINBINARYNAME}.exe: codigo $0"
  nsExec::ExecToStack 'taskkill /F /T /IM "${PRODUCTNAME}.exe"'
  Pop $0
  Pop $1
  DetailPrint "taskkill ${PRODUCTNAME}.exe: codigo $0"
  Sleep 800
!macroend

!macro MUSIX_RENAME_EXE name
  IfFileExists "$INSTDIR\${name}" 0 +7
  Delete "$INSTDIR\${name}.old"
  ClearErrors
  Rename "$INSTDIR\${name}" "$INSTDIR\${name}.old"
  IfErrors 0 +2
  DetailPrint "nao consegui renomear ${name}"
  DetailPrint "executavel antigo afastado: ${name}"
!macroend

!macro MUSIX_FREE_APP
  !insertmacro MUSIX_KILL_APP
  !insertmacro MUSIX_RENAME_EXE "${MAINBINARYNAME}.exe"
  !insertmacro MUSIX_RENAME_EXE "${PRODUCTNAME}.exe"
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro MUSIX_FREE_APP
!macroend

!macro NSIS_HOOK_POSTINSTALL
  Delete /REBOOTOK "$INSTDIR\${MAINBINARYNAME}.exe.old"
  Delete /REBOOTOK "$INSTDIR\${PRODUCTNAME}.exe.old"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro MUSIX_FREE_APP
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete /REBOOTOK "$INSTDIR\${MAINBINARYNAME}.exe.old"
  Delete /REBOOTOK "$INSTDIR\${PRODUCTNAME}.exe.old"
!macroend
