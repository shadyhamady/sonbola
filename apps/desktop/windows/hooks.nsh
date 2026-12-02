; Lets the Android POS tablet and the manager phone reach the LAN server (port 47123) through Windows Firewall.
; Scoped to the local subnet; added on install, removed on uninstall.

!macro NSIS_HOOK_POSTINSTALL
  nsExec::Exec 'netsh advfirewall firewall delete rule name="Sonbola"'
  nsExec::Exec 'netsh advfirewall firewall add rule name="Sonbola" dir=in action=allow program="$INSTDIR\${MAINBINARYNAME}.exe" enable=yes profile=any remoteip=localsubnet'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::Exec 'netsh advfirewall firewall delete rule name="Sonbola"'
!macroend
