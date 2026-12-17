// What the Windows installer must be, judged from the NSIS script Tauri compiles into it. The
// script is the installer's own file list: every file it installs is a `File` line there.
// scripts/windows-package.mjs builds the installer and feeds these checks.

/** The defines and installed files of a generated `installer.nsi`. */
export function readInstallerScript(text) {
  const defines = Object.fromEntries(
    [...text.matchAll(/^\s*!define\s+([A-Z0-9_]+)\s+"([^"]*)"/gm)].map((match) => [match[1], match[2]])
  )
  // Resources and external binaries are installed under the name after /oname=; the main
  // executable keeps its own name. The WebView2 lines copy to $TEMP without /a and are not installed.
  const installed = [...text.matchAll(/^\s*File\s+\/a\s+"\/oname=([^"]+)"\s+"([^"]+)"/gm)].map((match) => ({
    target: match[1].replaceAll('\\\\', '\\'),
    source: match[2]
  }))
  const mainBinary = /^\s*File\s+"\$\{MAINBINARYSRCPATH\}"/m.test(text)
  // Reject extra File directives even when they use a different NSIS spelling.
  const files = text.match(/^\s*File\s+.+$/gim) ?? []
  const webview = files.filter((line) =>
    /^\s*File "\/oname=\$TEMP\\MicrosoftEdgeWebView2(?:Setup|RuntimeInstaller)\.exe" "\$\{WEBVIEW2(?:BOOTSTRAPPER|INSTALLER)PATH\}"\s*$/i.test(
      line
    )
  )
  const unexpectedFiles = files.length - installed.length - Number(mainBinary) - webview.length
  const startMenuIdentity = /^\s*!insertmacro SetLnkAppUserModelId "\$SMPROGRAMS\\\$\{PRODUCTNAME\}\.lnk"\s*$/m.test(
    text
  )
  return { defines, installed, mainBinary, unexpectedFiles, startMenuIdentity }
}

/**
 * The checks on an installer script against what the package promises: one product, one
 * version, x64, a per-user install that fetches WebView2 with the bootstrapper, and nothing
 * installed beyond the app, its license and its notices.
 */
export function installerScriptChecks(script, expected) {
  const checks = []
  const check = (name, passed, detail) => checks.push({ name, passed: Boolean(passed), detail })
  const define = (name) => script.defines[name]

  check('installer installs the main executable', script.mainBinary, define('MAINBINARYSRCPATH'))
  check('main executable name', define('MAINBINARYNAME') === expected.mainBinaryName, define('MAINBINARYNAME'))
  const targets = script.installed.map((file) => file.target)
  const unexpected = targets.filter((target) => !expected.installedFiles.includes(target))
  check('installed files match the allowlist', unexpected.length === 0 && script.unexpectedFiles === 0, {
    targets,
    unexpectedFiles: script.unexpectedFiles
  })
  for (const required of expected.installedFiles) check(`installer contains ${required}`, targets.includes(required))
  check('Start menu shortcut carries the app identity', script.startMenuIdentity)
  check('product name', define('PRODUCTNAME') === expected.productName, define('PRODUCTNAME'))
  check('bundle identifier', define('BUNDLEID') === expected.identifier, define('BUNDLEID'))
  check('installer version', define('VERSION') === expected.version, define('VERSION'))
  check('architecture is x64', define('ARCH') === 'x64', define('ARCH'))
  check('per-user install', define('INSTALLMODE') === 'currentUser', define('INSTALLMODE'))
  check(
    'WebView2 comes from the bootstrapper',
    define('INSTALLWEBVIEW2MODE') === 'downloadBootstrapper',
    define('INSTALLWEBVIEW2MODE')
  )
  return checks
}

/** Every version the release keeps in step, compared with the Tauri one. */
export function versionChecks({ tauri, cargo, desktop }) {
  return [
    { name: 'Cargo.toml version matches tauri.conf.json', passed: cargo === tauri, detail: cargo },
    { name: 'desktop package.json version matches tauri.conf.json', passed: desktop === tauri, detail: desktop }
  ]
}

/** The workspace version from the root Cargo.toml. */
export function cargoWorkspaceVersion(text) {
  const section = /^\[workspace\.package\]\s*$([\s\S]*?)(?=^\[|(?![\s\S]))/m.exec(text)?.[1] ?? ''
  return /^version\s*=\s*"([^"]+)"/m.exec(section)?.[1]
}

/** Whether a Windows file version (major, minor, build) states `version`. */
export function sameFileVersion(parts, version) {
  const wanted = /^(\d+)\.(\d+)\.(\d+)(?:-beta\.[1-9]\d*)?$/.exec(version)
  return Boolean(
    wanted && parts?.length === 3 && parts.every((part, index) => Number(part) === Number(wanted[index + 1]))
  )
}

/** The file name Tauri gives the NSIS installer. */
export const installerName = (productName, version) => `${productName}_${version}_x64-setup.exe`

/** `SHA256SUMS` text as `sha256sum` writes it: hash, two spaces, file name. */
export function sha256Sums(entries) {
  return entries.map(({ sha256, name }) => `${sha256}  ${name}\n`).join('')
}
