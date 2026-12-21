Unicode true
!include "MUI2.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
Var UpdatePid
Var Portable
Var Stage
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
!insertmacro MUI_LANGUAGE "German"
!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "French"
LangString Require64 ${LANG_GERMAN} "OnZy benötigt eine 64-Bit-Version von Windows."
LangString Require64 ${LANG_SPANISH} "OnZy requiere Windows de 64 bits."
LangString Require64 ${LANG_FRENCH} "OnZy nécessite Windows 64 bits."

LangString UpdateError ${LANG_ENGLISH} "Cannot replace OnZy. Close all copies and try again."
LangString UpdateError ${LANG_CZECH} "OnZy nelze nahradit. Zavřete všechny kopie a zkuste to znovu."
LangString UpdateError ${LANG_GERMAN} "OnZy kann nicht ersetzt werden. Schließen Sie alle Instanzen und versuchen Sie es erneut."
LangString UpdateError ${LANG_SPANISH} "No se puede reemplazar OnZy. Cierre todas las copias e inténtelo de nuevo."
LangString UpdateError ${LANG_FRENCH} "Impossible de remplacer OnZy. Fermez toutes les instances et réessayez."

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK "$(Require64)"
    Abort
  ${EndIf}
  ${GetParameters} $0
  ${GetOptions} $0 "/ONZYUPDATE=" $UpdatePid
  ${If} $UpdatePid != ""
    ClearErrors
    ${GetOptions} $0 "/PORTABLE" $1
    ${IfNot} ${Errors}
      StrCpy $Portable 1
    ${EndIf}
    ; Only wait for our original process. Never terminate another session.
    StrCpy $1 $UpdatePid
    System::Call 'kernel32::OpenProcess(i 0x00100000, i 0, i r1) p.r2'
    ${If} $2 P<> 0
      System::Call 'kernel32::WaitForSingleObject(p r2, i 30000) i.r3'
      System::Call 'kernel32::CloseHandle(p r2)'
      ${If} $3 != 0
        MessageBox MB_OK|MB_ICONSTOP "$(UpdateError)"
        Abort
      ${EndIf}
    ${EndIf}
    IfFileExists "$INSTDIR\OnZy.exe" +3
    MessageBox MB_OK|MB_ICONSTOP "$(UpdateError)"
    Abort
  ${EndIf}
FunctionEnd

; Keep unrelated files intact, including in a portable installation.
!macro Files action
  !insertmacro ${action} "WebView2Loader.dll"
  !insertmacro ${action} "onzy_media.pyd"
  !insertmacro ${action} "LICENCE-WINDOWS.txt"
  !insertmacro ${action} "LICENCE-TRETICH-STRAN.md"
  !insertmacro ${action} "COPYRIGHT-library.html"
  !insertmacro ${action} "WINDOWS.md"
  ${If} $Portable != 1
    !insertmacro ${action} "Uninstall.exe"
  ${EndIf}
  !insertmacro ${action} "OnZy.exe"
!macroend

!macro ReplaceFile name
  IfFileExists "$INSTDIR\${name}\*.*" rollback
  ClearErrors
  ${If} ${FileExists} "$INSTDIR\${name}"
    Rename "$INSTDIR\${name}" "$Stage\old\${name}"
    IfErrors rollback
  ${EndIf}
  Rename "$Stage\new\${name}" "$INSTDIR\${name}"
  IfErrors rollback
!macroend
!macro RestoreFile name
  ${IfNot} ${FileExists} "$Stage\new\${name}"
    Rename "$INSTDIR\${name}" "$Stage\new\${name}"
  ${EndIf}
  ${If} ${FileExists} "$Stage\old\${name}"
    Rename "$Stage\old\${name}" "$INSTDIR\${name}"
  ${EndIf}
!macroend

Section
  SetShellVarContext current
  ClearErrors
  SetOutPath "$INSTDIR"
  IfErrors failed
  GetTempFileName $Stage "$INSTDIR"
  IfErrors failed
  Delete "$Stage"
  CreateDirectory "$Stage\old"
  SetOutPath "$Stage\new"
  IfErrors failed
  File "${BUNDLE}/*"
  IfErrors failed
  ${If} $Portable != 1
    WriteUninstaller "$Stage\new\Uninstall.exe"
    IfErrors failed
  ${EndIf}
  SetOutPath "$INSTDIR"
  !insertmacro Files ReplaceFile
  ${If} $UpdatePid != ""
    ClearErrors
    Exec '"$INSTDIR\OnZy.exe"'
    IfErrors rollback
  ${EndIf}
  ${If} $Portable != 1
    CreateShortcut "$SMPROGRAMS\OnZy.lnk" "$INSTDIR\OnZy.exe"
    WriteRegStr HKCU "${APPKEY}" "DisplayName" "OnZy"
    WriteRegStr HKCU "${APPKEY}" "DisplayIcon" "$INSTDIR\OnZy.exe"
    WriteRegStr HKCU "${APPKEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${APPKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  ${EndIf}
  RMDir /r "$Stage"
  Goto done
rollback:
  !insertmacro Files RestoreFile
  ; If a restore fails, leave the original files in old for recovery.
  RMDir /r "$Stage\new"
  RMDir "$Stage\old"
  RMDir "$Stage"
failed:
  MessageBox MB_OK|MB_ICONSTOP "$(UpdateError)"
  Abort
done:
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
