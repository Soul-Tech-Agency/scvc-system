!macro NSIS_HOOK_PREUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --pending-count' $0
    ${If} $0 > 0
      MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "$0 tickets ainda não foram enviados ao sistema. Eles serão enviados de novo só se você instalar e escolher a data de início de novo.$\r$\n$\r$\nOK apaga os dados e a chave; Cancelar mantém os dados." /SD IDOK IDOK +2
      StrCpy $DeleteAppDataCheckboxState 0
    ${EndIf}
    ${If} $DeleteAppDataCheckboxState = 1
      ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --forget-credentials'
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RmDir /r "$LOCALAPPDATA\SCVC\Balanca"
    RmDir "$LOCALAPPDATA\SCVC"
  ${EndIf}
!macroend
