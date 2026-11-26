; The Windows registration uses the fixed Zeus client and ZeusURL ProgID.
; Verify their ownership before cleaning these specific per-user entries.
!macro NSIS_HOOK_POSTUNINSTALL
  Push $R0
  Push $R1
  ReadRegStr $R0 HKCU "Software\RegisteredApplications" "Zeus"
  ReadRegStr $R1 HKCU "Software\Clients\StartMenuInternet\Zeus" ""
  ${If} $R0 == "Software\Clients\StartMenuInternet\Zeus\Capabilities"
  ${AndIf} $R1 == "Zeus"
    ReadRegStr $R0 HKCU "Software\Clients\StartMenuInternet\Zeus\Capabilities\URLAssociations" "http"
    ReadRegStr $R1 HKCU "Software\Clients\StartMenuInternet\Zeus\Capabilities\URLAssociations" "https"
    ${If} $R0 == "ZeusURL"
    ${AndIf} $R1 == "ZeusURL"
      ReadRegStr $R0 HKCU "Software\Classes\ZeusURL" ""
      ${If} $R0 == "Zeus Web Page"
        DeleteRegKey HKCU "Software\Classes\ZeusURL"
      ${EndIf}
    ${EndIf}
    DeleteRegKey HKCU "Software\Clients\StartMenuInternet\Zeus"
    DeleteRegValue HKCU "Software\RegisteredApplications" "Zeus"
  ${EndIf}
  Pop $R1
  Pop $R0
!macroend
