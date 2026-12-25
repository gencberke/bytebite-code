import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import {
  cargoWorkspaceVersion,
  installerName,
  installerScriptChecks,
  readInstallerScript,
  sameFileVersion,
  sha256Sums
} from '../../scripts/windows-package-contract.mjs'

// The parts of a Tauri 2 installer.nsi the contract reads, as the generator writes them.
const script = ({ installMode = 'currentUser', sidecar = false } = {}) => `
!define PRODUCTNAME "ByteBite Code"
!define VERSION "0.2.20"
!define INSTALLMODE "${installMode}"
!define INSTALLWEBVIEW2MODE "downloadBootstrapper"
!define ARCH "x64"
!define MAINBINARYNAME "ByteBite Code"
!define MAINBINARYSRCPATH "C:\\repo\\target\\release\\ByteBite Code.exe"
!define BUNDLEID "dev.bytebite.code"
      !if "\${INSTALLWEBVIEW2MODE}" == "embedBootstrapper"
        File "/oname=$TEMP\\MicrosoftEdgeWebview2Setup.exe" "\${WEBVIEW2BOOTSTRAPPERPATH}"
      !endif
  ; Copy main executable
  File "\${MAINBINARYSRCPATH}"
  !insertmacro SetLnkAppUserModelId "$SMPROGRAMS\\\${PRODUCTNAME}.lnk"
  ; Copy resources
    File /a "/oname=LICENSE" "C:\\repo\\LICENSE"
    File /a "/oname=THIRD_PARTY_NOTICES.md" "C:\\repo\\THIRD_PARTY_NOTICES.md"
  ; Copy external binaries
${sidecar ? '    File /a "/oname=bytebite-code-launcher.exe" "C:\\\\repo\\\\launcher.exe"\n' : ''}`

const expected = {
  productName: 'ByteBite Code',
  mainBinaryName: 'ByteBite Code',
  identifier: 'dev.bytebite.code',
  version: '0.2.20',
  installedFiles: ['LICENSE', 'THIRD_PARTY_NOTICES.md']
}
const failures = (checks) => checks.filter((entry) => !entry.passed).map((entry) => entry.name)

test('a per-user installer of the app, its license and notices passes', () => {
  const read = readInstallerScript(script())
  assert.equal(read.defines.MAINBINARYSRCPATH, 'C:\\repo\\target\\release\\ByteBite Code.exe')
  assert.deepEqual(failures(installerScriptChecks(read, expected)), [])
})

test('a file beyond the allowlist, a machine-wide install or another version fails by name', () => {
  assert.deepEqual(failures(installerScriptChecks(readInstallerScript(script({ sidecar: true })), expected)), [
    'installed files match the allowlist'
  ])
  assert.deepEqual(
    failures(installerScriptChecks(readInstallerScript(script({ installMode: 'perMachine' })), expected)),
    ['per-user install']
  )
  assert.deepEqual(failures(installerScriptChecks(readInstallerScript(script()), { ...expected, version: '0.2.21' })), [
    'installer version'
  ])
})

test('an unlisted file directive or missing Start menu identity fails the contract', () => {
  const extra = script() + '\nFile "test-hook.exe"\n'
  assert.deepEqual(failures(installerScriptChecks(readInstallerScript(extra), expected)), [
    'installed files match the allowlist'
  ])
  const noIdentity = script().replace('SetLnkAppUserModelId', 'OtherMacro')
  assert.deepEqual(failures(installerScriptChecks(readInstallerScript(noIdentity), expected)), [
    'Start menu shortcut carries the app identity'
  ])
})

test('a script that installs nothing does not pass as an empty allowlist', () => {
  assert.deepEqual(failures(installerScriptChecks(readInstallerScript(''), expected)).slice(0, 4), [
    'installer installs the main executable',
    'main executable name',
    'installer contains LICENSE',
    'installer contains THIRD_PARTY_NOTICES.md'
  ])
})

test('versions, the installer name and SHA256SUMS', () => {
  assert.equal(
    cargoWorkspaceVersion(
      '[workspace]\nmembers = []\n\n[workspace.package]\nversion = "0.2.20"\n\n[package]\nversion = "9.9.9"\n'
    ),
    '0.2.20'
  )
  assert.equal(sameFileVersion([0, 2, 20], '0.2.20'), true)
  assert.equal(sameFileVersion([0, 2, 21], '0.2.21-beta.3'), true)
  assert.equal(sameFileVersion([0, 2, 21], '0.2.21-beta.0'), false)
  assert.equal(sameFileVersion([0, 2, 21], '0.2.21-alpha.1'), false)
  assert.equal(sameFileVersion([0, 2, 2], '0.2.20'), false)
  assert.equal(sameFileVersion(undefined, '0.2.20'), false)
  assert.equal(installerName('ByteBite Code', '0.2.20'), 'ByteBite Code_0.2.20_x64-setup.exe')
  assert.equal(installerName('ByteBite Code', '0.2.21-beta.3'), 'ByteBite Code_0.2.21-beta.3_x64-setup.exe')
  assert.equal(sha256Sums([{ sha256: 'ab', name: 'a b.exe' }]), 'ab  a b.exe\n')
})

test('the Windows window keeps what the shared one sets, except the macOS title bar', () => {
  const mainWindow = (file) =>
    JSON.parse(readFileSync(new URL(`../../apps/desktop/src-tauri/${file}`, import.meta.url), 'utf8')).app.windows[0]
  const shared = mainWindow('tauri.conf.json')
  for (const macOnly of ['titleBarStyle', 'hiddenTitle', 'trafficLightPosition']) delete shared[macOnly]
  // Tauri replaces the shared `windows` array with the platform's; it does not merge the two.
  assert.partialDeepStrictEqual(mainWindow('tauri.windows.conf.json'), shared)
})
