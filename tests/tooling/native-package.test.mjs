import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'
import {
  IDENTITY,
  archPackageName,
  assertExecutableBuffer,
  assertNativeMainBinaryPath,
  assertNativePageBinaryPath,
  cargoExecutable,
  cargoPackageVersion,
  debPackageName,
  desktopEntryChecks,
  entitlementsChecks,
  inspectExecutableBytes,
  invalidArchModes,
  linuxAllowedPaths,
  linuxDependsForLibraries,
  macAppArchiveName,
  nativeCargoBuild,
  nativeInput,
  nativePackageOptions,
  packageSource,
  renderDebianControl,
  renderInfoPlist,
  renderNsisScript,
  renderPkgInfo,
  stageNativeInput,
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
  mainBinary: nsisValues.mainBinary,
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

test('NSIS keeps dollar signs in a user-selected build path literal', () => {
  const values = {
    ...nsisValues,
    mainBinary: 'C:/scratch/$PROFILE/$R1/bytebite-code-native.exe',
    outfile: 'C:/out/$LOCALAPPDATA/setup.exe'
  }
  const script = renderNsisScript(template('windows.nsi'), values)
  assert.ok(script.includes('File "C:/scratch/$$PROFILE/$$R1/bytebite-code-native.exe"'))
  assert.ok(script.includes('OutFile "C:/out/$$LOCALAPPDATA/setup.exe"'))
  assert.deepEqual(failures(validateNsisScript(script, { ...nsisExpected, ...values })), [])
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
  const other = 'C:/old/bytebite-code-native.exe'
  assert.ok(behind(script.replace(nsisValues.mainBinary, other)).includes('installer installs the staged executable'))
  assert.ok(behind(`${script}\nFile "${other}"\n`).includes('installed files match the allowlist'))
  assert.ok(
    behind(script.replace('$INSTDIR\\ByteBite Code.exe', '$INSTDIR\\Other.exe')).includes(
      'production install is not replaced'
    )
  )
})

test('the prebuilt input guard refuses production executables and helpers', () => {
  assert.equal(
    assertNativeMainBinaryPath('/repo/target/release/bytebite-code-native'),
    '/repo/target/release/bytebite-code-native'
  )
  for (const name of [
    'bytebite-code',
    'ByteBite Code',
    'ByteBite Code.exe',
    'bytebite-code-desktop.exe',
    'bytebite-code-launcher',
    'bytebite-code-native-page'
  ])
    assert.throws(() => assertNativeMainBinaryPath(`/repo/${name}`), /Refusing to package/)
})

const version = '0.4.1-beta.1'
const identity = (name, release = version) => Buffer.from(`BYTEBITE_CODE_EXECUTABLE_V1:${name}:${release}\0`)

test('packaging requires exactly one role and an exact version across binary read boundaries', async () => {
  for (const name of [IDENTITY.binaryName, IDENTITY.launcherName, IDENTITY.pageHelperName]) {
    const bytes = Buffer.concat([Buffer.from('\0dev.bytebite.code.native\0'), identity(name)])
    const chunks = Array.from(bytes, (byte) => Buffer.from([byte]))
    assert.deepEqual(await inspectExecutableBytes(chunks, name, version), {
      bytes: bytes.length,
      sha256: createHash('sha256').update(bytes).digest('hex')
    })
    for (const wrong of [
      Buffer.from('ByteBite Code\0dev.bytebite.code\0'),
      identity(name, `${version}0`),
      identity(name).subarray(0, -1),
      Buffer.concat([identity(name), identity(IDENTITY.launcherName)])
    ])
      await assert.rejects(inspectExecutableBytes([wrong], name, version), /executable identity/)
  }
})

test('packaging rejects acceptance hosts and drivers even across binary read boundaries', async () => {
  for (const marker of [
    'BYTEBITE_CODE_NATIVE_DEBUG_DRIVER_V1',
    'BYTEBITE_CODE_NATIVE_RELEASE_DRIVER_V1',
    'Set BYTEBITE_CODE_DATA_DIR to an isolated acceptance store.'
  ]) {
    const bytes = Buffer.from(`\0\xff${marker}\0`, 'latin1')
    const chunks = [identity(IDENTITY.binaryName), bytes.subarray(0, 7), bytes.subarray(7, 15), bytes.subarray(15)]
    await assert.rejects(inspectExecutableBytes(chunks, IDENTITY.binaryName, version), /acceptance or driver build/)
  }
})

// ELF64 with a file-backed entry point and interpreter but no section table.
function linuxExecutable(type = 3, interpreter = '/lib64/ld-linux-x86-64.so.2') {
  const elf = Buffer.alloc(256)
  elf.write('\x7fELF\x02\x01\x01', 0, 'latin1')
  elf.writeUInt16LE(type, 16)
  elf.writeUInt16LE(62, 18)
  elf.writeUInt32LE(1, 20)
  elf.writeBigUInt64LE(0x4000f0n, 24)
  elf.writeBigUInt64LE(64n, 32)
  elf.writeUInt16LE(64, 52)
  elf.writeUInt16LE(56, 54)
  elf.writeUInt16LE(2, 56)
  // PT_INTERP
  elf.writeUInt32LE(3, 64)
  elf.writeBigUInt64LE(176n, 72)
  elf.writeBigUInt64LE(BigInt(elf.write(`${interpreter}\0`, 176)), 96)
  // PT_LOAD with PF_R | PF_X
  elf.writeUInt32LE(1, 120)
  elf.writeUInt32LE(5, 124)
  elf.writeBigUInt64LE(0x400000n, 136)
  elf.writeBigUInt64LE(256n, 152)
  elf.writeBigUInt64LE(256n, 160)
  return elf
}

test('renamed helpers and replacements after input validation cannot pass staging', async (t) => {
  const directory = mkdtempSync(join(tmpdir(), 'native-input-'))
  t.after(() => rmSync(directory, { recursive: true, force: true }))
  const path = join(directory, IDENTITY.binaryName)
  const target = join(directory, 'staged', IDENTITY.binaryName)
  const elf = linuxExecutable()
  for (const invalid of [linuxExecutable(0), linuxExecutable(3, '/lib/ld-musl-x86_64.so.1')]) {
    writeFileSync(path, Buffer.concat([invalid, identity(IDENTITY.binaryName)]), { mode: 0o755 })
    await assert.rejects(nativeInput(path, 'linux', IDENTITY.binaryName, version), /x86_64 ELF/)
  }
  const roles = [IDENTITY.binaryName, IDENTITY.launcherName, IDENTITY.pageHelperName]
  for (const name of roles) {
    const bytes = Buffer.concat([elf, identity(name)])
    writeFileSync(path, bytes, { mode: 0o755 })
    const input = await nativeInput(path, 'linux', name, version)
    assert.deepEqual(input, { path, bytes: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex') })
    for (const other of roles.filter((role) => role !== name))
      await assert.rejects(nativeInput(path, 'linux', other, version), /executable identity/)
    await stageNativeInput(input, target)
    assert.deepEqual(readFileSync(target), bytes)
    bytes[45] = 1
    writeFileSync(path, bytes)
    await assert.rejects(stageNativeInput(input, target), /Staged executable differs/)
  }
})

test('each Cargo role pins its target and rejects a same-name output from another directory', () => {
  const artifact = (name, executable) =>
    JSON.stringify({ reason: 'compiler-artifact', target: { name, kind: ['bin'] }, executable })
  const { binaryName, launcherName, pageHelperName } = IDENTITY
  for (const [platform, triple, names] of [
    ['darwin', 'aarch64-apple-darwin', [binaryName, launcherName]],
    ['win32', 'x86_64-pc-windows-msvc', [binaryName]],
    ['linux', 'x86_64-unknown-linux-gnu', [binaryName, launcherName, pageHelperName]]
  ]) {
    for (const name of names) {
      const build = nativeCargoBuild(name, ['-p', name], platform)
      const option = (key) => build.args[build.args.indexOf(key) + 1]
      assert.equal(option('--target'), triple)
      assert.equal(option('--bin'), name)
      assert.equal(option('--profile'), 'native-release')
      assert.ok(!build.args.includes('--release'))
      const filename = platform === 'win32' ? `${name}.exe` : name
      const path = join(option('--target-dir'), triple, 'native-release', filename)
      const matched = artifact(name, path)
      const other = artifact('another-binary', path)
      assert.equal(cargoExecutable(`${other}\n${matched}\n`, build), path)
      assert.throws(() => cargoExecutable(other, build), /exactly one executable/)
      assert.throws(() => cargoExecutable(`${matched}\n${matched}`, build), /exactly one executable/)
      for (const directory of [
        'native-release',
        `${triple}/release`,
        'x86_64-unknown-linux-musl/release',
        `${triple}/debug`
      ]) {
        const wrong = artifact(name, join(option('--target-dir'), directory, filename))
        assert.throws(() => cargoExecutable(wrong, build), /Unexpected Cargo output/)
      }
    }
  }
})

test('the packaging checkout cannot establish prebuilt provenance or change during a build', () => {
  const tree = { commit: 'abc', uncommittedSha256: 'first' }
  assert.deepEqual(packageSource('built', tree, tree), { packagingSource: tree, source: null })
  assert.equal(packageSource('cargo', tree, tree).source, tree)
  for (const mode of ['built', 'cargo']) {
    assert.throws(() => packageSource(mode, tree, { ...tree, commit: 'def' }), /Source changed/)
    assert.throws(() => packageSource(mode, tree, { ...tree, uncommittedSha256: 'second' }), /Source changed/)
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

test('prebuilt helpers default to the main executable directory unless explicitly supplied', () => {
  const directory = join('private', 'retained-build')
  const main = join(directory, IDENTITY.binaryName)
  const linux = nativePackageOptions(['--built', main], 'linux')
  assert.equal(linux.builtLauncher, join(directory, IDENTITY.launcherName))
  assert.equal(linux.builtPage, join(directory, IDENTITY.pageHelperName))
  const mac = nativePackageOptions(['--built', main], 'darwin')
  assert.equal(mac.builtLauncher, linux.builtLauncher)
  assert.equal(mac.builtPage, undefined)
  const custom = nativePackageOptions(
    ['--built', main, '--built-launcher', 'launcher', '--built-page', 'page'],
    'linux'
  )
  assert.equal(custom.builtLauncher, 'launcher')
  assert.equal(custom.builtPage, 'page')
  assert.equal(nativePackageOptions(['--built', main], 'win32').builtLauncher, undefined)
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

  const depends = ['glibc>=2.39', 'libssl.so=3-64', 'libcrypto.so=3-64']
  const pkgInfo = renderPkgInfo(template('PKGINFO'), {
    packageName: IDENTITY.packageName,
    pkgver: '0.4.1beta1-1',
    builddate: 1700000000,
    size: 42,
    depends
  })
  const expected = { packageName: IDENTITY.packageName, version: '0.4.1-beta.1', depends }
  assert.deepEqual(failures(validatePkgInfo(pkgInfo, expected)), [])
  assert.deepEqual(failures(validatePkgInfo(pkgInfo.replace('depend = libcrypto.so=3-64', ''), expected)), [
    'Arch dependencies are declared'
  ])
  assert.match(pkgInfo, /^pkgname = bytebite-code-native-test$/m)
  assert.match(pkgInfo, /^pkgver = 0\.4\.1beta1-1$/m)
  assert.match(pkgInfo, /^arch = x86_64$/m)
  assert.match(pkgInfo, /^license = MIT$/m)
  assert.match(pkgInfo, /^depend = glibc>=2\.39$/m)
  assert.match(pkgInfo, /^depend = libssl\.so=3-64$/m)
  assert.ok(
    failures(validatePkgInfo(pkgInfo.replace('bytebite-code-native-test', 'bytebite-code'), expected)).includes(
      'Arch package name'
    )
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
  const arch = linuxDependsForLibraries(
    ['libssl.so.3', 'libcrypto.so.3', 'libasound.so.2', 'libxcb-cursor.so.0', 'libmystery.so.1'],
    'arch'
  )
  assert.ok(arch.depends.includes('libssl.so=3-64'))
  assert.ok(arch.depends.includes('libcrypto.so=3-64'))
  assert.ok(arch.depends.includes('alsa-lib'))
  assert.ok(arch.depends.includes('xcb-util-cursor'))
  assert.ok(arch.depends.includes('glibc>=2.39'))
  assert.deepEqual(arch.unknown, ['libmystery.so.1'])

  const newer = linuxDependsForLibraries(['libssl.so.4', 'libcrypto.so.4'], 'arch')
  assert.ok(newer.depends.includes('libssl.so=4-64'))
  assert.ok(newer.depends.includes('libcrypto.so=4-64'))
  assert.ok(!newer.depends.includes('libssl.so=3-64'))
  assert.deepEqual(newer.unknown, [])
})

test('executable guards reject wrong containers and architectures', () => {
  const macho = Buffer.alloc(32)
  macho.writeUInt32LE(0xfeedfacf, 0)
  macho.writeUInt32LE(0x0100000c, 4)
  macho.writeUInt32LE(2, 12) // MH_EXECUTE
  assert.doesNotThrow(() => assertExecutableBuffer(macho, 'darwin'))
  const x64Mach = Buffer.from(macho)
  x64Mach.writeUInt32LE(0x01000007, 4)
  assert.throws(() => assertExecutableBuffer(x64Mach, 'darwin'), /arm64 Mach-O/)

  const library = Buffer.from(macho)
  library.writeUInt32LE(6, 12) // MH_DYLIB
  assert.throws(() => assertExecutableBuffer(library, 'darwin'), /arm64 Mach-O/)

  const elf = linuxExecutable()
  assert.doesNotThrow(() => assertExecutableBuffer(elf, 'linux'))
  const armElf = Buffer.from(elf)
  armElf.writeUInt16LE(183, 18)
  assert.throws(() => assertExecutableBuffer(armElf, 'linux'), /x86_64 ELF/)
  assert.throws(() => assertExecutableBuffer(Buffer.alloc(4), 'linux'), /x86_64 ELF/)
})

test('Windows accepts only an x64 PE32+ GUI executable from both buffers and prebuilt paths', async (t) => {
  const directory = mkdtempSync(join(tmpdir(), 'native-pe-'))
  t.after(() => rmSync(directory, { recursive: true, force: true }))
  const path = join(directory, windowsMainBinaryName())
  const pe = Buffer.concat([Buffer.alloc(512), identity(IDENTITY.binaryName)])
  pe.write('MZ')
  pe.writeUInt32LE(0x80, 0x3c)
  pe.write('PE\0\0', 0x80, 'latin1')
  pe.writeUInt16LE(0x8664, 0x84)
  pe.writeUInt16LE(1, 0x86)
  pe.writeUInt16LE(240, 0x94)
  pe.writeUInt16LE(0x22, 0x96)
  pe.writeUInt16LE(0x20b, 0x98)
  pe.writeUInt32LE(0x1000, 0xa8)
  pe.writeUInt16LE(2, 0xdc)
  assert.doesNotThrow(() => assertExecutableBuffer(pe, 'win32'))
  writeFileSync(path, pe)
  await nativeInput(path, 'win32', IDENTITY.binaryName, version)
  for (const corrupt of [
    (bytes) => bytes.writeUInt32LE(32, 0x3c), // invalid PE offset
    (bytes) => bytes.writeUInt16LE(0xaa64, 0x84), // ARM64
    (bytes) => bytes.writeUInt16LE(0, 0x94), // missing optional header
    (bytes) => bytes.writeUInt16LE(0x20, 0x96), // no executable flag
    (bytes) => bytes.writeUInt16LE(0x2022, 0x96), // DLL
    (bytes) => bytes.writeUInt16LE(0x10b, 0x98), // PE32
    (bytes) => bytes.writeUInt32LE(0, 0xa8), // no entry point
    (bytes) => bytes.writeUInt16LE(3, 0xdc) // console subsystem
  ]) {
    const invalid = Buffer.from(pe)
    corrupt(invalid)
    assert.throws(() => assertExecutableBuffer(invalid, 'win32'), /x86_64 PE/)
    writeFileSync(path, invalid)
    await assert.rejects(nativeInput(path, 'win32', IDENTITY.binaryName, version), /x86_64 PE/)
  }
})

test('Linux requires a loadable executable entry and glibc interpreter even when the role marker matches', () => {
  const verify = (bytes) => assertExecutableBuffer(bytes, 'linux')
  assert.doesNotThrow(() => verify(linuxExecutable(2)))
  assert.doesNotThrow(() => verify(linuxExecutable(3)))
  for (const wrong of [linuxExecutable(0), linuxExecutable(1), linuxExecutable(3, '/lib/ld-musl-x86_64.so.1')])
    assert.throws(() => verify(Buffer.concat([wrong, identity(IDENTITY.binaryName)])), /x86_64 ELF/)
  for (const corrupt of [
    (elf) => elf.writeUInt16LE(0, 56), // no program headers
    (elf) => elf.writeBigUInt64LE(224n, 32), // truncated table
    (elf) => elf.writeUInt32LE(0, 64), // no interpreter
    (elf) => elf.writeUInt32LE(4, 124), // non-executable segment
    (elf) => elf.writeBigUInt64LE(0x400100n, 24), // entry past file-backed bytes
    (elf) => elf.writeBigUInt64LE(512n, 152) // segment exceeds file
  ]) {
    const elf = linuxExecutable()
    corrupt(elf)
    assert.throws(() => verify(elf), /x86_64 ELF/)
  }
})
