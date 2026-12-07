!macro NSIS_HOOK_POSTINSTALL
  ExecWait '"$SYSDIR\netsh.exe" advfirewall firewall delete rule name="JL-D Desktop Mon Manager TCP"'
  ExecWait '"$SYSDIR\netsh.exe" advfirewall firewall delete rule name="JL-D Desktop Mon Manager UDP"'
  ExecWait '"$SYSDIR\netsh.exe" advfirewall firewall add rule name="JL-D Desktop Mon Manager TCP" dir=in action=allow protocol=TCP localport=47650 profile=any' $0
  StrCmp $0 0 +3
    MessageBox MB_ICONSTOP "Failed to create Windows Firewall rule for TCP 47650."
    Abort
  ExecWait '"$SYSDIR\netsh.exe" advfirewall firewall add rule name="JL-D Desktop Mon Manager UDP" dir=in action=allow protocol=UDP localport=47651 profile=any' $0
  StrCmp $0 0 +3
    MessageBox MB_ICONSTOP "Failed to create Windows Firewall rule for UDP 47651."
    Abort
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ExecWait '"$SYSDIR\netsh.exe" advfirewall firewall delete rule name="JL-D Desktop Mon Manager TCP"'
  ExecWait '"$SYSDIR\netsh.exe" advfirewall firewall delete rule name="JL-D Desktop Mon Manager UDP"'
!macroend
