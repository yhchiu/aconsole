; Per-user installer around the same executable as the portable ZIP.
; tools/package-windows.sh runs it from the repository root:
;   makensis -WX -NOCD -DVERSION=x.y.z -DEXE=aconsole.exe -DOUT=aconsole-setup.exe packaging/installer.nsi
; Silent use: setup.exe /S [/DESKTOP=0|1] [/D=C:\directory], Uninstall.exe /S
Unicode true
SetCompressor /SOLID lzma
ManifestDPIAware true
!include MUI2.nsh
!include FileFunc.nsh
!include LogicLib.nsh
!include Sections.nsh
!include WinVer.nsh
!include x64.nsh

; Keep these names stable so that every version upgrades the previous one.
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\aconsole"
!define SITE "https://github.com/yhchiu/aconsole"
Name "aconsole"
BrandingText "aconsole ${VERSION}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\aconsole"
InstallDirRegKey HKCU "${KEY}" "InstallLocation"
RequestExecutionLevel user
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "aconsole"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "aconsole Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "aconsole contributors, GPL-3.0-only"

!define MUI_ICON "assets/icon/aconsole.ico"
!define MUI_UNICON "assets/icon/aconsole.ico"
!define MUI_COMPONENTSPAGE_NODESC
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "TradChinese"

LangString DesktopName ${LANG_ENGLISH} "Desktop shortcut"
LangString DesktopName ${LANG_TRADCHINESE} "桌面捷徑"
LangString Unsupported ${LANG_ENGLISH} "aconsole needs 64-bit Windows 10 version 1809 or later."
LangString Unsupported ${LANG_TRADCHINESE} "aconsole 需要 64 位元的 Windows 10 1809 以上版本。"
LangString Running ${LANG_ENGLISH} "aconsole is still running. Close all of its windows, then try again."
LangString Running ${LANG_TRADCHINESE} "aconsole 仍在執行。請關閉所有 aconsole 視窗後再試一次。"

; Windows locks a running executable. Stop before changing anything else.
!macro CheckClosed un
Function ${un}CheckClosed
    retry:
    ${If} ${FileExists} "$INSTDIR\aconsole.exe"
        ClearErrors
        FileOpen $0 "$INSTDIR\aconsole.exe" a
        ${If} ${Errors}
            MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(Running)" /SD IDCANCEL IDRETRY retry
            SetErrorLevel 4
            Quit
        ${EndIf}
        FileClose $0
    ${EndIf}
FunctionEnd
!macroend
!insertmacro CheckClosed ""
!insertmacro CheckClosed "un."

Section "aconsole"
    SectionIn RO
    Call CheckClosed
    SetOutPath "$INSTDIR"
    File "/oname=aconsole.exe" "${EXE}"
    File "LICENSE"
    File "assets/jetbrains-mono/OFL.txt"
    File "/oname=example.toml" "examples/aconsole.toml"
    WriteUninstaller "$INSTDIR\Uninstall.exe"

    ; The output path becomes the shortcut's working directory, which new shells inherit.
    SetOutPath "$PROFILE"
    CreateShortcut "$SMPROGRAMS\aconsole.lnk" "$INSTDIR\aconsole.exe"

    WriteRegStr HKCU "${KEY}" "DisplayName" "aconsole"
    WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\aconsole.exe"
    WriteRegStr HKCU "${KEY}" "Publisher" "aconsole contributors"
    WriteRegStr HKCU "${KEY}" "URLInfoAbout" "${SITE}"
    WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    WriteRegDWORD HKCU "${KEY}" "EstimatedSize" $0
    WriteRegDWORD HKCU "${KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd

Section /o "$(DesktopName)" Desktop
    SetOutPath "$PROFILE"
    CreateShortcut "$DESKTOP\aconsole.lnk" "$INSTDIR\aconsole.exe"
    WriteRegDWORD HKCU "${KEY}" "DesktopShortcut" 1
SectionEnd

Section "-Remove the deselected shortcut"
    ${IfNot} ${SectionIsSelected} ${Desktop}
        ReadRegDWORD $0 HKCU "${KEY}" "DesktopShortcut"
        ${If} $0 == 1
            Delete "$DESKTOP\aconsole.lnk"
            DeleteRegValue HKCU "${KEY}" "DesktopShortcut"
        ${EndIf}
    ${EndIf}
SectionEnd

Function .onInit
    ; aconsole needs ConPTY, which first shipped in build 17763.
    ${IfNot} ${RunningX64}
    ${OrIfNot} ${AtLeastWin10}
    ${OrIfNot} ${AtLeastBuild} 17763
        MessageBox MB_OK|MB_ICONSTOP "$(Unsupported)" /SD IDOK
        SetErrorLevel 3
        Quit
    ${EndIf}
    ; Upgrades keep the earlier choice unless the command line overrides it.
    ReadRegDWORD $0 HKCU "${KEY}" "DesktopShortcut"
    ${GetParameters} $1
    ClearErrors
    ${GetOptions} $1 "/DESKTOP=" $2
    ${IfNot} ${Errors}
        StrCpy $0 $2
    ${EndIf}
    ${If} $0 == 1
        !insertmacro SelectSection ${Desktop}
    ${EndIf}
FunctionEnd

; Delete only what the installer created. Settings live in %APPDATA%\aconsole.
Section "Uninstall"
    Call un.CheckClosed
    SetOutPath "$TEMP"
    Delete "$INSTDIR\aconsole.exe"
    Delete "$INSTDIR\LICENSE"
    Delete "$INSTDIR\OFL.txt"
    Delete "$INSTDIR\example.toml"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"
    ReadRegDWORD $0 HKCU "${KEY}" "DesktopShortcut"
    ${If} $0 == 1
        Delete "$DESKTOP\aconsole.lnk"
    ${EndIf}
    Delete "$SMPROGRAMS\aconsole.lnk"
    DeleteRegKey HKCU "${KEY}"
SectionEnd
