Unicode true
!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "0.2.0"
!endif
!ifndef SRC
  !define SRC "..\..\target\release"
!endif
!ifndef OUT
  !define OUT "..\..\release\HashiMemo_${VERSION}_x64_setup.exe"
!endif

Name "HashiMemo ${VERSION}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\HashiMemo"
InstallDirRegKey HKCU "Software\HashiMemo" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ICON "..\..\assets\icon.ico"
!define MUI_UNICON "..\..\assets\icon.ico"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "PortugueseBR"
!insertmacro MUI_LANGUAGE "English"

Section "HashiMemo" SecMain
  SetOutPath "$INSTDIR"
  File "${SRC}\hashimemo-app.exe"
  File "${SRC}\hashimemo.exe"
  File "..\..\LICENSE"
  File "..\..\README.md"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateDirectory "$SMPROGRAMS\HashiMemo"
  CreateShortcut "$SMPROGRAMS\HashiMemo\HashiMemo.lnk" "$INSTDIR\hashimemo-app.exe"
  CreateShortcut "$SMPROGRAMS\HashiMemo\Desinstalar HashiMemo.lnk" "$INSTDIR\uninstall.exe"

  WriteRegStr HKCU "Software\HashiMemo" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\HashiMemo" "DisplayName" "HashiMemo"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\HashiMemo" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\HashiMemo" "Publisher" "weslinsx"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\HashiMemo" "DisplayIcon" "$INSTDIR\hashimemo-app.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\HashiMemo" "UninstallString" "$INSTDIR\uninstall.exe"
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\HashiMemo" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\HashiMemo" "NoRepair" 1
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\hashimemo-app.exe"
  Delete "$INSTDIR\hashimemo.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$SMPROGRAMS\HashiMemo\HashiMemo.lnk"
  Delete "$SMPROGRAMS\HashiMemo\Desinstalar HashiMemo.lnk"
  RMDir "$SMPROGRAMS\HashiMemo"

  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\HashiMemo"
  DeleteRegKey HKCU "Software\HashiMemo"
SectionEnd
