; NSIS hooks for the Velox installer.
; Registers the browser native messaging host on install and removes it on
; uninstall by running the app once with a dedicated flag (the app writes the
; manifests and registry entries itself, with proper JSON escaping).

!macro NSIS_HOOK_POSTINSTALL
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --register-native-host'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --unregister-native-host'
!macroend
