; Before the files go, let Orchard put Windows back the way it found it.
; Skipped when an update is replacing one version with the next.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --restore'
  ${EndIf}
!macroend
