// Builds separate test-channel packages for the native Rust desktop candidate (GEN-410).
//
// The default Tauri app, production store and release scripts are untouched. This script
// builds a release bytebite-code-native executable (or packages one given with --built),
// stages it with its own identity (dev.bytebite.code.native / ByteBite Code Native) and
// writes only under artifacts/native-packages/<timestamp>/. It never publishes, never
// installs, never signs with a developer identity and never enables automatic updates.
//
//   node scripts/native-package.mjs
//   node scripts/native-package.mjs --built target/native-release/bytebite-code-native
//   node scripts/native-package.mjs --built target/native-release/bytebite-code-native \
//     --built-launcher target/native-release/bytebite-code-launcher \
//     --built-page target/native-release/bytebite-code-native-page
//   node scripts/native-package.mjs --format deb        (Linux; deb, arch or all)
//   node scripts/native-package.mjs --makensis <path>   (Windows; default PATH / Tauri cache)
//
// macOS arm64: ad-hoc signed .app (minimal entitlements) and .app.tar.gz
// Windows x64: per-user NSIS installer, bytebite-code-native.exe, no browser bootstrap or launcher
// Linux x64:   .deb and/or .pkg.tar.zst; main, launcher and required on-demand page helper in a
//              private lib dir, with bwrap/Xvfb/WebKitGTK 4.1 declared as runtime dependencies
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import {
  accessSync,
  chmodSync,
  closeSync,
  constants,
  createReadStream,
  copyFileSync,
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  openSync,
  readFileSync,
  readSync,
  readdirSync,
  readlinkSync,
  rmSync,
  statSync,
  symlinkSync,
  writeFileSync
} from 'node:fs'
import { basename, dirname, join, relative, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parseArgs } from 'node:util'
import zlib from 'node:zlib'
import { archVersion } from './arch-package.mjs'
import { debianVersion } from './linux-package.mjs'
import { fileSha256 } from './process-staging.mjs'
import { parseReleaseVersion } from './release-version.mjs'
import { sourceChanged, sourceIdentity } from './source-identity.mjs'
import { toolEnvironment } from './toolchain.mjs'
import { sha256Sums } from './windows-package-contract.mjs'

export const IDENTITY = {
  binaryName: 'bytebite-code-native',
  pageHelperName: 'bytebite-code-native-page',
  launcherName: 'bytebite-code-launcher',
  displayName: 'ByteBite Code Native',
  identifier: 'dev.bytebite.code.native',
  packageName: 'bytebite-code-native-test',
  channel: 'test',
  appBundle: 'ByteBite Code Native.app',
  desktopFile: 'bytebite-code-native.desktop',
  iconName: 'bytebite-code-native.png',
  outputRoot: 'artifacts/native-packages'
}

const TARGETS = {
  darwin: { triple: 'aarch64-apple-darwin', arch: 'arm64', label: 'macos-arm64' },
  win32: { triple: 'x86_64-pc-windows-msvc', arch: 'x64', label: 'windows-x64' },
  linux: { triple: 'x86_64-unknown-linux-gnu', arch: 'x64', label: 'linux-x64' }
}

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const at = (...parts) => join(repoRoot, ...parts)
const USAGE = [
  'Usage: node scripts/native-package.mjs [options]',
  '',
  'Options:',
  '  --built <executable>          Package a prebuilt bytebite-code-native instead of running cargo',
  '  --built-launcher <launcher>   Prebuilt bytebite-code-launcher for --built (Unix platforms)',
  '  --built-page <helper>         Prebuilt bytebite-code-native-page for --built (Linux only)',
  '  --format deb|arch|all         Linux packages to build (default: all)',
  '  --makensis <path>             NSIS compiler on Windows (default: MAKENSIS, PATH, Tauri cache)',
  '  --help                        Show this help',
  '',
  'Builds only the test-channel native candidate under artifacts/native-packages/.',
  'No downloads, installation, publication, developer signing or automatic updates.'
].join('\n')

const DEB_BASE_DEPENDS = [
  'libc6 (>= 2.39)',
  'libgcc-s1',
  'libstdc++6',
  'libdbus-1-3',
  'dbus-user-session | dbus-x11',
  'libssl3t64 | libssl3',
  'libglib2.0-0t64 | libglib2.0-0',
  'libfontconfig1',
  'libfreetype6',
  'libxkbcommon0',
  'libxkbcommon-x11-0',
  'libwayland-client0',
  'libwayland-egl1',
  'libwayland-cursor0',
  'libxcb1',
  'libx11-6',
  'libxcursor1',
  'libxi6',
  'libxrandr2',
  'libxinerama1',
  'libvulkan1',
  'libegl1',
  'libgl1',
  'bubblewrap',
  'xvfb',
  'libwebkit2gtk-4.1-0',
  'libgtk-3-0t64 | libgtk-3-0',
  'libsoup-3.0-0',
  'xdg-utils',
  'curl',
  'git'
]

const ARCH_BASE_DEPENDS = [
  'glibc>=2.39',
  'libgcc',
  'libstdc++',
  'dbus',
  'glib2',
  'fontconfig',
  'freetype2',
  'libxkbcommon',
  'libxkbcommon-x11',
  'wayland',
  'libxcb',
  'libx11',
  'libxcursor',
  'libxi',
  'libxrandr',
  'libxinerama',
  'vulkan-icd-loader',
  'libglvnd',
  'bubblewrap',
  'xorg-server-xvfb',
  'webkit2gtk-4.1',
  'gtk3',
  'libsoup3',
  'xdg-utils',
  'curl',
  'git'
]

const COMMON_LIBRARY_COVERAGE = [
  'ld-linux-x86-64.so.2',
  'libc.so.6',
  'linux-vdso.so.1',
  'libm.so.6',
  'libdl.so.2',
  'libpthread.so.0',
  'librt.so.1',
  'libresolv.so.2',
  'libutil.so.1',
  'libnsl.so.1',
  'libanl.so.1'
]

const DEB_LIBRARIES = {
  'libgcc_s.so.1': 'libgcc-s1',
  'libstdc++.so.6': 'libstdc++6',
  'libssl.so.3': 'libssl3t64 | libssl3',
  'libcrypto.so.3': 'libssl3t64 | libssl3',
  'libdbus-1.so.3': 'libdbus-1-3',
  'libfontconfig.so.1': 'libfontconfig1',
  'libfreetype.so.6': 'libfreetype6',
  'libxkbcommon.so.0': 'libxkbcommon0',
  'libxkbcommon-x11.so.0': 'libxkbcommon-x11-0',
  'libwayland-client.so.0': 'libwayland-client0',
  'libwayland-egl.so.1': 'libwayland-egl1',
  'libwayland-cursor.so.0': 'libwayland-cursor0',
  'libxcb.so.1': 'libxcb1',
  'libX11.so.6': 'libx11-6',
  'libX11-xcb.so.1': 'libx11-xcb1',
  'libXcursor.so.1': 'libxcursor1',
  'libXi.so.6': 'libxi6',
  'libXrandr.so.2': 'libxrandr2',
  'libXinerama.so.1': 'libxinerama1',
  'libXext.so.6': 'libxext6',
  'libXfixes.so.3': 'libxfixes3',
  'libvulkan.so.1': 'libvulkan1',
  'libEGL.so.1': 'libegl1',
  'libGL.so.1': 'libgl1',
  'libglib-2.0.so.0': 'libglib2.0-0t64 | libglib2.0-0',
  'libgobject-2.0.so.0': 'libglib2.0-0t64 | libglib2.0-0',
  'libgio-2.0.so.0': 'libglib2.0-0t64 | libglib2.0-0',
  'libasound.so.2': 'libasound2t64 | libasound2',
  'libxcb-xkb.so.1': 'libxcb-xkb1',
  'libxcb-render.so.0': 'libxcb-render0',
  'libxcb-shm.so.0': 'libxcb-shm0',
  'libxcb-randr.so.0': 'libxcb-randr0',
  'libxcb-xfixes.so.0': 'libxcb-xfixes0',
  'libxcb-shape.so.0': 'libxcb-shape0',
  'libxcb-keysyms.so.1': 'libxcb-keysyms1',
  'libxcb-icccm.so.4': 'libxcb-icccm4',
  'libxcb-image.so.0': 'libxcb-image0',
  'libxcb-util.so.1': 'libxcb-util1',
  'libxcb-cursor.so.0': 'libxcb-cursor0',
  'libxcb-render-util.so.0': 'libxcb-render-util0',
  'libz.so.1': 'zlib1g',
  'libexpat.so.1': 'libexpat1',
  'libbz2.so.1.0': 'libbz2-1.0',
  'libpng16.so.16': 'libpng16-16t64 | libpng16-16',
  'libharfbuzz.so.0': 'libharfbuzz0b',
  'libbrotlidec.so.1': 'libbrotli1',
  'libbrotlicommon.so.1': 'libbrotli1',
  'libgraphite2.so.3': 'libgraphite2-3',
  'libpcre2-8.so.0': 'libpcre2-8-0',
  'libselinux.so.1': 'libselinux1',
  'libmount.so.1': 'libmount1',
  'libblkid.so.1': 'libblkid1',
  'libsystemd.so.0': 'libsystemd0',
  'libcap.so.2': 'libcap2',
  'libgcrypt.so.20': 'libgcrypt20',
  'liblz4.so.1': 'liblz4-1',
  'liblzma.so.5': 'liblzma5',
  'libzstd.so.1': 'libzstd1',
  'libgssapi_krb5.so.2': 'libgssapi-krb5-2',
  'libkrb5.so.3': 'libkrb5-3',
  'libk5crypto.so.3': 'libk5crypto3',
  'libcom_err.so.2': 'libcom-err2',
  'libkeyutils.so.1': 'libkeyutils1',
  'libnghttp2.so.14': 'libnghttp2-14',
  'libidn2.so.0': 'libidn2-0',
  'librtmp.so.1': 'librtmp1',
  'libssh.so.4': 'libssh-4',
  'libpsl.so.5': 'libpsl5',
  'libldap.so.2': 'libldap2',
  'libldap-2.5.so.0': 'libldap-2.5-0',
  'libwebkit2gtk-4.1.so.0': 'libwebkit2gtk-4.1-0',
  'libjavascriptcoregtk-4.1.so.0': 'libjavascriptcoregtk-4.1-0',
  'libgtk-3.so.0': 'libgtk-3-0t64 | libgtk-3-0',
  'libgdk-3.so.0': 'libgtk-3-0t64 | libgtk-3-0',
  'libsoup-3.0.so.0': 'libsoup-3.0-0',
  'libgdk_pixbuf-2.0.so.0': 'libgdk-pixbuf-2.0-0',
  'libpango-1.0.so.0': 'libpango-1.0-0',
  'libpangocairo-1.0.so.0': 'libpangocairo-1.0-0',
  'libpangoft2-1.0.so.0': 'libpangoft2-1.0-0',
  'libcairo.so.2': 'libcairo2',
  'libcairo-gobject.so.2': 'libcairo-gobject2',
  'libatk-1.0.so.0': 'libatk1.0-0t64 | libatk1.0-0',
  'libatk-bridge-2.0.so.0': 'libatk-bridge2.0-0t64 | libatk-bridge2.0-0',
  'libepoxy.so.0': 'libepoxy0',
  'libXcomposite.so.1': 'libxcomposite1',
  'libXdamage.so.1': 'libxdamage1',
  'libXtst.so.6': 'libxtst6',
  'libenchant-2.so.2': 'libenchant-2-2',
  'libsecret-1.so.0': 'libsecret-1-0'
}

const ARCH_LIBRARIES = {
  'libgcc_s.so.1': 'libgcc',
  'libstdc++.so.6': 'libstdc++',
  // Arch can ship multiple OpenSSL majors in parallel. Require the ABI the ELF actually loads.
  'libssl.so.3': 'libssl.so=3-64',
  'libcrypto.so.3': 'libcrypto.so=3-64',
  'libssl.so.4': 'libssl.so=4-64',
  'libcrypto.so.4': 'libcrypto.so=4-64',
  'libdbus-1.so.3': 'dbus',
  'libfontconfig.so.1': 'fontconfig',
  'libfreetype.so.6': 'freetype2',
  'libxkbcommon.so.0': 'libxkbcommon',
  'libxkbcommon-x11.so.0': 'libxkbcommon-x11',
  'libwayland-client.so.0': 'wayland',
  'libwayland-egl.so.1': 'wayland',
  'libwayland-cursor.so.0': 'wayland',
  'libxcb.so.1': 'libxcb',
  'libX11.so.6': 'libx11',
  'libX11-xcb.so.1': 'libx11',
  'libXcursor.so.1': 'libxcursor',
  'libXi.so.6': 'libxi',
  'libXrandr.so.2': 'libxrandr',
  'libXinerama.so.1': 'libxinerama',
  'libXext.so.6': 'libxext',
  'libXfixes.so.3': 'libxfixes',
  'libvulkan.so.1': 'vulkan-icd-loader',
  'libEGL.so.1': 'libglvnd',
  'libGL.so.1': 'libglvnd',
  'libglib-2.0.so.0': 'glib2',
  'libgobject-2.0.so.0': 'glib2',
  'libgio-2.0.so.0': 'glib2',
  'libasound.so.2': 'alsa-lib',
  'libxcb-xkb.so.1': 'libxcb',
  'libxcb-render.so.0': 'libxcb',
  'libxcb-shm.so.0': 'libxcb',
  'libxcb-randr.so.0': 'libxcb',
  'libxcb-xfixes.so.0': 'libxcb',
  'libxcb-shape.so.0': 'libxcb',
  'libxcb-keysyms.so.1': 'xcb-util-keysyms',
  'libxcb-icccm.so.4': 'xcb-util-wm',
  'libxcb-image.so.0': 'xcb-util-image',
  'libxcb-util.so.1': 'xcb-util',
  'libxcb-cursor.so.0': 'xcb-util-cursor',
  'libxcb-render-util.so.0': 'xcb-util-renderutil',
  'libz.so.1': 'zlib',
  'libexpat.so.1': 'expat',
  'libbz2.so.1.0': 'bzip2',
  'libpng16.so.16': 'libpng',
  'libharfbuzz.so.0': 'harfbuzz',
  'libpcre2-8.so.0': 'pcre2',
  'libsystemd.so.0': 'systemd-libs',
  'libgcrypt.so.20': 'libgcrypt',
  'liblz4.so.1': 'lz4',
  'liblzma.so.5': 'xz',
  'libzstd.so.1': 'zstd',
  'libgssapi_krb5.so.2': 'krb5',
  'libkrb5.so.3': 'krb5',
  'libk5crypto.so.3': 'krb5',
  'libnghttp2.so.14': 'libnghttp2',
  'libidn2.so.0': 'libidn2',
  'libpsl.so.5': 'libpsl',
  'libldap.so.2': 'libldap',
  'libwebkit2gtk-4.1.so.0': 'webkit2gtk-4.1',
  'libjavascriptcoregtk-4.1.so.0': 'webkit2gtk-4.1',
  'libgtk-3.so.0': 'gtk3',
  'libgdk-3.so.0': 'gtk3',
  'libsoup-3.0.so.0': 'libsoup3',
  'libgdk_pixbuf-2.0.so.0': 'gdk-pixbuf2',
  'libpango-1.0.so.0': 'pango',
  'libpangocairo-1.0.so.0': 'pango',
  'libpangoft2-1.0.so.0': 'pango',
  'libcairo.so.2': 'cairo',
  'libcairo-gobject.so.2': 'cairo',
  'libatk-1.0.so.0': 'at-spi2-core',
  'libatk-bridge-2.0.so.0': 'at-spi2-core',
  'libepoxy.so.0': 'libepoxy',
  'libXcomposite.so.1': 'libxcomposite',
  'libXdamage.so.1': 'libxdamage',
  'libXtst.so.6': 'libxtst',
  'libenchant-2.so.2': 'enchant',
  'libsecret-1.so.0': 'libsecret'
}

export const macAppArchiveName = (version) => `ByteBite-Code-Native-Test-${version}-macos-arm64.app.tar.gz`
export const windowsMainBinaryName = () => `${IDENTITY.binaryName}.exe`
export const windowsInstallerName = (version) => `ByteBite-Code-Native-Test-${version}_x64-setup.exe`
export const debPackageName = (version) => `${IDENTITY.packageName}_${debianVersion(version)}_amd64.deb`
export const archPackageName = (version) => `${IDENTITY.packageName}-${archVersion(version)}-1-x86_64.pkg.tar.zst`

/** Parse the CLI. Pure so tests can check the guards without building. */
export function nativePackageOptions(args, platform = process.platform) {
  const { values } = parseArgs({
    args,
    options: {
      built: { type: 'string' },
      'built-launcher': { type: 'string' },
      'built-page': { type: 'string' },
      format: { type: 'string' },
      makensis: { type: 'string' },
      help: { type: 'boolean', short: 'h' }
    },
    strict: true,
    allowPositionals: false
  })
  if (values.help) return { help: true }
  if (values.built === '') throw new Error('Specify the prebuilt executable for --built.')
  if (values['built-launcher'] === '') throw new Error('Specify the prebuilt launcher for --built-launcher.')
  if (values['built-page'] === '') throw new Error('Specify the prebuilt page helper for --built-page.')
  if (values['built-launcher'] && !values.built) throw new Error('--built-launcher requires --built.')
  if (values['built-page'] && !values.built) throw new Error('--built-page requires --built.')
  if (platform === 'win32' && values['built-launcher'])
    throw new Error('Windows packages start providers in Job Objects and ship no launcher.')
  if (platform !== 'linux' && values['built-page']) throw new Error('--built-page is used only on Linux.')
  if (platform !== 'win32' && values.makensis) throw new Error('--makensis is used only on Windows.')
  if (platform !== 'linux' && values.format !== undefined) throw new Error('--format is used only on Linux.')
  const format = platform === 'linux' ? (values.format ?? 'all') : undefined
  if (format !== undefined && !['deb', 'arch', 'all'].includes(format))
    throw new Error('Use --format deb, arch or all.')
  if (values.built) {
    const directory = dirname(values.built)
    if (platform !== 'win32') values['built-launcher'] ??= join(directory, IDENTITY.launcherName)
    if (platform === 'linux') values['built-page'] ??= join(directory, IDENTITY.pageHelperName)
  }
  return {
    help: false,
    built: values.built,
    builtLauncher: values['built-launcher'],
    builtPage: values['built-page'],
    format,
    makensis: values.makensis
  }
}

function cargoSection(text, name) {
  const match = new RegExp(
    `^\\[${name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\]\\s*$([\\s\\S]*?)(?=^\\[|(?![\\s\\S]))`,
    'm'
  )
  return match.exec(text)?.[1] ?? ''
}

/** The version in apps/native/Cargo.toml, including workspace inheritance. */
export function cargoPackageVersion(packageText, workspaceText = '') {
  const section = cargoSection(packageText, 'package')
  const literal = /^\s*version\s*=\s*"([^"]+)"/m.exec(section)?.[1]
  if (literal) return literal
  const inherits =
    /^\s*version\.workspace\s*=\s*true\s*(?:#.*)?$/m.test(section) ||
    /^\s*version\s*=\s*\{[^}]*workspace\s*=\s*true[^}]*\}/m.test(section)
  if (!inherits) throw new Error('apps/native/Cargo.toml has no package version.')
  const workspaceVersion = /^\s*version\s*=\s*"([^"]+)"/m.exec(cargoSection(workspaceText, 'workspace.package'))?.[1]
  if (!workspaceVersion) throw new Error('Cargo.toml has no [workspace.package] version for apps/native.')
  return workspaceVersion
}

function readNativeVersion() {
  const manifest = at('apps/native/Cargo.toml')
  if (!existsSync(manifest))
    throw new Error('apps/native/Cargo.toml is missing; the Gen-410 native candidate is not in this tree.')
  const version = cargoPackageVersion(readFileSync(manifest, 'utf8'), readFileSync(at('Cargo.toml'), 'utf8'))
  parseReleaseVersion(version)
  return version
}

function xmlEscape(value) {
  return String(value)
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&apos;')
}

/** Fill the Info.plist template with the native test-channel identity. */
export function renderInfoPlist(template, { version }) {
  const bundleVersion = /^(\d+\.\d+\.\d+)/.exec(version)?.[1] ?? version
  return template
    .replaceAll('@DISPLAY_NAME@', xmlEscape(IDENTITY.displayName))
    .replaceAll('@EXECUTABLE@', xmlEscape(IDENTITY.binaryName))
    .replaceAll('@IDENTIFIER@', xmlEscape(IDENTITY.identifier))
    .replaceAll('@BUNDLE_VERSION@', xmlEscape(bundleVersion))
    .replaceAll('@VERSION@', xmlEscape(version))
    .replaceAll('@CHANNEL@', xmlEscape(IDENTITY.channel))
}

function nsisString(value) {
  return String(value)
    .replaceAll('$', () => '$$')
    .replaceAll('"', '$\\"')
}

export function renderNsisScript(template, values) {
  const version4 = /^(\d+)\.(\d+)\.(\d+)/.exec(values.version)
  if (!version4) throw new Error(`Cannot turn version ${values.version} into an NSIS file version.`)
  const fields = {
    PRODUCT_NAME: values.displayName,
    MAIN_BINARY_NAME: values.mainBinaryName,
    IDENTIFIER: values.identifier,
    VERSION: values.version,
    VERSION4: version4.slice(1).join('.') + '.0',
    OUTFILE: values.outfile,
    MAIN_BINARY: values.mainBinary,
    LICENSE: values.license,
    NOTICES: values.notices,
    ICON: values.icon
  }
  // A single replacement pass keeps NSIS escapes literal in build paths.
  return template.replace(/@([A-Z0-9_]+)@/g, (token, name) =>
    Object.hasOwn(fields, name) ? nsisString(fields[name]) : token
  )
}

function readDefines(text) {
  return Object.fromEntries(
    [...text.matchAll(/^\s*!define\s+([A-Z0-9_]+)\s+"([^"]*)"/gm)].map((match) => [match[1], match[2]])
  )
}

/** Read the installer script's own metadata and file list, then check the test-channel contract. */
export function validateNsisScript(text, expected) {
  const checks = []
  const check = (name, passed, detail) => checks.push({ name, passed: Boolean(passed), detail })
  const commands = text
    .split('\n')
    .filter((line) => !/^\s*;/.test(line))
    .join('\n')
  const defines = readDefines(commands)
  const define = (name) => defines[name]
  const files = commands.split('\n').filter((line) => /^\s*File\s+/i.test(line))
  const installed = []
  let mainBinary = false
  let unexpectedFiles = 0
  for (const line of files) {
    const renamed = /^\s*File\s+\/a\s+"\/oname=([^"]+)"\s+"([^"]+)"/i.exec(line)
    if (renamed) {
      installed.push({ target: renamed[1].replaceAll('\\\\', '\\'), source: renamed[2] })
      continue
    }
    const plain = /^\s*File\s+"([^"]+)"\s*$/i.exec(line)
    const sourceName = plain?.[1].split(/[\\/]/).pop()
    if (plain && sourceName?.toLowerCase() === expected.mainBinaryName.toLowerCase()) {
      mainBinary = true
      installed.push({ target: sourceName, source: plain[1], main: true })
    } else unexpectedFiles += 1
  }
  const targets = installed.map((file) => file.target)
  const unwantedTargets = targets.filter(
    (target) => target !== expected.mainBinaryName && !expected.installedFiles.includes(target)
  )
  const missingTargets = expected.installedFiles.filter((target) => !targets.includes(target))
  check(
    'installed files match the allowlist',
    mainBinary &&
      unexpectedFiles === 0 &&
      unwantedTargets.length === 0 &&
      missingTargets.length === 0 &&
      targets.length === expected.installedFiles.length + 1,
    { targets, unexpectedFiles, unwantedTargets, missingTargets }
  )
  check(
    'installer installs the staged executable',
    installed.some((file) => file.main && file.source === nsisString(expected.mainBinary)),
    expected.mainBinary
  )
  check('main executable name', define('MAINBINARYNAME') === expected.mainBinaryName, define('MAINBINARYNAME'))
  check(
    'main executable has .exe naming',
    Boolean(define('MAINBINARYNAME')?.toLowerCase().endsWith('.exe')) &&
      define('MAINBINARYNAME') !== 'ByteBite Code.exe',
    define('MAINBINARYNAME')
  )
  for (const required of expected.installedFiles) check(`installer contains ${required}`, targets.includes(required))
  check('product name', define('PRODUCTNAME') === expected.displayName, define('PRODUCTNAME'))
  check('bundle identifier', define('BUNDLEID') === expected.identifier, define('BUNDLEID'))
  check('installer version', define('VERSION') === expected.version, define('VERSION'))
  check('channel is test', define('CHANNEL') === IDENTITY.channel, define('CHANNEL'))
  check('architecture is x64', define('ARCH') === 'x64', define('ARCH'))
  check('install mode is currentUser', define('INSTALLMODE') === 'currentUser', define('INSTALLMODE'))
  const levels = [...commands.matchAll(/^\s*RequestExecutionLevel\s+(\S+)/gim)].map((match) => match[1].toLowerCase())
  check('non-admin execution level', levels.length > 0 && levels.every((level) => level === 'user'), levels)
  const webview = /WebView2|MicrosoftEdgeWebView|downloadBootstrapper|embedBootstrapper|INSTALLWEBVIEW2MODE/i.test(
    commands
  )
  check('no browser runtime bootstrap', !webview)
  const installDir = define('INSTALLDIR')
  check(
    'isolated install directory',
    installDir === '$LOCALAPPDATA\\ByteBite Code Native' && /^\s*InstallDir\s+"\$\{INSTALLDIR\}"\s*$/m.test(commands),
    installDir
  )
  check(
    'production install is not replaced',
    installDir !== '$LOCALAPPDATA\\ByteBite Code' &&
      /^\s*IfFileExists\s+"\$INSTDIR\\ByteBite Code\.exe"/m.test(commands) &&
      define('BUNDLEID') !== 'dev.bytebite.code' &&
      !targets.some((target) => target.toLowerCase() === 'bytebite code.exe'),
    { installDir, bundleId: define('BUNDLEID') }
  )
  const outfile = /^\s*OutFile\s+"([^"]+)"/im.exec(commands)?.[1]
  check('installer output path matches', outfile === nsisString(expected.outfile), outfile)
  const autoUpdateOff = /"AutoUpdate"\s+0\b/.test(commands) && !/"AutoUpdate"\s+[1-9]\b/.test(commands)
  const updater = /\bupdater\b|TauriUpdater|createUpdaterArtifacts|plugins\.updater/i.test(commands)
  check('automatic updates are disabled', autoUpdateOff && !updater, { AutoUpdate: autoUpdateOff, updater })
  check('no template placeholders remain', !/@[A-Z0-9_]+@/.test(text))
  return checks
}

/** Parse the desktop entry fields we promise for the Linux test package. */
export function desktopEntryChecks(text) {
  const fields = {}
  for (const line of text.split('\n')) {
    const match = /^([A-Za-z0-9._-]+)=(.*)$/.exec(line.trim())
    if (match && !(match[1] in fields)) fields[match[1]] = match[2]
  }
  const checks = []
  const check = (name, passed, detail) => checks.push({ name, passed: Boolean(passed), detail })
  check('desktop name', fields.Name === IDENTITY.displayName, fields.Name)
  check('desktop executable', fields.Exec === `/usr/bin/${IDENTITY.binaryName}`, fields.Exec)
  check('desktop icon', fields.Icon === IDENTITY.binaryName, fields.Icon)
  check('desktop window class', fields.StartupWMClass === IDENTITY.binaryName, fields.StartupWMClass)
  check('desktop channel is test', fields['X-ByteBite-Channel'] === IDENTITY.channel, fields['X-ByteBite-Channel'])
  check('desktop is a terminal-less application', fields.Type === 'Application' && fields.Terminal === 'false', {
    Type: fields.Type,
    Terminal: fields.Terminal
  })
  return checks
}

/** The test-channel macOS app deliberately carries no entitlement grants. */
export function entitlementsChecks(text) {
  const cleaned = text.replaceAll(/<!--[\s\S]*?-->/g, '')
  const keys = [...cleaned.matchAll(/<key>([^<]+)<\/key>/g)].map((match) => match[1])
  const checks = []
  const check = (name, passed, detail) => checks.push({ name, passed: Boolean(passed), detail })
  check(
    'macOS entitlements are a plist dictionary',
    cleaned.includes('<plist') && /<dict\s*\/>|<dict>[\s\S]*<\/dict>/.test(cleaned),
    text.trim()
  )
  check('macOS entitlements grant nothing', keys.length === 0, keys)
  return checks
}

export function renderDebianControl(template, values) {
  return template
    .replaceAll('@PACKAGE@', values.packageName)
    .replaceAll('@VERSION@', values.version)
    .replaceAll('@INSTALLED_SIZE@', String(values.installedSize))
    .replaceAll('@DEPENDS@', values.depends.join(', '))
}

export function renderPkgInfo(template, values) {
  const depends = values.depends.map((dependency) => `depend = ${dependency}`).join('\n')
  return template
    .replaceAll('@PACKAGE@', values.packageName)
    .replaceAll('@PKGVER@', values.pkgver)
    .replaceAll('@BUILDDATE@', String(values.builddate))
    .replaceAll('@SIZE@', String(values.size))
    .replaceAll('@DEPENDS@', depends)
}

export function validatePkgInfo(text, { packageName, version, depends }) {
  const fields = {}
  for (const line of text.split('\n')) {
    const match = /^([a-z]+) = (.*)$/.exec(line.trim())
    if (match) (fields[match[1]] ??= []).push(match[2])
  }
  const checks = []
  const check = (name, passed, detail) => checks.push({ name, passed: Boolean(passed), detail })
  const one = (name) => (fields[name]?.length === 1 ? fields[name][0] : undefined)
  check('Arch package name', one('pkgname') === packageName, fields.pkgname)
  check('Arch package base', one('pkgbase') === packageName, fields.pkgbase)
  check('Arch package version', one('pkgver') === `${archVersion(version)}-1`, fields.pkgver)
  check('Arch architecture is x86_64', one('arch') === 'x86_64', fields.arch)
  check('Arch license is MIT', one('license') === 'MIT', fields.license)
  check('Arch description names the test build', /test build/i.test(one('pkgdesc') ?? ''), fields.pkgdesc)
  check(
    'Arch dependencies are declared',
    depends.length > 0 &&
      fields.depend?.length === depends.length &&
      depends.every((name, i) => fields.depend[i] === name),
    fields.depend
  )
  return checks
}

/** Combine the actual ELF NEEDED libraries with the curated runtime dependency list. */
export function linuxDependsForLibraries(libraries, format) {
  const base = format === 'arch' ? ARCH_BASE_DEPENDS : DEB_BASE_DEPENDS
  const map = format === 'arch' ? ARCH_LIBRARIES : DEB_LIBRARIES
  const depends = [...base]
  const seen = new Set(depends)
  const unknown = []
  for (const library of libraries) {
    if (COMMON_LIBRARY_COVERAGE.includes(library) || library.startsWith('libnss_')) continue
    if (Object.hasOwn(map, library)) {
      if (map[library] && !seen.has(map[library])) {
        seen.add(map[library])
        depends.push(map[library])
      }
      continue
    }
    if (!unknown.includes(library)) unknown.push(library)
  }
  return { depends, unknown }
}

// A stripped executable can have no section or symbol table. Linux loads the
// program headers, so check those without reading the whole binary into memory.
function assertLinuxExecutable(read, size, label) {
  const fail = () => {
    throw new Error(`${label} is not an x86_64 ELF executable with the glibc loader for this native package.`)
  }
  if (size < 64) fail()
  const header = read(0, 64)
  if (
    header.readUInt32LE(0) !== 0x464c457f ||
    header[4] !== 2 ||
    header[5] !== 1 ||
    header[6] !== 1 ||
    ![2, 3].includes(header.readUInt16LE(16)) || // ET_EXEC or ET_DYN (PIE)
    header.readUInt16LE(18) !== 62 ||
    header.readUInt32LE(20) !== 1 ||
    header.readUInt16LE(52) !== 64 ||
    header.readUInt16LE(54) !== 56
  )
    fail()
  const entry = header.readBigUInt64LE(24)
  const offset = Number(header.readBigUInt64LE(32))
  const length = header.readUInt16LE(56) * 56
  if (!entry || offset < 64 || !length || length > 65536 || offset + length > size) fail()
  const table = read(offset, length)
  let executableEntry = false
  let glibc = false
  for (let i = 0; i < length; i += 56) {
    const type = table.readUInt32LE(i)
    if (type !== 1 && type !== 3) continue // PT_LOAD, PT_INTERP
    const start = Number(table.readBigUInt64LE(i + 8))
    const bytes = table.readBigUInt64LE(i + 32)
    if (start + Number(bytes) > size) fail()
    if (type === 3) {
      if (glibc || bytes < 2n || bytes > 4096n) fail()
      const loader = read(start, Number(bytes)).toString('utf8')
      if (!/^\/[^\0]*\/ld-linux-x86-64\.so\.2\0$/.test(loader)) fail()
      glibc = true
    } else {
      if (bytes > table.readBigUInt64LE(i + 40)) fail()
      const address = table.readBigUInt64LE(i + 16)
      const executable = (table.readUInt32LE(i + 4) & 1) !== 0 // PF_X
      if (executable && entry >= address && entry < address + bytes) executableEntry = true
    }
  }
  if (!executableEntry || !glibc) fail()
}

/** Apply the same container and architecture checks to files and in-memory inputs. */
function assertExecutableHeader(read, size, platform, label) {
  const fail = (expected) => {
    throw new Error(`${label} is not an ${expected} executable for this native package.`)
  }
  if (platform === 'darwin') {
    if (size < 32) fail('arm64 Mach-O')
    const header = read(0, 32)
    if (
      header.readUInt32LE(0) !== 0xfeedfacf ||
      header.readUInt32LE(4) !== 0x0100000c ||
      header.readUInt32LE(12) !== 2 // MH_EXECUTE
    )
      fail('arm64 Mach-O')
  } else if (platform === 'win32') {
    const expected = 'x86_64 PE32+ GUI'
    if (size < 64) fail(expected)
    const dos = read(0, 64)
    const offset = dos.readUInt32LE(0x3c)
    // The signature and COFF header precede the 112-byte PE32+ fixed optional header.
    if (dos.readUInt16LE(0) !== 0x5a4d || offset < 64 || offset > 1024 * 1024 || offset + 24 + 112 > size)
      fail(expected)
    const pe = read(offset, 24 + 112)
    const sections = pe.readUInt16LE(6)
    const optionalSize = pe.readUInt16LE(20)
    const flags = pe.readUInt16LE(22)
    if (
      pe.readUInt32LE(0) !== 0x4550 ||
      pe.readUInt16LE(4) !== 0x8664 ||
      !sections ||
      optionalSize < 112 ||
      offset + 24 + optionalSize + sections * 40 > size ||
      (flags & 0x0002) === 0 || // IMAGE_FILE_EXECUTABLE_IMAGE
      (flags & 0x2000) !== 0 || // IMAGE_FILE_DLL
      pe.readUInt16LE(24) !== 0x20b ||
      pe.readUInt32LE(24 + 16) === 0 || // AddressOfEntryPoint
      pe.readUInt16LE(24 + 68) !== 2 // IMAGE_SUBSYSTEM_WINDOWS_GUI
    )
      fail(expected)
  } else if (platform === 'linux') {
    assertLinuxExecutable(read, size, label)
  } else {
    throw new Error(`No executable guard for ${platform}.`)
  }
}

export function assertExecutableBuffer(bytes, platform, label = 'executable') {
  assertExecutableHeader((offset, length) => bytes.subarray(offset, offset + length), bytes.length, platform, label)
}

function readAt(path, offset, length) {
  const buffer = Buffer.alloc(length)
  const fd = openSync(path, 'r')
  try {
    readSync(fd, buffer, 0, length, offset)
  } finally {
    closeSync(fd)
  }
  return buffer
}

const PRODUCTION_BINARY_NAMES = new Set([
  'bytebite-code',
  'bytebite-code.exe',
  'bytebite-code-desktop',
  'bytebite-code-desktop.exe',
  'ByteBite Code',
  'ByteBite Code.exe',
  IDENTITY.launcherName,
  `${IDENTITY.launcherName}.exe`
])

/** Refuse to turn the production app or a helper into the native test package binary. */
export function assertNativeMainBinaryPath(path) {
  const name = basename(path)
  if (
    PRODUCTION_BINARY_NAMES.has(name) ||
    name === IDENTITY.pageHelperName ||
    name === `${IDENTITY.pageHelperName}.exe`
  )
    throw new Error(`Refusing to package production or helper executable as ${IDENTITY.binaryName}: ${path}`)
  return path
}

/** Refuse to use the production app, main binary or launcher as the Linux page helper. */
export function assertNativePageBinaryPath(path) {
  const name = basename(path)
  if (PRODUCTION_BINARY_NAMES.has(name) || name === IDENTITY.binaryName || name === `${IDENTITY.binaryName}.exe`)
    throw new Error(`Refusing to package ${name} as ${IDENTITY.pageHelperName}: ${path}`)
  return path
}

/** Locate the separate native-page workspace member by its binary target, with a path fallback. */
function findPageManifest(env) {
  const metadata = spawnSync(
    'cargo',
    ['metadata', '--no-deps', '--format-version', '1', '--manifest-path', at('Cargo.toml')],
    { encoding: 'utf8', env, maxBuffer: 64 * 1024 * 1024 }
  )
  if (metadata.status === 0) {
    try {
      const parsed = JSON.parse(metadata.stdout)
      const pkg = parsed.packages?.find((entry) =>
        entry.targets?.some((target) => target.kind?.includes('bin') && target.name === IDENTITY.pageHelperName)
      )
      if (pkg?.manifest_path) return pkg.manifest_path
    } catch {
      // Fall through to the known workspace member paths below.
    }
  }
  for (const candidate of [
    at('apps/native-page/Cargo.toml'),
    at('apps/native/page/Cargo.toml'),
    at('crates/bytebite-code-native-page/Cargo.toml'),
    at('crates/native-page/Cargo.toml')
  ]) {
    if (existsSync(candidate)) return candidate
  }
  throw new Error(
    `${IDENTITY.pageHelperName} is required for Linux packages; add the native-page workspace member or use --built with --built-page.`
  )
}

// Scan and hash the same bytes. Cargo writes driver, acceptance and ordinary
// builds to the same path, and a prebuilt executable can have any filename.
export async function inspectExecutableBytes(chunks, name, version) {
  const prefix = 'BYTEBITE_CODE_EXECUTABLE_V1:'
  const expected = Buffer.from(`${prefix}${name}:${version}\0`)
  const forbidden = [
    'BYTEBITE_CODE_NATIVE_DEBUG_DRIVER_V1',
    'BYTEBITE_CODE_NATIVE_RELEASE_DRIVER_V1',
    'Set BYTEBITE_CODE_DATA_DIR to an isolated acceptance store.'
  ]
  const overlap = Math.max(expected.length, ...forbidden.map((marker) => marker.length)) - 1
  const hash = createHash('sha256')
  let size = 0
  let tail = Buffer.alloc(0)
  let identities = 0
  let found = false
  for await (const chunk of chunks) {
    size += chunk.length
    hash.update(chunk)
    const bytes = Buffer.concat([tail, chunk])
    for (const marker of forbidden) {
      if (bytes.includes(marker))
        throw new Error('Refusing to package a native acceptance or driver build. Rebuild without test features.')
    }
    // Count each prefix once, even if the role or version spans reads.
    const start = Math.max(0, tail.length - prefix.length + 1)
    for (let i = bytes.indexOf(prefix, start); i >= 0; i = bytes.indexOf(prefix, i + 1)) identities += 1
    if (bytes.includes(expected)) found = true
    tail = bytes.subarray(-overlap)
  }
  if (!found || identities !== 1) throw new Error(`Missing or conflicting executable identity for ${name} ${version}.`)
  return { bytes: size, sha256: hash.digest('hex') }
}

export async function nativeInput(path, platform, name, version) {
  assertExecutableFile(path, platform)
  return { path, ...(await inspectExecutableBytes(createReadStream(path), name, version)) }
}

export async function stageNativeInput(input, target) {
  copyRegular(input.path, target, 0o755)
  if ((await fileSha256(target)) !== input.sha256)
    throw new Error(`Staged executable differs from input: ${input.path}`)
}

function assertExecutableFile(path, platform) {
  if (!existsSync(path)) throw new Error(`Missing executable: ${path}`)
  const stat = lstatSync(path)
  if (!stat.isFile()) throw new Error(`Not a regular executable: ${path}`)
  if (!stat.size) throw new Error(`Empty executable: ${path}`)
  if (platform !== 'win32') accessSync(path, constants.X_OK)
  assertExecutableHeader((offset, length) => readAt(path, offset, length), stat.size, platform, path)
}

function filterEnvironment(extra = {}) {
  const filtered = Object.fromEntries(
    Object.entries(process.env).filter(([name]) => !name.toUpperCase().includes('BYTEBITE_CODE'))
  )
  delete filtered.VITE_RELEASE_CHANNEL
  return toolEnvironment({ ...extra }, filtered)
}

function runToolChecked(name, args, { cwd = repoRoot, env = toolEnvironment(), inheritStderr = false } = {}) {
  const result = spawnSync(name, args, {
    cwd,
    env,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', inheritStderr ? 'inherit' : 'pipe'],
    maxBuffer: 512 * 1024 * 1024
  })
  if (result.error || result.status !== 0) {
    const detail = inheritStderr
      ? `${result.error ?? `exit ${result.status}`}`
      : `${result.error ?? result.stderr?.trim() ?? `exit ${result.status}`}`
    throw new Error(`${name} ${args.join(' ')} failed: ${detail}`)
  }
  return result
}

const toolOutput = (name, args, options = {}) => runToolChecked(name, args, options).stdout.trim()

function copyRegular(source, target, mode) {
  if (!existsSync(source)) throw new Error(`Missing package input: ${source}`)
  if (!lstatSync(source).isFile()) throw new Error(`Package input is not a regular file: ${source}`)
  mkdirSync(dirname(target), { recursive: true })
  copyFileSync(source, target)
  chmodSync(target, mode)
}

function walkFiles(root) {
  const files = []
  const visit = (directory) => {
    for (const name of readdirSync(directory).sort()) {
      const full = join(directory, name)
      const stat = lstatSync(full)
      if (stat.isDirectory()) visit(full)
      else files.push(relative(root, full).split(sep).join('/'))
    }
  }
  visit(root)
  return files
}

function chmodDirectories(root, mode) {
  chmodSync(root, mode)
  for (const name of readdirSync(root)) {
    const full = join(root, name)
    if (lstatSync(full).isDirectory()) chmodDirectories(full, mode)
  }
}

function directoryBytes(root) {
  let total = 0
  const visit = (directory) => {
    for (const name of readdirSync(directory)) {
      const full = join(directory, name)
      const stat = lstatSync(full)
      if (stat.isDirectory()) visit(full)
      else total += stat.size
    }
  }
  visit(root)
  return total
}

function makeStage(prefix) {
  const target = at('target')
  mkdirSync(target, { recursive: true })
  return mkdtempSync(join(target, prefix))
}

function prepareOutputFolder() {
  const root = at(IDENTITY.outputRoot)
  const folder = join(root, new Date().toISOString().replaceAll(':', '-'))
  const relativeFolder = relative(root, folder)
  if (relativeFolder.startsWith('..') || relativeFolder.includes(`..${sep}`))
    throw new Error('Refusing to write outside artifacts/native-packages.')
  mkdirSync(folder, { recursive: true })
  return folder
}

export function packageSource(buildMode, before, after) {
  if (sourceChanged(before, after)) throw new Error('Source changed during the native build or packaging.')
  return { packagingSource: before, source: buildMode === 'cargo' ? before : null }
}

// The app, launcher and page helper share one profile in Cargo.toml.
export const NATIVE_PROFILE = 'native-release'

// Pin every role to the same host target even when Cargo has a configured
// build.target. Explicit targets use a separate output directory.
export function nativeCargoBuild(name, selection, platform = process.platform) {
  const { triple } = TARGETS[platform]
  return {
    name,
    executable: at('target', triple, NATIVE_PROFILE, platform === 'win32' ? `${name}.exe` : name),
    args: [
      'build',
      '--locked',
      '--profile',
      NATIVE_PROFILE,
      '--message-format=json-render-diagnostics',
      ...selection,
      '--bin',
      name,
      '--target',
      triple,
      '--target-dir',
      at('target')
    ]
  }
}

export function cargoExecutable(stdout, { name, executable }) {
  const binaries = stdout
    .split('\n')
    .filter(Boolean)
    .map((line) => JSON.parse(line))
    .filter(
      (item) =>
        item.reason === 'compiler-artifact' &&
        item.target.kind.includes('bin') &&
        item.target.name === name &&
        item.executable
    )
  if (binaries.length !== 1) throw new Error(`Cargo did not report exactly one executable for ${name}.`)
  if (relative(executable, binaries[0].executable) !== '')
    throw new Error(`Unexpected Cargo output for ${name}: ${binaries[0].executable}. Expected ${executable}.`)
  return binaries[0].executable
}

function buildBinary(name, selection, env) {
  const build = nativeCargoBuild(name, selection)
  const result = runToolChecked('cargo', build.args, { env, inheritStderr: true })
  return cargoExecutable(result.stdout, build)
}

function platformFiles() {
  return {
    infoPlist: at('packaging/native/Info.plist'),
    desktop: at('packaging/native/bytebite-code-native.desktop'),
    control: at('packaging/native/control'),
    entitlements: at('packaging/native/entitlements.plist'),
    pkgInfo: at('packaging/native/PKGINFO'),
    nsis: at('packaging/native/windows.nsi'),
    license: at('LICENSE'),
    notices: at('THIRD_PARTY_NOTICES.md'),
    appIcon: at('apps/desktop/src-tauri/icons/AppIcon.icns'),
    assetsCar: at('apps/desktop/src-tauri/icons/Assets.car'),
    linuxIcon: at('apps/desktop/src-tauri/icons/icon.png'),
    windowsIcon: at('apps/desktop/src-tauri/icons/icon.ico')
  }
}

async function packageMac({ output, version, inputs, startedAt }) {
  const checks = []
  const check = (name, passed, detail) => checks.push({ name, passed: Boolean(passed), detail })
  const files = platformFiles()
  const app = join(output, IDENTITY.appBundle)
  const contents = join(app, 'Contents')
  const macos = join(contents, 'MacOS')
  const resources = join(contents, 'Resources')
  mkdirSync(macos, { recursive: true })
  mkdirSync(resources, { recursive: true })
  await stageNativeInput(inputs.main, join(macos, IDENTITY.binaryName))
  await stageNativeInput(inputs.launcher, join(macos, IDENTITY.launcherName))
  copyRegular(files.appIcon, join(resources, 'AppIcon.icns'), 0o644)
  if (existsSync(files.assetsCar)) copyRegular(files.assetsCar, join(resources, 'Assets.car'), 0o644)
  copyRegular(files.license, join(resources, 'LICENSE'), 0o644)
  copyRegular(files.notices, join(resources, 'THIRD_PARTY_NOTICES.md'), 0o644)
  check(
    'copied native binary matches the packaged input before signing',
    (await fileSha256(join(macos, IDENTITY.binaryName))) === inputs.main.sha256
  )
  check(
    'copied launcher matches the packaged input before signing',
    (await fileSha256(join(macos, IDENTITY.launcherName))) === inputs.launcher.sha256
  )
  const plistPath = join(contents, 'Info.plist')
  writeFileSync(plistPath, renderInfoPlist(readFileSync(files.infoPlist, 'utf8'), { version }))
  writeFileSync(join(contents, 'PkgInfo'), 'APPL????')

  const entitlementText = readFileSync(files.entitlements, 'utf8')
  checks.push(...entitlementsChecks(entitlementText))
  const entitlementArgs = ['--entitlements', files.entitlements]
  // Each nested executable is signed separately, always with the ad-hoc identity only.
  runToolChecked('codesign', ['--force', '--sign', '-', join(macos, IDENTITY.launcherName)])
  runToolChecked('codesign', ['--force', '--sign', '-', ...entitlementArgs, join(macos, IDENTITY.binaryName)])
  runToolChecked('codesign', ['--force', '--sign', '-', ...entitlementArgs, app])

  const archive = join(output, macAppArchiveName(version))
  runToolChecked('tar', ['-czf', archive, '-C', output, IDENTITY.appBundle], {
    cwd: output,
    env: { ...toolEnvironment(), COPYFILE_DISABLE: '1' }
  })

  check('bundle was built by this run', existsSync(app) && statSync(app).mtimeMs >= startedAt, app)
  check('archive was built by this run', existsSync(archive) && statSync(archive).mtimeMs >= startedAt, archive)
  check('Info.plist is valid', spawnSync('plutil', ['-lint', plistPath], { encoding: 'utf8' }).status === 0, plistPath)
  check(
    'entitlements plist is valid',
    spawnSync('plutil', ['-lint', files.entitlements], { encoding: 'utf8' }).status === 0,
    files.entitlements
  )
  const plistValue = (key) => {
    const result = spawnSync('/usr/libexec/PlistBuddy', ['-c', `Print :${key}`, plistPath], { encoding: 'utf8' })
    return result.status === 0 ? result.stdout.trim() : undefined
  }
  const plistText = readFileSync(plistPath, 'utf8')
  const plistDump = spawnSync('plutil', ['-p', plistPath], { encoding: 'utf8' }).stdout ?? ''
  check('bundle identifier', plistValue('CFBundleIdentifier') === IDENTITY.identifier, plistValue('CFBundleIdentifier'))
  check(
    'bundle display name',
    plistValue('CFBundleDisplayName') === IDENTITY.displayName,
    plistValue('CFBundleDisplayName')
  )
  check('bundle name', plistValue('CFBundleName') === IDENTITY.displayName, plistValue('CFBundleName'))
  check('bundle executable', plistValue('CFBundleExecutable') === IDENTITY.binaryName, plistValue('CFBundleExecutable'))
  check(
    'bundle version',
    plistValue('CFBundleShortVersionString') === version,
    plistValue('CFBundleShortVersionString')
  )
  check('bundle channel is test', plistValue('ByteBiteChannel') === IDENTITY.channel, plistValue('ByteBiteChannel'))
  check(
    'automatic updates are disabled',
    plistValue('ByteBiteAutoUpdate') === 'false',
    plistValue('ByteBiteAutoUpdate')
  )
  check(
    'Info.plist has no update feed',
    !/SUFeedURL|Sparkle|SUScheduledCheckInterval/i.test(plistDump) && !/@[A-Z_]+@/.test(plistText)
  )
  const verify = spawnSync('codesign', ['--verify', '--deep', '--strict', '--verbose=2', app], {
    encoding: 'utf8'
  })
  check('ad-hoc signature verifies', verify.status === 0, verify.stderr.trim())
  for (const [label, target] of [
    ['app bundle', app],
    [IDENTITY.binaryName, join(macos, IDENTITY.binaryName)],
    [IDENTITY.launcherName, join(macos, IDENTITY.launcherName)]
  ]) {
    const signed = spawnSync('codesign', ['-dvv', target], { encoding: 'utf8' })
    check(
      `${label} is ad-hoc signed only`,
      signed.status === 0 && signed.stderr.includes('Signature=adhoc') && !/^Authority=/m.test(signed.stderr),
      signed.stderr
        .split('\n')
        .filter(
          (line) => line.startsWith('Signature=') || line.startsWith('Identifier=') || line.startsWith('Authority=')
        )
        .join('; ')
    )
  }
  const signedEntitlements = spawnSync('codesign', ['-d', '--entitlements', ':-', app], {
    encoding: 'utf8'
  })
  const entitlementOutput = `${signedEntitlements.stdout ?? ''}\n${signedEntitlements.stderr ?? ''}`
  check('app carries no extra entitlements', !/com\.apple\.security\./.test(entitlementOutput), entitlementOutput)
  const appFiles = walkFiles(app)
  const allowed = [
    /^Contents\/Info\.plist$/,
    /^Contents\/PkgInfo$/,
    new RegExp(`^Contents/MacOS/${IDENTITY.binaryName}$`),
    new RegExp(`^Contents/MacOS/${IDENTITY.launcherName}$`),
    /^Contents\/Resources\/(AppIcon\.icns|Assets\.car|LICENSE|THIRD_PARTY_NOTICES\.md)$/,
    /^Contents\/_CodeSignature\/CodeResources$/
  ]
  const unexpected = appFiles.filter((file) => !allowed.some((pattern) => pattern.test(file)))
  check('bundle files match the allowlist', unexpected.length === 0, unexpected)
  for (const required of [
    'Contents/Info.plist',
    `Contents/MacOS/${IDENTITY.binaryName}`,
    `Contents/MacOS/${IDENTITY.launcherName}`,
    'Contents/Resources/AppIcon.icns',
    'Contents/Resources/LICENSE',
    'Contents/Resources/THIRD_PARTY_NOTICES.md'
  ])
    check(`bundle contains ${required}`, appFiles.includes(required))
  for (const [resource, source] of [
    ['LICENSE', files.license],
    ['THIRD_PARTY_NOTICES.md', files.notices]
  ]) {
    const packaged = join(resources, resource)
    check(
      `bundle ${resource} matches the source`,
      existsSync(packaged) && (await fileSha256(packaged)) === (await fileSha256(source))
    )
  }
  check(
    'bundle icon matches the source',
    existsSync(join(resources, 'AppIcon.icns')) &&
      (await fileSha256(join(resources, 'AppIcon.icns'))) === (await fileSha256(files.appIcon))
  )
  const archiveListing = toolOutput('tar', ['-tzf', archive], { env: toolEnvironment() }).split('\n').filter(Boolean)
  const prefix = `${IDENTITY.appBundle}/`
  check(
    'archive contains only the native app',
    archiveListing.every((entry) => entry.startsWith(prefix)),
    archiveListing.slice(0, 5)
  )
  for (const required of [
    'Contents/Info.plist',
    `Contents/MacOS/${IDENTITY.binaryName}`,
    `Contents/MacOS/${IDENTITY.launcherName}`,
    'Contents/Resources/AppIcon.icns',
    'Contents/Resources/LICENSE',
    'Contents/Resources/THIRD_PARTY_NOTICES.md'
  ])
    check(`archive contains ${required}`, archiveListing.includes(prefix + required))
  for (const resource of ['Info.plist', 'Resources/LICENSE', 'Resources/THIRD_PARTY_NOTICES.md']) {
    const fromArchive = spawnSync('tar', ['-xzOf', archive, `${prefix}Contents/${resource}`], {
      maxBuffer: 64 * 1024 * 1024
    })
    const digest = fromArchive.status === 0 ? createHash('sha256').update(fromArchive.stdout).digest('hex') : undefined
    const onDisk = await fileSha256(join(contents, resource))
    check(`archive ${resource} matches the app`, digest === onDisk)
  }
  // codesign rewrites the Mach-O signature, so compare the archived signed copy to the signed app copy.
  for (const executable of [IDENTITY.binaryName, IDENTITY.launcherName]) {
    const fromArchive = spawnSync('tar', ['-xzOf', archive, `${prefix}Contents/MacOS/${executable}`], {
      maxBuffer: 512 * 1024 * 1024
    })
    const digest = fromArchive.status === 0 ? createHash('sha256').update(fromArchive.stdout).digest('hex') : undefined
    check(
      `archive ${executable} matches the signed app`,
      digest !== undefined && digest === (await fileSha256(join(macos, executable)))
    )
  }
  return { checks, artifacts: [{ path: archive, format: 'app-tar-gz' }], extra: { app } }
}

function findMakensis(explicit) {
  const candidates = []
  if (explicit) {
    const path = resolve(explicit)
    if (!existsSync(path) || !lstatSync(path).isFile()) throw new Error(`makensis was not found at ${path}.`)
    candidates.push(path)
  }
  if (process.env.MAKENSIS) candidates.push(process.env.MAKENSIS)
  const where = spawnSync('where.exe', ['makensis'], { encoding: 'utf8' })
  if (where.status === 0)
    candidates.push(
      ...where.stdout
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter(Boolean)
    )
  if (process.env.LOCALAPPDATA) candidates.push(join(process.env.LOCALAPPDATA, 'tauri', 'NSIS', 'makensis.exe'))
  if (process.env['ProgramFiles(x86)']) candidates.push(join(process.env['ProgramFiles(x86)'], 'NSIS', 'makensis.exe'))
  if (process.env.ProgramFiles) candidates.push(join(process.env.ProgramFiles, 'NSIS', 'makensis.exe'))
  for (const candidate of candidates) {
    if (existsSync(candidate) && lstatSync(candidate).isFile()) return candidate
  }
  throw new Error(
    'makensis was not found. Install NSIS or pass --makensis <path> (Tauri caches NSIS under %LOCALAPPDATA%\\tauri\\NSIS).'
  )
}

async function packageWindows({ output, version, inputs, startedAt, makensis }) {
  const checks = []
  const check = (name, passed, detail) => checks.push({ name, passed: Boolean(passed), detail })
  const files = platformFiles()
  const stage = makeStage('native-windows-')
  try {
    const stagedBinary = join(stage, windowsMainBinaryName())
    await stageNativeInput(inputs.main, stagedBinary)
    copyRegular(files.license, join(stage, 'LICENSE'), 0o644)
    copyRegular(files.notices, join(stage, 'THIRD_PARTY_NOTICES.md'), 0o644)
    if (!existsSync(files.windowsIcon)) throw new Error(`Missing Windows icon: ${files.windowsIcon}`)
    const outfile = join(output, windowsInstallerName(version))
    rmSync(outfile, { force: true })
    const scriptText = renderNsisScript(readFileSync(files.nsis, 'utf8'), {
      version,
      displayName: IDENTITY.displayName,
      mainBinaryName: windowsMainBinaryName(),
      identifier: IDENTITY.identifier,
      outfile,
      mainBinary: stagedBinary,
      license: join(stage, 'LICENSE'),
      notices: join(stage, 'THIRD_PARTY_NOTICES.md'),
      icon: files.windowsIcon
    })
    const contract = validateNsisScript(scriptText, {
      version,
      displayName: IDENTITY.displayName,
      identifier: IDENTITY.identifier,
      mainBinaryName: windowsMainBinaryName(),
      mainBinary: stagedBinary,
      installedFiles: ['LICENSE', 'THIRD_PARTY_NOTICES.md'],
      outfile
    })
    checks.push(...contract)
    const failed = contract.filter((entry) => !entry.passed)
    if (failed.length)
      throw new Error(`Generated NSIS script failed checks: ${failed.map((entry) => entry.name).join(', ')}`)
    const scriptPath = join(stage, 'installer.nsi')
    writeFileSync(scriptPath, scriptText)
    const compiler = findMakensis(makensis)
    runToolChecked(compiler, ['/V2', scriptPath], { cwd: stage, env: toolEnvironment() })
    writeFileSync(join(output, 'native-installer.nsi'), scriptText)
    check('installer was built by this run', existsSync(outfile) && statSync(outfile).mtimeMs >= startedAt, outfile)
    if (existsSync(outfile)) {
      const bytes = readAt(outfile, 0, 64)
      check('installer is a PE executable', bytes[0] === 0x4d && bytes[1] === 0x5a, outfile)
    }
    check('staged executable matches the packaged input', (await fileSha256(stagedBinary)) === inputs.main.sha256)
    check(
      'Windows package ships no launcher',
      !walkFiles(stage).some((file) => file.toLowerCase().includes(IDENTITY.launcherName))
    )
    check(
      'packaged LICENSE matches the source',
      (await fileSha256(join(stage, 'LICENSE'))) === (await fileSha256(files.license))
    )
    check(
      'packaged notices match the source',
      (await fileSha256(join(stage, 'THIRD_PARTY_NOTICES.md'))) === (await fileSha256(files.notices))
    )
    return {
      checks,
      artifacts: [{ path: outfile, format: 'nsis-exe' }],
      extra: { script: join(output, 'native-installer.nsi') }
    }
  } finally {
    rmSync(stage, { recursive: true, force: true })
  }
}

function hasZstdCli() {
  return spawnSync('zstd', ['--version'], { encoding: 'utf8' }).status === 0
}

function compressZstd(tarPath, outPath, zstdCli) {
  rmSync(outPath, { force: true })
  if (zstdCli) {
    runToolChecked('zstd', ['-q', '-f', tarPath, '-o', outPath])
    return 'zstd'
  }
  if (typeof zlib.zstdCompressSync !== 'function')
    throw new Error(
      'zstd is not on PATH and this Node version has no zstd compressor. Install zstd or use --format deb.'
    )
  writeFileSync(outPath, zlib.zstdCompressSync(readFileSync(tarPath)))
  return 'node-zlib'
}

function decompressZstd(archivePath, tarPath, zstdCli) {
  if (zstdCli) {
    runToolChecked('zstd', ['-q', '-d', '-f', archivePath, '-o', tarPath])
    return 'zstd'
  }
  if (typeof zlib.zstdDecompressSync !== 'function')
    throw new Error('zstd is not on PATH and this Node version has no zstd decompressor. Install zstd.')
  writeFileSync(tarPath, zlib.zstdDecompressSync(readFileSync(archivePath)))
  return 'node-zlib'
}

function readNeededLibraries(binaryPath) {
  const output = runToolChecked('readelf', ['-d', binaryPath], {
    env: { ...toolEnvironment(), LC_ALL: 'C' }
  }).stdout
  const libraries = [...output.matchAll(/\(NEEDED\)\s+Shared library: \[([^\]]+)\]/g)].map((match) => match[1])
  if (!libraries.length) throw new Error(`No dynamic dependencies reported for ${binaryPath}.`)
  return libraries
}

function linuxDepends(binaries, format) {
  const libraries = binaries.flatMap(readNeededLibraries)
  const override = format === 'arch' ? process.env.NATIVE_PACKAGE_ARCH_DEPENDS : process.env.NATIVE_PACKAGE_DEB_DEPENDS
  if (override) {
    const depends = override
      .split(format === 'arch' ? /[\s,]+/ : ',')
      .map((item) => item.trim())
      .filter(Boolean)
    return { depends, warnings: [] }
  }
  const resolved = linuxDependsForLibraries(libraries, format)
  if (resolved.unknown.length) throw new Error(`Unmapped shared libraries (${format}): ${resolved.unknown.join(', ')}`)
  return { depends: resolved.depends, warnings: [] }
}

const LINUX_BIN = `usr/lib/${IDENTITY.binaryName}/${IDENTITY.binaryName}`
const LINUX_LAUNCHER = `usr/lib/${IDENTITY.binaryName}/${IDENTITY.launcherName}`
const LINUX_PAGE = `usr/lib/${IDENTITY.binaryName}/${IDENTITY.pageHelperName}`
const LINUX_LINK = `usr/bin/${IDENTITY.binaryName}`
const LINUX_DESKTOP = `usr/share/applications/${IDENTITY.desktopFile}`
const LINUX_ICON = `usr/share/icons/hicolor/256x256/apps/${IDENTITY.iconName}`

export function linuxAllowedPaths(kind) {
  const docs =
    kind === 'deb'
      ? [
          `usr/share/doc/${IDENTITY.packageName}/LICENSE`,
          `usr/share/doc/${IDENTITY.packageName}/THIRD_PARTY_NOTICES.md`,
          `usr/share/doc/${IDENTITY.packageName}/copyright`
        ]
      : [
          `usr/share/licenses/${IDENTITY.packageName}/LICENSE`,
          `usr/share/licenses/${IDENTITY.packageName}/THIRD_PARTY_NOTICES.md`
        ]
  return [LINUX_LINK, LINUX_BIN, LINUX_LAUNCHER, LINUX_PAGE, LINUX_DESKTOP, LINUX_ICON, ...docs]
}

async function stageLinuxRoot(root, kind, inputs) {
  if (!inputs.page) throw new Error(`Linux packaging requires ${IDENTITY.pageHelperName}.`)
  const files = platformFiles()
  const libDir = join(root, 'usr', 'lib', IDENTITY.binaryName)
  mkdirSync(libDir, { recursive: true })
  await stageNativeInput(inputs.main, join(root, LINUX_BIN))
  await stageNativeInput(inputs.launcher, join(root, LINUX_LAUNCHER))
  await stageNativeInput(inputs.page, join(root, LINUX_PAGE))
  mkdirSync(join(root, 'usr', 'bin'), { recursive: true })
  symlinkSync(`../lib/${IDENTITY.binaryName}/${IDENTITY.binaryName}`, join(root, LINUX_LINK))
  copyRegular(files.desktop, join(root, LINUX_DESKTOP), 0o644)
  copyRegular(files.linuxIcon, join(root, LINUX_ICON), 0o644)
  if (kind === 'deb') {
    const docDir = join(root, 'usr', 'share', 'doc', IDENTITY.packageName)
    mkdirSync(docDir, { recursive: true })
    copyRegular(files.license, join(docDir, 'LICENSE'), 0o644)
    copyRegular(files.notices, join(docDir, 'THIRD_PARTY_NOTICES.md'), 0o644)
    copyRegular(files.license, join(docDir, 'copyright'), 0o644)
  } else {
    const licenseDir = join(root, 'usr', 'share', 'licenses', IDENTITY.packageName)
    mkdirSync(licenseDir, { recursive: true })
    copyRegular(files.license, join(licenseDir, 'LICENSE'), 0o644)
    copyRegular(files.notices, join(licenseDir, 'THIRD_PARTY_NOTICES.md'), 0o644)
  }
  chmodDirectories(root, 0o755)
}

async function validateLinuxRoot(root, kind, inputs) {
  const checks = []
  const check = (name, passed, detail) => checks.push({ name, passed: Boolean(passed), detail })
  const files = platformFiles()
  const allowed = linuxAllowedPaths(kind)
  const present = walkFiles(root).filter((file) => !file.startsWith('DEBIAN/') && file !== '.PKGINFO')
  const unexpected = present.filter((file) => !allowed.includes(file))
  const missing = allowed.filter((file) => !present.includes(file))
  check('installed files match the allowlist', unexpected.length === 0 && missing.length === 0, {
    present,
    unexpected,
    missing
  })
  check(
    'installed files stay under /usr',
    present.every((file) => file.startsWith('usr/')),
    present
  )
  check(
    'page helper is present in the private test directory',
    present.includes(LINUX_PAGE) &&
      !present.includes(`usr/bin/${IDENTITY.pageHelperName}`) &&
      existsSync(join(root, LINUX_PAGE)) &&
      lstatSync(join(root, LINUX_PAGE)).isFile(),
    LINUX_PAGE
  )
  const linkPath = join(root, LINUX_LINK)
  const linkStat = existsSync(linkPath) ? lstatSync(linkPath) : undefined
  check(
    'executable symlink points into the private test directory',
    linkStat?.isSymbolicLink() && readlinkSync(linkPath) === `../lib/${IDENTITY.binaryName}/${IDENTITY.binaryName}`,
    linkStat?.isSymbolicLink() ? readlinkSync(linkPath) : 'not a symlink'
  )
  check(
    'production paths are not replaced',
    !present.some(
      (file) =>
        file === 'usr/bin/bytebite-code' ||
        file === 'usr/bin/bytebite-code-launcher' ||
        file.startsWith('usr/lib/bytebite-code/') ||
        file.startsWith('usr/share/licenses/bytebite-code/') ||
        file.startsWith('usr/share/doc/bytebite-code/')
    ),
    present
  )
  for (const [file, mode] of [
    [LINUX_BIN, 0o755],
    [LINUX_LAUNCHER, 0o755],
    [LINUX_PAGE, 0o755],
    [LINUX_DESKTOP, 0o644],
    [LINUX_ICON, 0o644]
  ])
    check(
      `${file} has mode ${mode.toString(8)}`,
      existsSync(join(root, file)) && (lstatSync(join(root, file)).mode & 0o777) === mode
    )
  check(
    'native binary matches the packaged input',
    existsSync(join(root, LINUX_BIN)) && (await fileSha256(join(root, LINUX_BIN))) === inputs.main.sha256
  )
  check(
    'launcher matches the packaged input',
    existsSync(join(root, LINUX_LAUNCHER)) && (await fileSha256(join(root, LINUX_LAUNCHER))) === inputs.launcher.sha256
  )
  check(
    'page helper matches the packaged input',
    Boolean(inputs.page) &&
      existsSync(join(root, LINUX_PAGE)) &&
      (await fileSha256(join(root, LINUX_PAGE))) === inputs.page.sha256
  )
  check(
    'desktop entry matches the template',
    existsSync(join(root, LINUX_DESKTOP)) &&
      (await fileSha256(join(root, LINUX_DESKTOP))) === (await fileSha256(files.desktop))
  )
  if (existsSync(join(root, LINUX_DESKTOP)))
    checks.push(...desktopEntryChecks(readFileSync(join(root, LINUX_DESKTOP), 'utf8')))
  check(
    'icon matches the source',
    existsSync(join(root, LINUX_ICON)) &&
      (await fileSha256(join(root, LINUX_ICON))) === (await fileSha256(files.linuxIcon))
  )
  for (const [file, source] of [
    [`usr/share/${kind === 'deb' ? 'doc' : 'licenses'}/${IDENTITY.packageName}/LICENSE`, files.license],
    [`usr/share/${kind === 'deb' ? 'doc' : 'licenses'}/${IDENTITY.packageName}/THIRD_PARTY_NOTICES.md`, files.notices]
  ])
    check(
      `${basename(file)} matches the source`,
      existsSync(join(root, file)) && (await fileSha256(join(root, file))) === (await fileSha256(source))
    )
  if (kind === 'deb')
    check(
      'Debian copyright matches the license',
      existsSync(join(root, `usr/share/doc/${IDENTITY.packageName}/copyright`)) &&
        (await fileSha256(join(root, `usr/share/doc/${IDENTITY.packageName}/copyright`))) ===
          (await fileSha256(files.license))
    )
  return checks
}

async function packageDeb({ output, version, inputs, startedAt }) {
  if (!inputs.page) throw new Error(`Linux packaging requires ${IDENTITY.pageHelperName}.`)
  const checks = []
  const check = (name, passed, detail) => checks.push({ name, passed: Boolean(passed), detail })
  const files = platformFiles()
  const artifact = join(output, debPackageName(version))
  const stage = makeStage('native-deb-')
  try {
    const root = join(stage, 'root')
    mkdirSync(root, { recursive: true })
    await stageLinuxRoot(root, 'deb', inputs)
    const depends = linuxDepends(
      [LINUX_BIN, LINUX_LAUNCHER, LINUX_PAGE].map((file) => join(root, file)),
      'deb'
    )
    const control = renderDebianControl(readFileSync(files.control, 'utf8'), {
      packageName: IDENTITY.packageName,
      version: debianVersion(version),
      installedSize: Math.ceil(directoryBytes(root) / 1024),
      depends: depends.depends
    })
    mkdirSync(join(root, 'DEBIAN'), { recursive: true })
    writeFileSync(join(root, 'DEBIAN', 'control'), control)
    chmodSync(join(root, 'DEBIAN'), 0o755)
    chmodSync(join(root, 'DEBIAN', 'control'), 0o644)
    rmSync(artifact, { force: true })
    runToolChecked('dpkg-deb', ['--build', '--root-owner-group', root, artifact])
    check(
      'Debian package was built by this run',
      existsSync(artifact) && statSync(artifact).mtimeMs >= startedAt,
      artifact
    )
    const field = (name) => {
      const result = spawnSync('dpkg-deb', ['--field', artifact, name], { encoding: 'utf8' })
      return result.status === 0 ? result.stdout.trim() : undefined
    }
    check('Debian package name', field('Package') === IDENTITY.packageName, field('Package'))
    check('Debian package name is distinct from production', field('Package') !== 'bytebite-code', field('Package'))
    check('Debian package version', field('Version') === debianVersion(version), field('Version'))
    check('Debian architecture is amd64', field('Architecture') === 'amd64', field('Architecture'))
    check('Debian maintainer is set', Boolean(field('Maintainer')), field('Maintainer'))
    const controlText = readFileSync(join(root, 'DEBIAN', 'control'), 'utf8')
    check('Debian package has no replacement relation', !/^(Replaces|Conflicts):/m.test(controlText))
    const dependsField = (field('Depends') ?? '').replace(/\s+/g, ' ')
    check('Debian dependencies are declared', dependsField === depends.depends.join(', '), dependsField)
    check(
      'Debian package declares bwrap, Xvfb and WebKitGTK 4.1',
      ['bubblewrap', 'xvfb', 'libwebkit2gtk-4.1-0'].every((dependency) => depends.depends.includes(dependency)),
      depends.depends.filter((dependency) => /bubblewrap|xvfb|webkit2gtk/.test(dependency))
    )
    check(
      'Debian package describes the test channel',
      /test build/i.test(field('Description') ?? '') &&
        /no automatic updates|does not perform automatic updates/i.test(field('Description') ?? ''),
      field('Description')
    )
    const extracted = join(stage, 'extracted')
    mkdirSync(extracted)
    runToolChecked('dpkg-deb', ['--raw-extract', artifact, extracted])
    checks.push(...(await validateLinuxRoot(extracted, 'deb', inputs)))
    check('Debian control matches this build', readFileSync(join(extracted, 'DEBIAN', 'control'), 'utf8') === control)
    return {
      checks,
      artifacts: [{ path: artifact, format: 'deb' }],
      extra: { warnings: depends.warnings, depends: depends.depends }
    }
  } finally {
    rmSync(stage, { recursive: true, force: true })
  }
}

export function invalidArchModes(details) {
  return details.filter((line) => {
    const parts = line.trim().split(/\s+/)
    const path = parts[5]?.replace(/^\.\//, '')
    const mode = parts[0]
    if (!path) return true
    if (path.endsWith('/')) return !mode.startsWith('d')
    if (path === LINUX_LINK) return !mode.startsWith('l')
    if (path === LINUX_BIN || path === LINUX_LAUNCHER || path === LINUX_PAGE) return mode !== '-rwxr-xr-x'
    return mode !== '-rw-r--r--'
  })
}

async function packageArch({ output, version, inputs, startedAt }) {
  if (!inputs.page) throw new Error(`Linux packaging requires ${IDENTITY.pageHelperName}.`)
  const checks = []
  const check = (name, passed, detail) => checks.push({ name, passed: Boolean(passed), detail })
  const files = platformFiles()
  const artifact = join(output, archPackageName(version))
  const stage = makeStage('native-arch-')
  try {
    const root = join(stage, 'root')
    mkdirSync(root, { recursive: true })
    await stageLinuxRoot(root, 'arch', inputs)
    const depends = linuxDepends(
      [LINUX_BIN, LINUX_LAUNCHER, LINUX_PAGE].map((file) => join(root, file)),
      'arch'
    )
    const pkgver = `${archVersion(version)}-1`
    writeFileSync(
      join(root, '.PKGINFO'),
      renderPkgInfo(readFileSync(files.pkgInfo, 'utf8'), {
        packageName: IDENTITY.packageName,
        pkgver,
        builddate: Math.floor(Date.now() / 1000),
        size: directoryBytes(root),
        depends: depends.depends
      })
    )
    chmodSync(join(root, '.PKGINFO'), 0o644)
    const tarPath = join(stage, 'package.tar')
    runToolChecked('tar', ['-cf', tarPath, '--owner=0', '--group=0', '--numeric-owner', '-C', root, '.PKGINFO', 'usr'])
    const zstdCli = hasZstdCli()
    const compressor = compressZstd(tarPath, artifact, zstdCli)
    check(
      'Arch package was built by this run',
      existsSync(artifact) && statSync(artifact).mtimeMs >= startedAt,
      artifact
    )
    const inspectTar = join(stage, 'inspect.tar')
    decompressZstd(artifact, inspectTar, zstdCli)
    const entries = toolOutput('tar', ['-tf', inspectTar]).split('\n').filter(Boolean)
    const allowed = linuxAllowedPaths('arch')
    const allowedDirs = new Set(['.', './'])
    for (const file of ['.PKGINFO', ...allowed]) {
      const parts = file.split('/')
      for (let i = 1; i < parts.length; i += 1) allowedDirs.add(`${parts.slice(0, i).join('/')}/`)
    }
    const fileEntries = entries.filter((entry) => !entry.endsWith('/'))
    const unexpectedEntries = entries.filter((entry) => {
      const normalized = entry.startsWith('./') ? entry.slice(2) : entry
      if (normalized === '.PKGINFO') return false
      if (entry.endsWith('/')) return !allowedDirs.has(normalized)
      return !allowed.includes(normalized)
    })
    const missingEntries = allowed.filter((file) => !fileEntries.includes(file))
    check('Arch package entries match the allowlist', unexpectedEntries.length === 0 && missingEntries.length === 0, {
      unexpectedEntries,
      missingEntries
    })
    const tarEnv = { ...toolEnvironment(), LC_ALL: 'C' }
    const details = toolOutput('tar', ['--numeric-owner', '-tvf', inspectTar], { env: tarEnv })
      .split('\n')
      .filter(Boolean)
    const badOwners = details.filter((line) => {
      const parts = line.trim().split(/\s+/)
      return parts[1] !== '0/0'
    })
    check('Arch package entries are owned by root', badOwners.length === 0, badOwners)
    const badModes = invalidArchModes(details)
    check('Arch package entry modes are correct', badModes.length === 0, badModes)
    const extracted = join(stage, 'extracted')
    mkdirSync(extracted)
    runToolChecked('tar', ['-xpf', inspectTar, '-C', extracted])
    checks.push(...(await validateLinuxRoot(extracted, 'arch', inputs)))
    const pkgInfoText = readFileSync(join(extracted, '.PKGINFO'), 'utf8')
    checks.push(
      ...validatePkgInfo(pkgInfoText, { packageName: IDENTITY.packageName, version, depends: depends.depends })
    )
    check('Arch package base is distinct from production', !/^pkgbase = bytebite-code$/m.test(pkgInfoText))
    check(
      'Arch package declares bwrap, Xvfb and WebKitGTK 4.1',
      ['bubblewrap', 'xorg-server-xvfb', 'webkit2gtk-4.1'].every((dependency) => depends.depends.includes(dependency)),
      depends.depends.filter((dependency) => /bubblewrap|xvfb|webkit2gtk/.test(dependency))
    )
    return {
      checks,
      artifacts: [{ path: artifact, format: 'arch-pkg-tar-zst' }],
      extra: { warnings: depends.warnings, depends: depends.depends, compressor }
    }
  } finally {
    rmSync(stage, { recursive: true, force: true })
  }
}

async function packageLinux({ output, version, inputs, startedAt, format }) {
  const formats = format === 'all' ? ['deb', 'arch'] : [format]
  const checks = []
  const artifacts = []
  const extras = {}
  if (formats.includes('deb')) {
    const deb = await packageDeb({ output, version, inputs, startedAt })
    checks.push(...deb.checks)
    artifacts.push(...deb.artifacts)
    extras.deb = deb.extra
  }
  if (formats.includes('arch')) {
    const arch = await packageArch({ output, version, inputs, startedAt })
    checks.push(...arch.checks)
    artifacts.push(...arch.artifacts)
    extras.arch = arch.extra
  }
  return { checks, artifacts, extra: extras }
}

async function finish({ output, artifacts, checks, recordBase, extra = {} }) {
  const entries = []
  for (const artifact of artifacts) {
    const sha256 = await fileSha256(artifact.path)
    const stats = statSync(artifact.path)
    entries.push({
      name: basename(artifact.path),
      format: artifact.format,
      path: artifact.path,
      bytes: stats.size,
      sha256
    })
    checks.push({
      name: `artifact is a distinct native test package: ${basename(artifact.path)}`,
      passed: /native/i.test(basename(artifact.path)) && /test/i.test(basename(artifact.path)),
      detail: basename(artifact.path)
    })
  }
  const provenance = packageSource(recordBase.buildMode, recordBase.packagingSource, sourceIdentity())
  const sums = sha256Sums(entries.map((entry) => ({ sha256: entry.sha256, name: entry.name })))
  writeFileSync(join(output, 'SHA256SUMS'), sums)
  checks.push({
    name: 'SHA256SUMS lists every artifact',
    passed: entries.every((entry) => sums.includes(`${entry.sha256}  ${entry.name}\n`)),
    detail: entries.map((entry) => entry.name)
  })
  const record = {
    ...recordBase,
    ...provenance,
    artifacts: entries,
    sha256sums: sums,
    checks,
    ...extra
  }
  writeFileSync(join(output, 'package.json'), JSON.stringify(record, null, 2))
  for (const { name, passed } of checks) console.log(`  ${passed ? 'passed' : 'FAILED'}  ${name}`)
  const failed = checks.filter((entry) => !entry.passed)
  console.log(`\n${checks.length - failed.length} of ${checks.length} native package checks passed. ${output}`)
  if (!record.source) console.log('Warning: the source revision of prebuilt executables is unknown.')
  if (record.packagingSource.uncommittedFiles)
    console.log('Warning: the tree had uncommitted changes. The package does not describe one commit.')
  for (const entry of entries) console.log(`${entry.sha256}  ${entry.path}`)
  if (failed.length) process.exitCode = 1
}

async function main() {
  const cwd = process.cwd()
  const options = nativePackageOptions(process.argv.slice(2))
  if (options.help) {
    console.log(USAGE)
    return
  }
  if (options.built) options.built = resolve(cwd, options.built)
  if (options.builtLauncher) options.builtLauncher = resolve(cwd, options.builtLauncher)
  if (options.builtPage) options.builtPage = resolve(cwd, options.builtPage)
  if (options.makensis) options.makensis = resolve(cwd, options.makensis)
  process.chdir(repoRoot)

  const platform = process.platform
  const target = TARGETS[platform]
  if (!target) throw new Error('Native test packages are built on macOS arm64, Windows x64 or Linux x64.')
  if (process.arch !== target.arch)
    throw new Error(`Native test packages target ${target.triple}; this Node runs ${process.platform}/${process.arch}.`)
  if (platform === 'win32' && options.builtLauncher) throw new Error('Windows packages ship no launcher.')
  if (!options.built) {
    const rustc = spawnSync('rustc', ['-vV'], { encoding: 'utf8', env: toolEnvironment() })
    if (rustc.status !== 0) throw new Error(`rustc -vV failed: ${rustc.error ?? rustc.stderr}`)
    const host = /host: (\S+)/.exec(rustc.stdout)?.[1]
    if (host !== target.triple)
      throw new Error(`This package targets ${target.triple}; rustc builds for ${host ?? 'an unknown host'}.`)
  }

  const packagingSource = sourceIdentity()
  const version = readNativeVersion()
  const env = filterEnvironment()
  const startedAt = Date.now()
  const buildMode = options.built ? 'built' : 'cargo'
  const binaryPath = assertNativeMainBinaryPath(
    options.built ?? buildBinary(IDENTITY.binaryName, ['--manifest-path', at('apps/native/Cargo.toml')], env)
  )
  const inputs = { main: await nativeInput(binaryPath, platform, IDENTITY.binaryName, version) }
  if (platform !== 'win32') {
    const launcherPath = options.built
      ? options.builtLauncher
      : buildBinary(IDENTITY.launcherName, ['-p', 'bytebite-code-runtime'], env)
    if (resolve(launcherPath) === resolve(binaryPath))
      throw new Error('The native executable and launcher must be different files.')
    inputs.launcher = await nativeInput(launcherPath, platform, IDENTITY.launcherName, version)
  }
  if (platform === 'linux') {
    const pagePath = assertNativePageBinaryPath(
      options.built
        ? options.builtPage
        : buildBinary(IDENTITY.pageHelperName, ['--manifest-path', findPageManifest(env)], env)
    )
    if (resolve(pagePath) === resolve(binaryPath) || resolve(pagePath) === resolve(inputs.launcher.path))
      throw new Error('The native executable, launcher and page helper must be different files.')
    inputs.page = await nativeInput(pagePath, platform, IDENTITY.pageHelperName, version)
  }

  if (buildMode === 'cargo') packageSource(buildMode, packagingSource, sourceIdentity())
  const output = prepareOutputFolder()
  const context = { output, version, inputs, startedAt }
  let result
  if (platform === 'darwin') result = await packageMac(context)
  else if (platform === 'win32') result = await packageWindows({ ...context, makensis: options.makensis })
  else result = await packageLinux({ ...context, format: options.format })
  await finish({
    output,
    artifacts: result.artifacts,
    checks: result.checks,
    extra: result.extra,
    recordBase: {
      createdAt: new Date().toISOString(),
      channel: IDENTITY.channel,
      autoUpdate: false,
      identifier: IDENTITY.identifier,
      displayName: IDENTITY.displayName,
      packageName: IDENTITY.packageName,
      version,
      triple: target.triple,
      platform,
      arch: process.arch,
      buildMode,
      builtExecutable: options.built ?? null,
      pageHelper: inputs.page?.path ?? null,
      inputs,
      packagingSource
    }
  })
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  main().catch((error) => {
    console.error(error instanceof Error ? error.message : error)
    process.exitCode = 1
  })
}
