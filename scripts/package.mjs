// Builds the signed ByteBite Code.app (GEN-28) and checks it against the contents table in
// docs/archive/release-0.1.0.md. Any check that fails fails the script.
//
//   pnpm package                       sign with the one code-signing identity in the keychain
//   pnpm package --identity "<name>"   sign with a named identity
//
// The bundle lands in target/release/bundle/macos/; the record of the checks in artifacts/package/.
// See windows-package.mjs for NSIS and linux-package.mjs for a local Debian build.
import { updateBuild, stageUpdate } from './update-package.mjs'
import { execFileSync, spawnSync } from 'node:child_process'
import { copyFileSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs'
import { join, relative, resolve } from 'node:path'

const option = (name) => {
  const index = process.argv.indexOf(`--${name}`)
  return index === -1 ? undefined : process.argv[index + 1]
}
const run = (command, args, options = {}) => {
  const result = spawnSync(command, args, { stdio: 'inherit', ...options })
  if (result.status !== 0) throw new Error(`${command} ${args.join(' ')} exited with ${result.status}`)
}
const output = (command, args) => execFileSync(command, args, { encoding: 'utf8' })

const channel = option('channel')
if (process.argv.includes('--channel') && !channel) throw new Error('Specify stable or beta.')
if (process.platform === 'win32') {
  const { packageForWindows } = await import('./windows-package.mjs')
  process.exit(packageForWindows(channel))
}
if (process.platform === 'linux') {
  const { packageForLinux } = await import('./linux-package.mjs')
  await packageForLinux(channel)
  process.exit(0)
}
if (process.platform !== 'darwin') throw new Error('The package is built on macOS, Windows or Linux.')

const identity = option('identity') ?? onlySigningIdentity()
const config = JSON.parse(readFileSync('apps/desktop/src-tauri/tauri.conf.json', 'utf8'))
const packageConfig = JSON.parse(readFileSync('apps/desktop/src-tauri/tauri.package.conf.json', 'utf8'))
const source = {
  commit: output('git', ['rev-parse', 'HEAD']).trim(),
  dirty: output('git', ['status', '--porcelain']).trim().length > 0
}

// A package never carries the acceptance build's test hooks or a test switch.
const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.includes('BYTEBITE_CODE')))
env.APPLE_SIGNING_IDENTITY = identity
const updateArgs = updateBuild(channel, env, source, config.version)
const startedAt = Date.now()

const triple = /host: (\S+)/.exec(output('rustc', ['-vV']))?.[1]
if (!triple) throw new Error('rustc did not report its host triple')

run('cargo', ['build', '--locked', '--release', '-p', 'bytebite-code-runtime', '--bin', 'bytebite-code-launcher'], {
  env
})
mkdirSync('apps/desktop/src-tauri/binaries', { recursive: true })
copyFileSync(
  'target/release/bytebite-code-launcher',
  `apps/desktop/src-tauri/binaries/bytebite-code-launcher-${triple}`
)
run(
  'pnpm',
  [
    '--dir',
    'apps/desktop',
    'tauri',
    'build',
    '--config',
    'src-tauri/tauri.package.conf.json',
    ...updateArgs,
    '--bundles',
    'app',
    '--',
    '--locked'
  ],
  { env }
)

const app = resolve('target/release/bundle/macos', `${config.productName}.app`)
const checks = []
const check = (name, passed, detail) => checks.push({ name, passed: Boolean(passed), detail })

// 1. The bundle holds the app, its launcher, its icon, its notices and its signature; nothing else.
const files = walk(app).map((file) => relative(app, file))
const allowed = [
  /^Contents\/Info\.plist$/,
  /^Contents\/PkgInfo$/,
  new RegExp(`^Contents/MacOS/${escape(mainBinary())}$`),
  /^Contents\/MacOS\/bytebite-code-launcher$/,
  /^Contents\/Resources\/(AppIcon\.icns|icon\.icns|Assets\.car)$/,
  /^Contents\/Resources\/(LICENSE|THIRD_PARTY_NOTICES\.md)$/,
  /^Contents\/_CodeSignature\/CodeResources$/
]
const unexpected = files.filter((file) => !allowed.some((pattern) => pattern.test(file)))
check('bundle files match the allowlist', unexpected.length === 0, unexpected.length ? unexpected : files)
for (const required of [
  'Contents/MacOS/bytebite-code-launcher',
  'Contents/Resources/LICENSE',
  'Contents/Resources/THIRD_PARTY_NOTICES.md'
])
  check(`bundle contains ${required}`, files.includes(required))

// 2. The embedded page is the app page only, built without the acceptance hooks.
const dist = resolve('apps/desktop/dist')
const pages = walk(dist).map((file) => relative(dist, file))
check('page build has no fixture gallery', !pages.some((file) => /fixture/i.test(file)), pages)
const scripts = pages.filter((file) => file.endsWith('.js'))
const hooks = scripts.filter((file) => readFileSync(join(dist, file), 'utf8').includes('__BYTEBITE_CODE_'))
check('page scripts carry no test hooks', hooks.length === 0, hooks)
const fixtureCode = scripts.filter((file) => readFileSync(join(dist, file), 'utf8').includes('defineFixture'))
check('page scripts carry no fixture code', fixtureCode.length === 0, fixtureCode)

// 3. The executable was built without the acceptance feature.
const binary = readFileSync(join(app, 'Contents/MacOS', mainBinary()))
for (const marker of ['wdio-webdriver', 'bytebite-code-fake-provider', 'BYTEBITE_CODE_TEST_DRIVER'])
  check(`executable has no ${marker}`, !binary.includes(marker))

// 4. Identity, version and signature.
const plist = (key) =>
  output('/usr/libexec/PlistBuddy', ['-c', `Print :${key}`, join(app, 'Contents/Info.plist')]).trim()
check('bundle identifier', plist('CFBundleIdentifier') === packageConfig.identifier, plist('CFBundleIdentifier'))
check('bundle name', plist('CFBundleName') === config.productName, plist('CFBundleName'))
check('bundle version', plist('CFBundleShortVersionString') === config.version, plist('CFBundleShortVersionString'))
const verify = spawnSync('codesign', ['--verify', '--deep', '--strict', '--verbose=2', app], { encoding: 'utf8' })
check('signature verifies', verify.status === 0, verify.stderr.trim())
for (const executable of [mainBinary(), 'bytebite-code-launcher']) {
  const signed = spawnSync('codesign', ['-dvv', join(app, 'Contents/MacOS', executable)], { encoding: 'utf8' })
  check(
    `${executable} is signed by ${identity}`,
    signed.status === 0 &&
      (identity === '-' ? signed.stderr.includes('Signature=adhoc') : signed.stderr.includes(`Authority=${identity}`)),
    authority(signed.stderr)
  )
}

const record = {
  createdAt: new Date().toISOString(),
  source,
  identity,
  triple,
  app,
  version: config.version,
  checks
}
const folder = resolve('artifacts/package', record.createdAt.replaceAll(':', '-'))
mkdirSync(folder, { recursive: true })
writeFileSync(join(folder, 'package.json'), JSON.stringify(record, null, 2))

for (const { name, passed } of checks) console.log(`  ${passed ? 'passed' : 'FAILED'}  ${name}`)
const failed = checks.filter((entry) => !entry.passed)
console.log(`\n${checks.length - failed.length} of ${checks.length} package checks passed. ${folder}`)
if (source.dirty) console.log('Warning: the tree had uncommitted changes. The package does not describe one commit.')
if (failed.length) process.exit(1)
stageUpdate(record, channel, startedAt)
console.log(app)

function onlySigningIdentity() {
  const names = [
    ...output('security', ['find-identity', '-v', '-p', 'codesigning']).matchAll(/\d+\) [0-9A-F]+ "([^"]+)"/g)
  ].map((match) => match[1])
  if (names.length !== 1)
    throw new Error(`Found ${names.length} code-signing identities. Pass one with --identity "<name>".`)
  return names[0]
}

function mainBinary() {
  return readdirSync(join(app, 'Contents/MacOS')).find((name) => name !== 'bytebite-code-launcher')
}

function walk(folder) {
  return readdirSync(folder).flatMap((name) => {
    const path = join(folder, name)
    return statSync(path).isDirectory() ? walk(path) : [path]
  })
}

function escape(text) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
}

function authority(text) {
  return text
    .split('\n')
    .filter((line) => line.startsWith('Authority='))
    .join('; ')
}
