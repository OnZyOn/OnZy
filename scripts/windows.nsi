Unicode true
!include "MUI2.nsh"
!include "x64.nsh"
!define MUI_ICON "..\Resources\OnZy.ico"
!define MUI_UNICON "..\Resources\OnZy.ico"
!define APPKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\OnZy"
Name "OnZy 0.5.1"
OutFile "..\dist\OnZy-0.5.1-Windows-x64-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\OnZy"
RequestExecutionLevel user
SetCompressor /SOLID lzma
VIProductVersion "0.5.1.0"
VIAddVersionKey "ProductName" "OnZy"
VIAddVersionKey "LegalCopyright" "© 2026 Ondřej Zýka"
VIAddVersionKey "FileDescription" "Instalace OnZy 0.5.1"
VIAddVersionKey "FileVersion" "0.5.1"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Czech"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK "OnZy vyžaduje 64bitové Windows."
    Abort
  ${EndIf}
FunctionEnd
Section
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File "${BUNDLE}/*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\OnZy.lnk" "$INSTDIR\OnZy.exe"
  WriteRegStr HKCU "${APPKEY}" "DisplayName" "OnZy"
  WriteRegStr HKCU "${APPKEY}" "DisplayIcon" "$INSTDIR\OnZy.exe"
  WriteRegStr HKCU "${APPKEY}" "DisplayVersion" "0.5.1"
  WriteRegStr HKCU "${APPKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd
Section "Uninstall"
  SetShellVarContext current
  Delete "$SMPROGRAMS\OnZy.lnk"
  Delete "$INSTDIR\OnZy.exe"
  Delete "$INSTDIR\onzy_media.pyd"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\LICENCE-WINDOWS.txt"
  Delete "$INSTDIR\LICENCE-TRETICH-STRAN.md"
  Delete "$INSTDIR\COPYRIGHT-library.html"
  Delete "$INSTDIR\WINDOWS.md"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${APPKEY}"
SectionEnd
