; ByteBite Code Native test-channel installer.
; Per-user, non-admin, isolated from production ByteBite Code, no automatic updates
; and no browser runtime bootstrap.

Unicode true
RequestExecutionLevel user

!include "LogicLib.nsh"
!include "x64.nsh"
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
  ; The process holds this handle until exit, including all Abort paths.
  System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\${BUNDLEID}.Setup") p.r0 ?e'
  Pop $1
  ${If} $0 P= 0
  ${OrIf} $1 = 183 ; ERROR_ALREADY_EXISTS
    Abort "Could not start setup. Close any other ${PRODUCTNAME} installer or uninstaller."
  ${EndIf}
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
      ${IPersistFile::Load} $1 '("$PLUGINSDIR\Native.lnk", ${STGM_READWRITE})i.r6'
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
            ${IPersistFile::Save} $1 '("$PLUGINSDIR\Native.lnk",1)i.r6'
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

; NTFS can rename an executing image. Hold GENERIC_WRITE with FILE_SHARE_DELETE
; across the rename so an active image is rejected and cannot start mid-swap.
; OPEN_EXISTING never creates a missing target. Do not follow a file symlink.
!macro LockFile path handle access sharing failed
  System::Call 'kernel32::CreateFileW(w "${path}", i ${access}, i ${sharing}, p 0, i 3, i 0x00200000, p 0) p.r0 ?e'
  Pop $1
  ${If} $0 P= -1
    ${If} $1 != 2 ; ERROR_FILE_NOT_FOUND
    ${AndIf} $1 != 3 ; ERROR_PATH_NOT_FOUND
      Goto ${failed}
    ${EndIf}
    StrCpy $0 0
  ${EndIf}
  StrCpy ${handle} $0
!macroend

!macro ReleaseFile handle
  ${If} ${handle} P<> 0
    System::Call 'kernel32::CloseHandle(p ${handle})'
  ${EndIf}
!macroend

; Each backup is a unique sibling of the installed file. Empty means untouched,
; "-" means a new file. Never move or remove the whole installation directory.
!macro BackupFile directory file backup
  ${If} ${FileExists} "${directory}\${file}"
    GetTempFileName $R0 "${directory}"
    IfErrors rollback
    System::Call 'kernel32::MoveFileExW(w "${directory}\${file}", w "$R0", i 1) i.r0'
    ${If} $0 = 0
      Delete "$R0"
      Goto rollback
    ${EndIf}
    StrCpy ${backup} "$R0"
  ${EndIf}
!macroend

!macro InstallFile file backup
  !insertmacro BackupFile "$INSTDIR" "${file}" ${backup}
  System::Call 'kernel32::CopyFileW(w "$PLUGINSDIR\${file}", w "$INSTDIR\${file}", i 1) i.r0'
  ${If} $0 = 0
    Goto rollback
  ${EndIf}
  ${If} ${backup} == ""
    StrCpy ${backup} "-"
  ${EndIf}
!macroend

!macro RestoreFile path backup
  ${If} ${backup} == "-"
    Delete "${path}"
  ${ElseIf} ${backup} != ""
    System::Call 'kernel32::MoveFileExW(w "${backup}", w "${path}", i 1) i.r0'
    ${If} $0 = 0
      SetErrors
    ${EndIf}
  ${EndIf}
!macroend

!macro DiscardBackup backup
  ${If} ${backup} != "-"
    Delete "${backup}"
  ${EndIf}
!macroend

; Use one registry transaction for both HKCU keys. A failed upgrade must
; preserve even missing values and non-default types in the previous keys.
; $7 holds the transaction, $8 the current key (KEY_SET_VALUE).
!macro OpenRegistration key
  System::Call 'advapi32::RegCreateKeyTransactedW(p 0x80000001, w "${key}", i 0, p 0, i 0, i 2, p 0, *p .r8, p 0, p r7, p 0) i.r0'
  ${If} $0 != 0
    Goto rollback
  ${EndIf}
!macroend

!macro RegisterString name data
  StrCpy $1 '${data}'
  StrLen $2 $1
  IntOp $2 $2 + 1
  IntOp $2 $2 * 2 ; REG_SZ includes the terminating UTF-16 NUL.
  System::Call 'advapi32::RegSetValueExW(p r8, w "${name}", i 0, i 1, w r1, i r2) i.r0'
  ${If} $0 != 0
    Goto rollback
  ${EndIf}
!macroend

!macro RegisterDWORD name data
  System::Call 'advapi32::RegSetValueExW(p r8, w "${name}", i 0, i 4, *i ${data}, i 4) i.r0'
  ${If} $0 != 0
    Goto rollback
  ${EndIf}
!macroend

Section "ByteBite Code Native (required)"
  ${IfNot} ${RunningX64}
    Abort "ByteBite Code Native requires 64-bit Windows."
  ${EndIf}
  !insertmacro RequireNativeDirectory
  InitPluginsDir
  ClearErrors
  SetOutPath "$PLUGINSDIR"
  File "@MAIN_BINARY@"
  File /a "/oname=LICENSE" "@LICENSE@"
  File /a "/oname=THIRD_PARTY_NOTICES.md" "@NOTICES@"
  WriteUninstaller "$PLUGINSDIR\uninstall.exe"
  IfErrors 0 +2
    Abort "Could not prepare the installation files."

  ; CreateShortcut takes its working directory from $OUTDIR.
  StrCpy $OUTDIR "$INSTDIR"
  CreateShortcut "$PLUGINSDIR\Native.lnk" "$INSTDIR\${MAINBINARYNAME}" "" "$INSTDIR\${MAINBINARYNAME}" 0
  IfErrors 0 +2
    Abort "Could not create the Start menu shortcut."
  Call RegisterShortcut

  ; Stage the replacement on the Start menu volume before changing any files.
  ClearErrors
  CreateDirectory "$SMPROGRAMS"
  IfErrors shortcutFailed
  GetTempFileName $R5 "$SMPROGRAMS"
  IfErrors shortcutFailed
  System::Call 'kernel32::CopyFileW(w "$PLUGINSDIR\Native.lnk", w "$R5", i 0) i.r0'
  ${If} $0 = 0
    Delete "$R5"
    Goto shortcutFailed
  ${EndIf}

  StrCpy $R1 ""
  StrCpy $R2 ""
  StrCpy $R3 ""
  StrCpy $R4 ""
  StrCpy $R6 0
  StrCpy $R7 ""
  StrCpy $R8 "" ; New executable's current path.
  StrCpy $R9 0 ; New executable handle.
  StrCpy $9 0 ; Previous executable handle.
  StrCpy $8 0
  System::Call 'KtmW32::CreateTransaction(p 0, p 0, i 0, i 0, i 0, i 0, p 0) p.r7'
  ${If} $7 P= -1
  ${OrIf} $7 P= 0
    Delete "$R5"
    Abort "Could not start a registry transaction."
  ${EndIf}
  !insertmacro OpenRegistration "Software\Microsoft\Windows\CurrentVersion\Uninstall\${BUNDLEID}"
  !insertmacro RegisterString "DisplayName" "${PRODUCTNAME} (Test)"
  !insertmacro RegisterString "DisplayVersion" "${VERSION}"
  !insertmacro RegisterString "Publisher" "ByteBite Code"
  !insertmacro RegisterString "InstallLocation" "$INSTDIR"
  !insertmacro RegisterString "DisplayIcon" "$INSTDIR\${MAINBINARYNAME}"
  !insertmacro RegisterString "UninstallString" '"$INSTDIR\uninstall.exe"'
  !insertmacro RegisterDWORD "NoModify" 1
  !insertmacro RegisterDWORD "NoRepair" 1
  System::Call 'advapi32::RegCloseKey(p r8)'
  StrCpy $8 0
  !insertmacro OpenRegistration "Software\ByteBite Code Native"
  !insertmacro RegisterString "InstallDir" "$INSTDIR"
  !insertmacro RegisterString "Channel" "${CHANNEL}"
  !insertmacro RegisterDWORD "AutoUpdate" 0
  System::Call 'advapi32::RegCloseKey(p r8)'
  StrCpy $8 0

  ${IfNot} ${FileExists} "$INSTDIR\."
    CreateDirectory "$INSTDIR"
    IfErrors rollback
    StrCpy $R6 1
  ${EndIf}
  !insertmacro LockFile "$INSTDIR\${MAINBINARYNAME}" $9 0x40000000 4 rollback
  ; Stage on the install volume so the new image can stay locked through
  ; publication and registry commit, even when TEMP is on another volume.
  GetTempFileName $R8 "$INSTDIR"
  IfErrors rollback
  System::Call 'kernel32::CopyFileW(w "$PLUGINSDIR\${MAINBINARYNAME}", w "$R8", i 0) i.r0'
  ${If} $0 = 0
    Goto rollback
  ${EndIf}
  !insertmacro LockFile "$R8" $R9 0x40000000 4 rollback
  ${If} $R9 P= 0
    Goto rollback
  ${EndIf}
  ${If} $9 P<> 0
    !insertmacro BackupFile "$INSTDIR" "${MAINBINARYNAME}" $R1
  ${EndIf}
  System::Call 'kernel32::MoveFileW(w "$R8", w "$INSTDIR\${MAINBINARYNAME}") i.r0'
  ${If} $0 = 0
    Goto rollback
  ${EndIf}
  StrCpy $R8 "$INSTDIR\${MAINBINARYNAME}"
  !insertmacro InstallFile "LICENSE" $R2
  !insertmacro InstallFile "THIRD_PARTY_NOTICES.md" $R3
  !insertmacro InstallFile "uninstall.exe" $R4
  !insertmacro BackupFile "$SMPROGRAMS" "${PRODUCTNAME}.lnk" $R7
  System::Call 'kernel32::MoveFileW(w "$R5", w "$SMPROGRAMS\${PRODUCTNAME}.lnk") i.r0'
  ${If} $0 = 0
    Goto rollback
  ${EndIf}
  StrCpy $R5 ""
  ${If} $R7 == ""
    StrCpy $R7 "-"
  ${EndIf}
  System::Call 'KtmW32::CommitTransaction(p r7) i.r0'
  ${If} $0 = 0
    Goto rollback
  ${EndIf}
  System::Call 'kernel32::CloseHandle(p r7)'
  !insertmacro DiscardBackup $R7
  !insertmacro DiscardBackup $R4
  !insertmacro DiscardBackup $R3
  !insertmacro DiscardBackup $R2
  ${If} $R1 != ""
    Delete "$R1"
  ${EndIf}
  !insertmacro ReleaseFile $9
  !insertmacro ReleaseFile $R9
  Goto done

rollback:
  ${If} $8 P<> 0
    System::Call 'advapi32::RegCloseKey(p r8)'
  ${EndIf}
  System::Call 'KtmW32::RollbackTransaction(p r7)'
  System::Call 'kernel32::CloseHandle(p r7)'
  ClearErrors
  ${If} $R5 != ""
    Delete "$R5"
  ${EndIf}
  !insertmacro RestoreFile "$SMPROGRAMS\${PRODUCTNAME}.lnk" $R7
  !insertmacro RestoreFile "$INSTDIR\uninstall.exe" $R4
  !insertmacro RestoreFile "$INSTDIR\THIRD_PARTY_NOTICES.md" $R3
  !insertmacro RestoreFile "$INSTDIR\LICENSE" $R2
  ; Delete the locked replacement and close its handle to complete deletion
  ; before restoring the old name. Never overwrite a newly occupied path.
  ${If} $R8 != ""
    Delete "$R8"
  ${EndIf}
  !insertmacro ReleaseFile $R9
  ${If} $R1 != ""
    ; A pending delete on the replacement can outlive our own handle.
    ; Give the old image a bounded chance to reclaim its original name.
    StrCpy $2 0
    ${Do}
      System::Call 'kernel32::MoveFileW(w "$R1", w "$INSTDIR\${MAINBINARYNAME}") i.r0'
      IntOp $2 $2 + 1
      ${If} $0 <> 0
      ${OrIf} $2 >= 20
        ${ExitDo}
      ${EndIf}
      Sleep 100
    ${Loop}
    ${If} $0 = 0
      SetErrors
    ${EndIf}
  ${EndIf}
  !insertmacro ReleaseFile $9
  ${If} $R6 = 1
    RMDir "$INSTDIR"
  ${EndIf}
  IfErrors 0 +2
    Abort "Could not restore all files. Check for backups in $INSTDIR and $SMPROGRAMS."
  Abort "Could not install ${PRODUCTNAME}. Close the app and check file and registry permissions."
shortcutFailed:
  Abort "Could not prepare the Start menu shortcut."
done:
SectionEnd

Section "Uninstall"
  !insertmacro RequireNativeDirectory
  !insertmacro LockFile "$INSTDIR\${MAINBINARYNAME}" $9 0x40010000 4 inUse
  ; Hold DELETE access on the other files before removing anything. A
  ; shortcut or uninstaller locked against deletion leaves the app usable.
  !insertmacro LockFile "$SMPROGRAMS\${PRODUCTNAME}.lnk" $R1 0x10000 7 inUse
  !insertmacro LockFile "$INSTDIR\LICENSE" $R2 0x10000 7 inUse
  !insertmacro LockFile "$INSTDIR\THIRD_PARTY_NOTICES.md" $R3 0x10000 7 inUse
  !insertmacro LockFile "$INSTDIR\uninstall.exe" $R4 0x10000 7 inUse
  ClearErrors
  ${If} $9 P<> 0
    Delete "$INSTDIR\${MAINBINARYNAME}"
    !insertmacro ReleaseFile $9
    IfErrors inUse
  ${EndIf}
  Delete "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  !insertmacro ReleaseFile $R1
  !insertmacro ReleaseFile $R2
  !insertmacro ReleaseFile $R3
  ; Keep the uninstall entry and executable together for a retry.
  IfErrors 0 +2
    Abort "Could not remove all files. Close any programs using them and retry uninstalling."
  Delete "$INSTDIR\uninstall.exe"
  IfErrors 0 +2
    Abort "Could not remove the uninstaller. Close any programs using it and retry uninstalling."
  !insertmacro ReleaseFile $R4
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${BUNDLEID}"
  DeleteRegKey HKCU "Software\ByteBite Code Native"
  Goto done
inUse:
  Abort "Close ${PRODUCTNAME} and any programs using its files before uninstalling."
done:
SectionEnd
