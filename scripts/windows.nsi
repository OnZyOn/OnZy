Unicode true
!include "MUI2.nsh"
!include "x64.nsh"
!define MUI_ICON "..\Resources\OnZy.ico"
!define MUI_UNICON "..\Resources\OnZy.ico"
!define APPKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\OnZy"
Name "OnZy ${VERSION}"
OutFile "..\dist\OnZy-${VERSION}-Windows-x64-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\OnZy"
RequestExecutionLevel user
SetCompressor /SOLID lzma
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "OnZy"
VIAddVersionKey "LegalCopyright" "© 2026 Ondřej Zýka"
VIAddVersionKey "FileDescription" "OnZy Setup ${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Czech"
LangString Require64 ${LANG_ENGLISH} "OnZy requires 64-bit Windows."
LangString Require64 ${LANG_CZECH} "OnZy vyžaduje 64bitové Windows."
!ifdef PREVIEW_LANGUAGES
!insertmacro MUI_LANGUAGE "German"
!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "French"
LangString Require64 ${LANG_GERMAN} "OnZy benötigt eine 64-Bit-Version von Windows."
LangString Require64 ${LANG_SPANISH} "OnZy requiere Windows de 64 bits."
LangString Require64 ${LANG_FRENCH} "OnZy nécessite Windows 64 bits."
!endif

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK "$(Require64)"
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
  WriteRegStr HKCU "${APPKEY}" "DisplayVersion" "${VERSION}"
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
