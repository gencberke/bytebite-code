; ByteBite Code Native test-channel installer.
; Per-user, non-admin, isolated from production ByteBite Code, no automatic updates
; and no browser runtime bootstrap.

Unicode true
RequestExecutionLevel user

!include "LogicLib.nsh"
!include "Win\COM.nsh"
!include "Win\Propkey.nsh"

!define PRODUCTNAME "@PRODUCT_NAME@"
!define MAINBINARYNAME "@MAIN_BINARY_NAME@"
!define BUNDLEID "@IDENTIFIER@"
!define VERSION "@VERSION@"
!define INSTALLMODE "currentUser"
!define ARCH "x64"
!define CHANNEL "test"
!define INSTALLDIR "$LOCALAPPDATA\ByteBite Code Native"

Name "${PRODUCTNAME}"
Caption "${PRODUCTNAME} Setup"
BrandingText "${PRODUCTNAME} (Test)"
OutFile "@OUTFILE@"
InstallDir "${INSTALLDIR}"
Icon "@ICON@"
UninstallIcon "@ICON@"

VIProductVersion "@VERSION4@"
VIAddVersionKey "ProductName" "${PRODUCTNAME}"
VIAddVersionKey "CompanyName" "ByteBite Code"
VIAddVersionKey "FileDescription" "ByteBite Code Native (Test) installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "MIT"

Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

; Reject /D= overrides and relocated uninstallers before touching shared file
; names such as LICENSE or uninstall.exe. A junction must not redirect either.
!macro RequireNativeDirectory
  SetShellVarContext current
  ${If} $INSTDIR != "${INSTALLDIR}"
    Abort "Only ${INSTALLDIR} is supported."
  ${EndIf}
  System::Call 'kernel32::GetFileAttributesW(w "$INSTDIR") i.r0'
  ${If} $0 != -1
    IntOp $0 $0 & 0x400 ; FILE_ATTRIBUTE_REPARSE_POINT
    ${If} $0 != 0
      Abort "The native install directory is redirected."
    ${EndIf}
  ${EndIf}
  IfFileExists "$INSTDIR\ByteBite Code.exe" 0 +2
    Abort "This folder contains the production ByteBite Code."
!macroend

; Persist the same PKEY_AppUserModel_ID that the native toast backend reads.
; Use the NSIS shell-link interfaces shipped with the Tauri toolchain.
Function RegisterShortcut
  StrCpy $6 -1
  !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
  ${If} $0 P<> 0
    ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}",.r1)'
    ${If} $1 P<> 0
      ${IPersistFile::Load} $1 '("$SMPROGRAMS\${PRODUCTNAME}.lnk", ${STGM_READWRITE})i.r6'
      ${If} $6 >= 0
        ${IUnknown::QueryInterface} $0 '("${IID_IPropertyStore}",.r2)i.r6'
        ${If} $2 P<> 0
          System::Call 'Oleaut32::SysAllocString(w "${BUNDLEID}") p.r3'
          System::Call '*${SYSSTRUCT_PROPERTYKEY}(${PKEY_AppUserModel_ID})p.r4'
          System::Call '*${SYSSTRUCT_PROPVARIANT}(${VT_BSTR},,&i4 $3)p.r5'
          ${IPropertyStore::SetValue} $2 '($4,$5)i.r6'
          System::Call 'Oleaut32::SysFreeString(p r3)'
          System::Free $4
          System::Free $5
          ${If} $6 >= 0
            ${IPropertyStore::Commit} $2 '()i.r6'
          ${EndIf}
          ${IUnknown::Release} $2 ""
          ${If} $6 >= 0
            ${IPersistFile::Save} $1 '("$SMPROGRAMS\${PRODUCTNAME}.lnk",1)i.r6'
          ${EndIf}
        ${EndIf}
      ${EndIf}
      ${IUnknown::Release} $1 ""
    ${EndIf}
    ${IUnknown::Release} $0 ""
  ${EndIf}
  ${If} $6 < 0
    Abort "Could not register the Start menu shortcut for notifications."
  ${EndIf}
FunctionEnd

Section "ByteBite Code Native (required)"
  !insertmacro RequireNativeDirectory
  SetOutPath "$INSTDIR"
  File "@MAIN_BINARY@"
  File /a "/oname=LICENSE" "@LICENSE@"
  File /a "/oname=THIRD_PARTY_NOTICES.md" "@NOTICES@"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${BUNDLEID}" "DisplayName" "${PRODUCTNAME} (Test)"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${BUNDLEID}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${BUNDLEID}" "Publisher" "ByteBite Code"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${BUNDLEID}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${BUNDLEID}" "DisplayIcon" "$INSTDIR\${MAINBINARYNAME}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${BUNDLEID}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${BUNDLEID}" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${BUNDLEID}" "NoRepair" 1
  WriteRegStr HKCU "Software\ByteBite Code Native" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\ByteBite Code Native" "Channel" "${CHANNEL}"
  WriteRegDWORD HKCU "Software\ByteBite Code Native" "AutoUpdate" 0

  ClearErrors
  CreateDirectory "$SMPROGRAMS"
  CreateShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}" "" "$INSTDIR\${MAINBINARYNAME}" 0
  IfErrors 0 +2
    Abort "Could not create the Start menu shortcut."
  Call RegisterShortcut
SectionEnd

Section "Uninstall"
  !insertmacro RequireNativeDirectory
  ClearErrors
  Delete "$INSTDIR\${MAINBINARYNAME}"
  IfErrors 0 +2
    Abort "Close ${PRODUCTNAME} before uninstalling."
  Delete "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${BUNDLEID}"
  DeleteRegKey HKCU "Software\ByteBite Code Native"
SectionEnd
