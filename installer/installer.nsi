Unicode true
!include MUI2.nsh
!include x64.nsh
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\BillableFlow"
!define ABOUT "Time tracking for drafters"
Name "BillableFlow"
Caption "BillableFlow Setup - ${ABOUT}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\BillableFlow"
RequestExecutionLevel user
SetCompressor /SOLID lzma
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "BillableFlow"
VIAddVersionKey FileDescription "BillableFlow Setup - ${ABOUT}"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey LegalCopyright ""
!define MUI_ICON "../app/icons/icon.ico"
!define MUI_UNICON "../app/icons/icon.ico"
!define MUI_FINISHPAGE_TITLE "BillableFlow is installed"
!define MUI_FINISHPAGE_TEXT "BillableFlow is time tracking for drafters. Record your drawing time, revisions and rates by client and project.$\r$\n$\r$\nChoose Finish to close Setup."
!define MUI_FINISHPAGE_RUN "$INSTDIR\billableflow.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open BillableFlow"
!define MUI_UNCONFIRMPAGE_TEXT_TOP "This removes the program only. Your time records and backups stay on this PC."
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

!macro CheckClosed
  ; A running program holds its file open. Give it 10 seconds to finish closing
  ; (it backs up as it closes), then ask, rather than stop it mid-save.
  retry:
  StrCpy $1 0
  again:
  IfFileExists "$INSTDIR\billableflow.exe" 0 closed
  ClearErrors
  FileOpen $0 "$INSTDIR\billableflow.exe" a
  IfErrors 0 free
  IntOp $1 $1 + 1
  Sleep 500
  IntCmp $1 20 0 again
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "BillableFlow is open. Close it, then choose Retry." /SD IDCANCEL IDRETRY retry
  Abort
  free:
  FileClose $0
  closed:
!macroend

Section
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "BillableFlow needs 64-bit Windows." /SD IDOK
    Abort
  ${EndIf}
  !insertmacro CheckClosed
  SetOutPath "$INSTDIR"
  File "${BIN}/billableflow.exe"
  File "${BIN}/WebView2Loader.dll"
  SetOutPath "$INSTDIR\Help"
  File "../ui/help/*.*"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\BillableFlow.lnk" "$INSTDIR\billableflow.exe" "" "" "" SW_SHOWNORMAL "" "${ABOUT}"
  CreateShortcut "$SMPROGRAMS\BillableFlow Help.lnk" "$INSTDIR\Help\help.html"
  CreateShortcut "$DESKTOP\BillableFlow.lnk" "$INSTDIR\billableflow.exe" "" "" "" SW_SHOWNORMAL "" "${ABOUT}"
  WriteRegStr HKCU "${UNKEY}" DisplayName "BillableFlow"
  WriteRegStr HKCU "${UNKEY}" DisplayVersion "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" Comments "${ABOUT}"
  WriteRegStr HKCU "${UNKEY}" Publisher "BillableFlow"
  WriteRegStr HKCU "${UNKEY}" DisplayIcon "$INSTDIR\billableflow.exe"
  WriteRegStr HKCU "${UNKEY}" InstallLocation "$INSTDIR"
  WriteRegStr HKCU "${UNKEY}" UninstallString '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNKEY}" QuietUninstallString '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNKEY}" NoModify 1
  WriteRegDWORD HKCU "${UNKEY}" NoRepair 1
  SetRegView 64
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  ${If} $0 == ""
    ReadRegStr $0 HKCU "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  ${EndIf}
  ${If} $0 == ""
    MessageBox MB_ICONINFORMATION "BillableFlow is installed, but this PC is missing Microsoft Edge WebView2, which normally comes with Windows 11. Install the WebView2 Runtime from Microsoft before opening BillableFlow." /SD IDOK
  ${EndIf}
SectionEnd

Section Uninstall
  !insertmacro CheckClosed
  Delete "$INSTDIR\billableflow.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\uninstall.exe"
  RMDir /r "$INSTDIR\Help"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\BillableFlow.lnk"
  Delete "$SMPROGRAMS\BillableFlow Help.lnk"
  Delete "$DESKTOP\BillableFlow.lnk"
  DeleteRegKey HKCU "${UNKEY}"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "BillableFlow"
SectionEnd
