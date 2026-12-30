!macro NSIS_HOOK_PREUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    ClearErrors
    StrCpy $0 ""
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --pending-count' $0
    ${If} ${Errors}
    ${OrIf} $0 == ""
    ${OrIf} $0 < 0
      MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "Não foi possível saber se há tickets ainda não enviados ao sistema. Se houver, eles serão enviados de novo só se você instalar e escolher a data de início de novo.$\r$\n$\r$\nOK apaga os dados e a chave; Cancelar mantém os dados." /SD IDOK IDOK +2
      StrCpy $DeleteAppDataCheckboxState 0
    ${ElseIf} $0 > 0
      MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "Tickets que saíram da fila sem ser enviados e ainda estão em Com erro, mais os que ainda esperam envio: $0. Eles serão enviados de novo só se você instalar e escolher a data de início de novo.$\r$\n$\r$\nOK apaga os dados e a chave; Cancelar mantém os dados." /SD IDOK IDOK +2
      StrCpy $DeleteAppDataCheckboxState 0
    ${EndIf}
    ${If} $DeleteAppDataCheckboxState = 1
      ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --forget-credentials'
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}"
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "${PRODUCTNAME}"
  ${EndIf}
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RmDir /r "$LOCALAPPDATA\SCVC\Balanca"
    RmDir "$LOCALAPPDATA\SCVC"
  ${EndIf}
!macroend
