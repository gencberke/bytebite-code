import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import {
  IDENTITY,
  archPackageName,
  assertExecutableBuffer,
  assertNoAcceptanceFeatures,
  assertNativeMainBinaryPath,
  assertNativePageBinaryPath,
  cargoPackageVersion,
  debPackageName,
  desktopEntryChecks,
  entitlementsChecks,
  invalidArchModes,
  linuxAllowedPaths,
  linuxDependsForLibraries,
  macAppArchiveName,
  nativePackageOptions,
  renderDebianControl,
  renderInfoPlist,
  renderNsisScript,
  renderPkgInfo,
  validateNsisScript,
  validatePkgInfo,
  windowsInstallerName,
  windowsMainBinaryName
} from '../../scripts/native-package.mjs'

const template = (name) => readFileSync(new URL(`../../packaging/native/${name}`, import.meta.url), 'utf8')
const failures = (checks) => checks.filter((entry) => !entry.passed).map((entry) => entry.name)

const nsisValues = {
  version: '0.4.1-beta.1',
  displayName: IDENTITY.displayName,
  mainBinaryName: windowsMainBinaryName(),
  identifier: IDENTITY.identifier,
  outfile: 'C:/out/ByteBite-Code-Native-Test-0.4.1-beta.1_x64-setup.exe',
  mainBinary: 'C:/stage/bytebite-code-native.exe',
  license: 'C:/stage/LICENSE',
  notices: 'C:/stage/THIRD_PARTY_NOTICES.md',
  icon: 'C:/repo/apps/desktop/src-tauri/icons/icon.ico'
}

const nsisExpected = {
  version: nsisValues.version,
  displayName: IDENTITY.displayName,
  identifier: IDENTITY.identifier,
  mainBinaryName: windowsMainBinaryName(),
  installedFiles: ['LICENSE', 'THIRD_PARTY_NOTICES.md'],
  outfile: nsisValues.outfile
}

test('the native test package has its own identity, names and archive formats', () => {
  assert.equal(IDENTITY.identifier, 'dev.bytebite.code.native')
  assert.equal(IDENTITY.displayName, 'ByteBite Code Native')
  assert.equal(IDENTITY.packageName, 'bytebite-code-native-test')
  assert.equal(IDENTITY.pageHelperName, 'bytebite-code-native-page')
  assert.equal(windowsMainBinaryName(), 'bytebite-code-native.exe')
  assert.notEqual(IDENTITY.packageName, 'bytebite-code')
  assert.equal(macAppArchiveName('0.4.1-beta.1'), 'ByteBite-Code-Native-Test-0.4.1-beta.1-macos-arm64.app.tar.gz')
  assert.equal(windowsInstallerName('0.4.1-beta.1'), 'ByteBite-Code-Native-Test-0.4.1-beta.1_x64-setup.exe')
  assert.equal(debPackageName('0.4.1-beta.1'), 'bytebite-code-native-test_0.4.1~beta.1_amd64.deb')
  assert.equal(archPackageName('0.4.1-beta.1'), 'bytebite-code-native-test-0.4.1beta1-1-x86_64.pkg.tar.zst')
})

test('the native version comes from apps/native/Cargo.toml or the workspace', () => {
  const literal = '[package]\nname = "bytebite-code-native"\nversion = "0.4.1-beta.1"\n'
  assert.equal(cargoPackageVersion(literal, ''), '0.4.1-beta.1')
  const workspace =
    '[workspace]\nmembers = []\n\n[workspace.package]\nversion = "0.5.0"\n\n[package]\nversion = "9.9.9"\n'
  assert.equal(cargoPackageVersion('[package]\nname = "x"\nversion.workspace = true\n', workspace), '0.5.0')
  assert.equal(cargoPackageVersion('[package]\nname = "x"\nversion = { workspace = true }\n', workspace), '0.5.0')
  assert.throws(() => cargoPackageVersion('[package]\nname = "x"\n', ''), /version/)
  assert.throws(
    () => cargoPackageVersion('[package]\nname = "x"\nversion.workspace = true\n', '[workspace]\n'),
    /version/
  )
})

test('Info.plist carries the test identity, version and no update feed', () => {
  const plist = renderInfoPlist(template('Info.plist'), { version: '0.4.1-beta.1' })
  assert.doesNotMatch(plist, /@[A-Z_]+@/)
  assert.match(plist, /<string>dev\.bytebite\.code\.native<\/string>/)
  assert.match(plist, /<key>CFBundleDisplayName<\/key>\s*<string>ByteBite Code Native<\/string>/)
  assert.match(plist, /<key>CFBundleShortVersionString<\/key>\s*<string>0\.4\.1-beta\.1<\/string>/)
  assert.match(plist, /<key>ByteBiteChannel<\/key>\s*<string>test<\/string>/)
  assert.match(plist, /<key>ByteBiteAutoUpdate<\/key>\s*<false\/>/)
  assert.doesNotMatch(plist, /SUFeedURL|Sparkle|SUScheduledCheckInterval/)
})

test('the generated NSIS script is a non-admin, isolated, bootstrap-free test installer', () => {
  const script = renderNsisScript(template('windows.nsi'), nsisValues)
  const read = validateNsisScript(script, nsisExpected)
  assert.deepEqual(failures(read), [])
  assert.match(script, /RequestExecutionLevel user/)
  assert.match(script, /!define INSTALLDIR "\$LOCALAPPDATA\\ByteBite Code Native"/)
  assert.doesNotMatch(script, /WebView2|MicrosoftEdgeWebView|downloadBootstrapper|embedBootstrapper/i)
  assert.doesNotMatch(script, /bytebite-code-launcher|bytebite-code-native-page/i)
  assert.match(script, /"AutoUpdate" 0/)
  assert.match(script, /!define MAINBINARYNAME "bytebite-code-native\.exe"/)
  assert.match(script, /\$INSTDIR\\\$\{MAINBINARYNAME\}/)
})

test('NSIS contract failures name the broken promise', () => {
  const script = renderNsisScript(template('windows.nsi'), nsisValues)
  const behind = (mutated) => failures(validateNsisScript(mutated, nsisExpected))
  assert.deepEqual(behind(script.replace('RequestExecutionLevel user', 'RequestExecutionLevel admin')), [
    'non-admin execution level'
  ])
  assert.deepEqual(
    behind(
      script.replace(
        'Section "ByteBite Code Native (required)"',
        'Section "ByteBite Code Native (required)"\n  File "/oname=$TEMP\\\\MicrosoftEdgeWebView2Setup.exe" "x"'
      )
    ),
    ['installed files match the allowlist', 'no browser runtime bootstrap']
  )
  assert.ok(
    behind(
      script.replace(
        '!define INSTALLDIR "$LOCALAPPDATA\\ByteBite Code Native"',
        '!define INSTALLDIR "$LOCALAPPDATA\\ByteBite Code"'
      )
    ).includes('isolated install directory')
  )
  assert.ok(
    behind(
      script.replace('!define BUNDLEID "dev.bytebite.code.native"', '!define BUNDLEID "dev.bytebite.code"')
    ).includes('bundle identifier')
  )
  assert.ok(
    behind(script.replace('!define VERSION "0.4.1-beta.1"', '!define VERSION "0.4.2"')).includes('installer version')
  )
  assert.ok(behind(script.replace('!define CHANNEL "test"', '!define CHANNEL "stable"')).includes('channel is test'))
  assert.ok(
    behind(
      script.replace('!define PRODUCTNAME "ByteBite Code Native"', '!define PRODUCTNAME "ByteBite Code"')
    ).includes('product name')
  )
  assert.ok(behind(script.replace('"AutoUpdate" 0', '"AutoUpdate" 1')).includes('automatic updates are disabled'))
  assert.ok(behind(`${script}\nFile "C:/stage/extra.exe"\n`).includes('installed files match the allowlist'))
  assert.ok(
    behind(script.replace('$INSTDIR\\ByteBite Code.exe', '$INSTDIR\\Other.exe')).includes(
      'production install is not replaced'
    )
  )
})

test('the prebuilt input guard refuses production executables and the launcher', () => {
  assert.equal(
    assertNativeMainBinaryPath('/repo/target/release/bytebite-code-native'),
    '/repo/target/release/bytebite-code-native'
  )
  for (const name of [
    'bytebite-code',
    'ByteBite Code',
    'ByteBite Code.exe',
    'bytebite-code-desktop.exe',
    'bytebite-code-launcher'
  ])
    assert.throws(() => assertNativeMainBinaryPath(`/repo/${name}`), /Refusing to package/)
})

test('packaging rejects acceptance hosts and drivers even across binary read boundaries', async () => {
  await assertNoAcceptanceFeatures([Buffer.from('\0dev.bytebite.code.native\0BYTEBITE_CODE_NATIVE_FIRST\0')])
  for (const marker of [
    'BYTEBITE_CODE_NATIVE_DEBUG_DRIVER_V1',
    'BYTEBITE_CODE_NATIVE_RELEASE_DRIVER_V1',
    'Set BYTEBITE_CODE_DATA_DIR to an isolated acceptance store.'
  ]) {
    const bytes = Buffer.from(`\0\xff${marker}\0`, 'latin1')
    await assert.rejects(
      assertNoAcceptanceFeatures([bytes.subarray(0, 7), bytes.subarray(7, 15), bytes.subarray(15)]),
      /acceptance or driver build/
    )
  }
})

test('the Linux page helper guard refuses main, launcher and production executables', () => {
  assert.equal(
    assertNativePageBinaryPath('/repo/target/release/bytebite-code-native-page'),
    '/repo/target/release/bytebite-code-native-page'
  )
  for (const name of [
    'bytebite-code-native',
    'bytebite-code-native.exe',
    'bytebite-code-launcher',
    'bytebite-code',
    'ByteBite Code.exe'
  ])
    assert.throws(() => assertNativePageBinaryPath(`/repo/${name}`), /Refusing to package/)
})

test('Linux packages require the private page helper without touching user paths', () => {
  for (const kind of ['deb', 'arch']) {
    const paths = linuxAllowedPaths(kind)
    assert.ok(paths.includes('usr/lib/bytebite-code-native/bytebite-code-native-page'))
    assert.ok(paths.includes('usr/lib/bytebite-code-native/bytebite-code-native'))
    assert.ok(paths.includes('usr/lib/bytebite-code-native/bytebite-code-launcher'))
    assert.ok(!paths.includes('usr/bin/bytebite-code-native-page'))
    assert.ok(!paths.includes('usr/bin/bytebite-code-launcher'))
    assert.ok(paths.every((path) => path.startsWith('usr/')))
  }
  assert.notDeepEqual(linuxAllowedPaths('deb'), linuxAllowedPaths('arch'))
})

test('Arch requires ordinary package metadata, executable helpers and a launcher link', () => {
  const entry = (mode, path) => `${mode} 0/0 123 2026-12-28 10:20 ${path}`
  const metadata = entry('-rw-r--r--', '.PKGINFO')
  const commands = [
    entry('drwxr-xr-x', 'usr/'),
    entry('lrwxrwxrwx', 'usr/bin/bytebite-code-native -> ../lib/bytebite-code-native/bytebite-code-native'),
    entry('-rwxr-xr-x', 'usr/lib/bytebite-code-native/bytebite-code-native-page')
  ]
  assert.deepEqual(invalidArchModes([metadata, ...commands]), [])
  const bad = [
    entry('drwxr-xr-x', '.PKGINFO'),
    entry('-rwxr-xr-x', './.PKGINFO'),
    entry('-rw-r--r--', 'usr/lib/bytebite-code-native/bytebite-code-native-page')
  ]
  assert.deepEqual(invalidArchModes([...commands, ...bad]), bad)
})

test('Linux packages declare bwrap, Xvfb, WebKitGTK 4.1 and GPUI runtime dependencies', () => {
  const deb = linuxDependsForLibraries([], 'deb').depends
  for (const dependency of [
    'bubblewrap',
    'xvfb',
    'libwebkit2gtk-4.1-0',
    'libgtk-3-0t64 | libgtk-3-0',
    'libwayland-client0',
    'libxkbcommon0',
    'libvulkan1',
    'libx11-6',
    'libfontconfig1',
    'libfreetype6'
  ])
    assert.ok(deb.includes(dependency), dependency)
  const arch = linuxDependsForLibraries([], 'arch').depends
  for (const dependency of [
    'bubblewrap',
    'xorg-server-xvfb',
    'webkit2gtk-4.1',
    'gtk3',
    'wayland',
    'libxkbcommon',
    'vulkan-icd-loader',
    'libx11',
    'fontconfig',
    'freetype2'
  ])
    assert.ok(arch.includes(dependency), dependency)
  const webkit = linuxDependsForLibraries(
    ['libwebkit2gtk-4.1.so.0', 'libgtk-3.so.0', 'libsoup-3.0.so.0', 'libjavascriptcoregtk-4.1.so.0'],
    'deb'
  )
  assert.deepEqual(webkit.unknown, [])
  assert.ok(webkit.depends.includes('libwebkit2gtk-4.1-0'))
  assert.ok(webkit.depends.includes('libsoup-3.0-0'))
  const webkitArch = linuxDependsForLibraries(
    ['libwebkit2gtk-4.1.so.0', 'libgtk-3.so.0', 'libsoup-3.0.so.0', 'libjavascriptcoregtk-4.1.so.0'],
    'arch'
  )
  assert.deepEqual(webkitArch.unknown, [])
  assert.ok(webkitArch.depends.includes('webkit2gtk-4.1'))
  assert.ok(webkitArch.depends.includes('gtk3'))
})

test('mac entitlements stay minimal and grant no sandbox, JIT, network or automation access', () => {
  const text = template('entitlements.plist')
  assert.deepEqual(failures(entitlementsChecks(text)), [])
  assert.doesNotMatch(text, /com\.apple\.security\./)
  assert.match(text, /<dict\s*\/>/)
  const withGrant = text.replace('<dict/>', `<dict>\n\t<key>com.apple.security.app-sandbox</key>\n\t<true/>\n</dict>`)
  assert.ok(failures(entitlementsChecks(withGrant)).includes('macOS entitlements grant nothing'))
})

test('Windows options reject a launcher and non-Windows options reject --makensis', () => {
  assert.equal(nativePackageOptions([], 'linux').format, 'all')
  assert.equal(nativePackageOptions(['--format', 'arch'], 'linux').format, 'arch')
  assert.throws(() => nativePackageOptions(['--format', 'rpm'], 'linux'), /format/)
  assert.throws(() => nativePackageOptions(['--format', 'deb'], 'darwin'), /Linux/)
  assert.throws(() => nativePackageOptions(['--built', 'x', '--built-launcher', 'y'], 'win32'), /launcher/)
  assert.throws(() => nativePackageOptions(['--built-launcher', 'y'], 'linux'), /requires --built/)
  assert.equal(nativePackageOptions(['--built', 'x', '--built-page', 'p'], 'linux').builtPage, 'p')
  assert.throws(() => nativePackageOptions(['--built-page', 'p'], 'linux'), /requires --built/)
  assert.throws(() => nativePackageOptions(['--built', 'x', '--built-page', 'p'], 'darwin'), /Linux/)
  assert.throws(() => nativePackageOptions(['--makensis', 'x'], 'darwin'), /Windows/)
  assert.throws(() => nativePackageOptions(['--unexpected'], 'linux'))
  assert.equal(nativePackageOptions(['--help'], 'linux').help, true)
})

test('the Linux desktop entry names the native test app and channel', () => {
  const text = template('bytebite-code-native.desktop')
  assert.deepEqual(failures(desktopEntryChecks(text)), [])
  assert.match(text, /^Name=ByteBite Code Native$/m)
  assert.match(text, /^Exec=\/usr\/bin\/bytebite-code-native$/m)
  assert.match(text, /^X-ByteBite-Channel=test$/m)
  assert.ok(
    failures(
      desktopEntryChecks(text.replace('Exec=/usr/bin/bytebite-code-native', 'Exec=/usr/bin/bytebite-code'))
    ).includes('desktop executable')
  )
})

test('Debian and Arch metadata describe distinct test packages without replacement or updates', () => {
  const control = renderDebianControl(template('control'), {
    packageName: IDENTITY.packageName,
    version: '0.4.1~beta.1',
    installedSize: 42,
    depends: ['libc6 (>= 2.39)', 'libssl3t64 | libssl3']
  })
  assert.match(control, /^Package: bytebite-code-native-test$/m)
  assert.match(control, /^Version: 0\.4\.1~beta\.1$/m)
  assert.match(control, /^Architecture: amd64$/m)
  assert.match(control, /^Depends: libc6 \(>= 2\.39\), libssl3t64 \| libssl3$/m)
  assert.match(control, /^Description: Test build/m)
  assert.match(control, /no automatic updates|does not perform automatic updates/i)
  assert.doesNotMatch(control, /^(Replaces|Conflicts):/m)

  const pkgInfo = renderPkgInfo(template('PKGINFO'), {
    packageName: IDENTITY.packageName,
    pkgver: '0.4.1beta1-1',
    builddate: 1700000000,
    size: 42,
    depends: ['glibc>=2.39', 'openssl']
  })
  const read = validatePkgInfo(pkgInfo, { packageName: IDENTITY.packageName, version: '0.4.1-beta.1' })
  assert.deepEqual(failures(read), [])
  assert.match(pkgInfo, /^pkgname = bytebite-code-native-test$/m)
  assert.match(pkgInfo, /^pkgver = 0\.4\.1beta1-1$/m)
  assert.match(pkgInfo, /^arch = x86_64$/m)
  assert.match(pkgInfo, /^license = MIT$/m)
  assert.match(pkgInfo, /^depend = glibc>=2\.39$/m)
  assert.match(pkgInfo, /^depend = openssl$/m)
  assert.ok(
    failures(
      validatePkgInfo(pkgInfo.replace('bytebite-code-native-test', 'bytebite-code'), {
        packageName: IDENTITY.packageName,
        version: '0.4.1-beta.1'
      })
    ).includes('Arch package name')
  )
})

test('Linux dependency mapping keeps the curated list and reports unknown libraries', () => {
  const deb = linuxDependsForLibraries(
    ['libc.so.6', 'libm.so.6', 'libssl.so.3', 'libxcb-cursor.so.0', 'libmystery.so.1'],
    'deb'
  )
  assert.ok(deb.depends.includes('libc6 (>= 2.39)'))
  assert.ok(deb.depends.includes('libssl3t64 | libssl3'))
  assert.ok(deb.depends.includes('libxcb-cursor0'))
  assert.deepEqual(deb.unknown, ['libmystery.so.1'])
  const arch = linuxDependsForLibraries(['libssl.so.3', 'libxcb-cursor.so.0', 'libmystery.so.1'], 'arch')
  assert.ok(arch.depends.includes('openssl'))
  assert.ok(arch.depends.includes('xcb-util-cursor'))
  assert.ok(arch.depends.includes('glibc>=2.39'))
  assert.deepEqual(arch.unknown, ['libmystery.so.1'])
})

test('executable guards reject wrong containers and architectures', () => {
  const macho = Buffer.alloc(32)
  macho.writeUInt32LE(0xfeedfacf, 0)
  macho.writeUInt32LE(0x0100000c, 4)
  assert.doesNotThrow(() => assertExecutableBuffer(macho, 'darwin'))
  const x64Mach = Buffer.from(macho)
  x64Mach.writeUInt32LE(0x01000007, 4)
  assert.throws(() => assertExecutableBuffer(x64Mach, 'darwin'), /arm64 Mach-O/)

  const pe = Buffer.alloc(0x100)
  pe[0] = 0x4d
  pe[1] = 0x5a
  pe.writeUInt32LE(0x80, 0x3c)
  pe.write('PE\0\0', 0x80, 'latin1')
  pe.writeUInt16LE(0x8664, 0x84)
  assert.doesNotThrow(() => assertExecutableBuffer(pe, 'win32'))
  const armPe = Buffer.from(pe)
  armPe.writeUInt16LE(0xaa64, 0x84)
  assert.throws(() => assertExecutableBuffer(armPe, 'win32'), /x86_64 PE/)

  const elf = Buffer.alloc(64)
  elf.write('\x7fELF', 0, 'latin1')
  elf[4] = 2
  elf[5] = 1
  elf.writeUInt16LE(62, 18)
  assert.doesNotThrow(() => assertExecutableBuffer(elf, 'linux'))
  const armElf = Buffer.from(elf)
  armElf.writeUInt16LE(183, 18)
  assert.throws(() => assertExecutableBuffer(armElf, 'linux'), /x86_64 ELF/)
  assert.throws(() => assertExecutableBuffer(Buffer.alloc(4), 'linux'), /x86_64 ELF/)
})
