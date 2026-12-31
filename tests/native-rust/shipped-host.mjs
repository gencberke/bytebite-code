// Private copies, profiles and processes of the two shipped macOS apps. The
// installed app and the owner's profile are never opened for writing.
import assert from 'node:assert/strict'
import { execFile, execFileSync, spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { once } from 'node:events'
import { constants } from 'node:fs'
import { chmod, copyFile, cp, lstat, mkdir, readdir, readFile, realpath, writeFile } from 'node:fs/promises'
import { homedir, userInfo } from 'node:os'
import { basename, dirname, join } from 'node:path'
import { createInterface } from 'node:readline'
import { fileURLToPath } from 'node:url'
import { promisify } from 'node:util'
import { setTimeout as sleep } from 'node:timers/promises'
import { fileSha256 } from '../../scripts/process-staging.mjs'
import { privateEnvironment } from './scratch.mjs'

const run = promisify(execFile)
const text = (command, args, options) => execFileSync(command, args, { encoding: 'utf8', ...options }).trim()
const plist = (bundle, key) =>
  text('/usr/bin/plutil', ['-extract', key, 'raw', '-o', '-', join(bundle, 'Contents/Info.plist')])

// The data folder follows HOME in both apps. User defaults, notifications and
// WebKit folders follow the bundle identifier, and user defaults ignore HOME:
// the beta saves its window frame there. A private identifier keeps the
// measured copy away from the owner's.
export const clients = {
  tauri: {
    label: 'WebKit beta',
    identifier: 'dev.bytebite.code',
    measured: 'dev.bytebite.measure.webkit',
    store: 'dev.bytebite.code',
    frameKey: 'NSWindow Frame ByteBiteMain'
  },
  gpui: {
    label: 'Rust app',
    identifier: 'dev.bytebite.code.native',
    measured: 'dev.bytebite.measure.rust',
    store: 'dev.bytebite.code.native',
    marker: '.bytebite-native.lock'
  }
}

const testDrivers = ['BYTEBITE_CODE_NATIVE_RELEASE_DRIVER_V1', 'BYTEBITE_CODE_ACCEPTANCE_BACKGROUND']

/** Executable code and data, without the signature and the header that locates it. */
export function programDigest(bytes) {
  assert.equal(bytes.readUInt32LE(0), 0xfeedfacf, 'expected one 64-bit Mach-O executable')
  const commands = bytes.readUInt32LE(16)
  const body = 32 + bytes.readUInt32LE(20)
  let end
  for (let i = 0, at = 32; i < commands; i++, at += bytes.readUInt32LE(at + 4))
    if (bytes.readUInt32LE(at) === 0x1d) end = bytes.readUInt32LE(at + 8)
  assert.ok(end > body && end <= bytes.length, 'expected a code signature')
  return createHash('sha256').update(bytes.subarray(body, end)).digest('hex')
}

async function bundleSize(root) {
  let bytes = 0
  let allocatedBytes = 0
  let files = 0
  for (const name of await readdir(root, { recursive: true })) {
    const info = await lstat(join(root, name))
    if (!info.isFile()) continue
    bytes += info.size
    allocatedBytes += info.blocks * 512
    files++
  }
  return { bytes, allocatedBytes, files }
}

/** Check a shipped bundle by reading it only. */
export async function inspectBundle(client, path) {
  const { identifier, label } = clients[client]
  const bundle = await realpath(path)
  assert.ok(bundle.endsWith('.app'), 'expected an application bundle: ' + bundle)
  assert.equal(plist(bundle, 'CFBundleIdentifier'), identifier, 'not the shipped ' + label)
  const name = plist(bundle, 'CFBundleExecutable')
  const executable = join(bundle, 'Contents/MacOS', name)
  const bytes = await readFile(executable)
  for (const marker of testDrivers) assert.ok(!bytes.includes(marker), label + ' contains a test driver')
  return {
    client,
    bundle,
    name,
    version: plist(bundle, 'CFBundleShortVersionString'),
    sha256: createHash('sha256').update(bytes).digest('hex'),
    program: programDigest(bytes),
    launcherSha256: await fileSha256(join(bundle, 'Contents/MacOS/bytebite-code-launcher')),
    size: await bundleSize(bundle)
  }
}

/** Copy one bundle, change its identifier and prove that its program is unchanged. */
export async function stageBundle(app, folder) {
  const { measured } = clients[app.client]
  const bundle = join(folder, basename(app.bundle))
  await cp(app.bundle, bundle, { recursive: true, mode: constants.COPYFILE_FICLONE, verbatimSymlinks: true })
  text('/usr/bin/plutil', ['-replace', 'CFBundleIdentifier', '-string', measured, join(bundle, 'Contents/Info.plist')])
  const keep = '--preserve-metadata=entitlements,flags,runtime'
  text('/usr/bin/codesign', ['--force', '--sign', '-', '--identifier', measured, keep, bundle], { stdio: 'pipe' })
  text('/usr/bin/codesign', ['--verify', '--strict', bundle], { stdio: 'pipe' })
  const binary = join(bundle, 'Contents/MacOS', app.name)
  assert.equal(programDigest(await readFile(binary)), app.program, 'signing the copy changed its program')
  assert.equal(await fileSha256(join(dirname(binary), 'bytebite-code-launcher')), app.launcherSha256)
  return { ...app, stagedBundle: bundle, binary }
}

export async function compileTool(root) {
  // compileCounters has written the existing sampler here. Reuse all of it.
  const sampler = await readFile(join(root, 'counters.m'), 'utf8')
  const entry = 'int main(int argc, char **argv) {'
  assert.equal(sampler.split(entry).length, 2, 'the existing sampler changed its entry point')
  await writeFile(
    join(root, 'shipped-counters.m'),
    sampler.replace(entry, '__unused static int samplerMain(int argc, char **argv) {')
  )
  const here = (path) => fileURLToPath(new URL(path, import.meta.url))
  const binary = join(root, 'shipped-tool')
  const frameworks = ['AppKit', 'Carbon', 'CoreGraphics', 'Foundation', 'IOKit'].flatMap((name) => ['-framework', name])
  const include = ['-I', root, '-I', here('../native/')]
  await run('/usr/bin/xcrun', [
    'clang',
    '-fobjc-arc',
    ...include,
    ...frameworks,
    here('./shipped-tool.m'),
    '-o',
    binary
  ])
  return binary
}

export const conditions = (tool) => JSON.parse(text(tool, ['conditions']))

/** One seeded history, opened by neither app before its own launch. */
export async function seedSettings(file, live) {
  const { DatabaseSync } = await import('node:sqlite')
  const db = new DatabaseSync(file)
  try {
    const schema = db.prepare('PRAGMA user_version').get().user_version
    const settings = {
      'firstRun.completed': true,
      'providers.checkForUpdates': false,
      // The default of both apps, stated so that the system's Reduce Motion cannot differ.
      appearance: { motion: 'full' },
      // The other agents would start their own programs and read their own sign-in.
      'bytebite-code.removedProviders': ['claude', 'antigravity', 'opencode'],
      ...(live
        ? { 'bytebite-code.modelMemory': { default: { model: live.model, efforts: { [live.model]: live.effort } } } }
        : {})
    }
    const put = db.prepare('INSERT INTO settings (key, value) VALUES (?, ?)')
    for (const [key, value] of Object.entries(settings)) put.run(key, JSON.stringify(value))
    db.exec('PRAGMA wal_checkpoint(TRUNCATE)')
    return { schema, settings }
  } finally {
    db.close()
  }
}

/** A fresh home for one launch. Both apps get the same variables and files. */
export async function prepareProfile({ app, root, pristine, agent, codexHome, control, scenario }) {
  const { store: name, marker } = clients[app.client]
  const home = join(root, 'home')
  const store = join(home, 'Library/Application Support', name)
  await mkdir(dirname(store), { recursive: true, mode: 0o700 })
  await cp(pristine, store, { recursive: true, mode: constants.COPYFILE_FICLONE })
  await chmod(store, 0o700)
  if (marker) await writeFile(join(store, marker), '', { flag: 'wx', mode: 0o600 })
  const temporary = join(root, 'tmp')
  await mkdir(temporary)
  const path = [dirname(agent), '/usr/bin', '/bin', '/usr/sbin', '/sbin'].join(':')
  // Both apps ask a login shell for PATH. The private home answers with ours.
  await writeFile(join(home, '.zprofile'), 'export PATH=' + path + '\n')
  const user = userInfo().username
  const env = {
    ...(await privateEnvironment(home, temporary, { remote: true })),
    PATH: path,
    SHELL: '/bin/zsh',
    USER: user,
    LOGNAME: user,
    ...(codexHome ? { CODEX_HOME: codexHome } : {}),
    ...(control ? { BYTEBITE_CODE_CODEX_CONTROL_DIR: control, BYTEBITE_CODE_CODEX_SCENARIO: scenario } : {})
  }
  return { home, store, env, database: join(store, 'history.sqlite3') }
}

/** Give the beta the frame at which the Rust app opens by default. */
export function matchFrame(before) {
  const { visible, screen } = before
  const width = Math.min(1280, visible.width)
  const height = Math.min(850, visible.height)
  const x = visible.x + (visible.width - width) / 2
  const y = visible.y + (visible.height - height) / 2
  const frame = [x, y, width, height, screen.x, screen.y, screen.width, screen.height].join(' ') + ' '
  text('/usr/bin/defaults', ['write', clients.tauri.measured, clients.tauri.frameKey, '-string', frame])
}

/** Remove the user defaults of the measured copies, the only files outside scratch. */
export function removeMeasuredDefaults() {
  for (const { measured } of Object.values(clients)) {
    try {
      text('/usr/bin/defaults', ['delete', measured], { stdio: 'pipe' })
    } catch {
      // The domain does not exist unless its app saved something.
    }
  }
}

const personal = ['Application Support', 'WebKit', 'Caches', 'HTTPStorages', 'Logs', 'Saved Application State'].map(
  (folder) => join(homedir(), 'Library', folder, 'dev.bytebite.code')
)

export const touchesPersonalData = (paths) => paths.filter((path) => personal.some((start) => path.startsWith(start)))

/** Stop at once if a measured process has one of the owner's files open. */
export async function assertPrivate(pids, database) {
  // lsof reports an error when one of the processes has just ended.
  const { stdout } = await run('/usr/sbin/lsof', ['-w', '-Fn', '-p', pids.join(',')], { maxBuffer: 1 << 26 }).catch(
    (error) => error
  )
  const open = String(stdout ?? '')
    .split('\n')
    .filter((line) => line.startsWith('n/'))
    .map((line) => line.slice(1))
  assert.deepEqual(touchesPersonalData(open), [], 'the measured app opened the owner’s profile')
  const actual = await realpath(database)
  assert.ok(open.includes(actual), 'the measured app did not open its private history')
}

/** Refuse to start beside another copy, whose work would be measured as well. */
export function runningCopies() {
  return text('/bin/ps', ['-axo', 'pid=,comm='])
    .split('\n')
    .filter((line) => /\/(ByteBite Code|bytebite-code-(native|desktop))$/.test(line.trim()))
}

/** Time from the start request to the first window on screen, blank or not. */
export async function launch({ tool, app, profile, root }) {
  const watcher = spawn(tool, ['await-window'], { stdio: ['pipe', 'pipe', 'ignore'] })
  const lines = createInterface({ input: watcher.stdout })[Symbol.asyncIterator]()
  assert.equal((await lines.next()).value, 'ready')
  const launchAt = Date.now()
  const child = spawn(app.binary, [], { env: profile.env, cwd: root, stdio: 'ignore' })
  const exit = once(child, 'exit')
  await once(child, 'spawn')
  watcher.stdin.end(child.pid + '\n')
  const shown = lines.next().then(({ value }) => (value ? JSON.parse(value) : null))
  return { child, exit, launchAt, shown }
}

/** Quit as a person would. Force only a process that this run started. */
export async function quit({ tool, app, child, exit, startUs }) {
  if (child.exitCode !== null || child.signalCode) return 'ended early'
  const ended = (ms) => Promise.race([exit.then(() => true), sleep(ms, false)])
  await run(tool, ['quit', String(child.pid), app.binary, String(startUs)]).catch(() => {})
  if (await ended(12000)) return 'quit'
  child.kill('SIGTERM')
  if (await ended(5000)) return 'terminated'
  child.kill('SIGKILL')
  await exit
  return 'killed'
}

/** End agents left behind in this run's private folder, and nothing else. */
export function endLeftovers(root, signal = 'SIGTERM') {
  const left = text('/bin/ps', ['-axo', 'pid=,comm='])
    .split('\n')
    .map((line) => /^\s*(\d+)\s+(.*)$/.exec(line))
    .filter((match) => match && match[2].startsWith(root + '/'))
  for (const [, pid] of left) {
    try {
      process.kill(Number(pid), signal)
    } catch {
      // It ended in the meantime.
    }
  }
  return left.map(([, pid, path]) => ({ pid: Number(pid), name: basename(path) }))
}

/** Terminate leftovers in the private folder, then wait and SIGKILL any that stay. */
export async function cleanupLeftovers(root) {
  const ended = endLeftovers(root, 'SIGTERM')
  if (!ended.length) return ended
  for (const deadline = Date.now() + 2000; Date.now() < deadline; await sleep(100)) {
    const remaining = text('/bin/ps', ['-axo', 'pid=,comm='])
      .split('\n')
      .map((line) => /^\s*(\d+)\s+(.*)$/.exec(line))
      .filter((match) => match && match[2].startsWith(root + '/'))
    if (!remaining.length) return ended
  }
  endLeftovers(root, 'SIGKILL')
  await sleep(200)
  return ended
}

/** Put the agent in the private folder, where its processes can be recognised. */
export async function stageAgent(folder, { scripted, codex }) {
  const bin = join(folder, 'bin')
  if (scripted) {
    await mkdir(bin, { recursive: true })
    await copyFile(scripted, join(bin, 'codex'), constants.COPYFILE_FICLONE)
    return { path: join(bin, 'codex'), sha256: await fileSha256(join(bin, 'codex')) }
  }
  // The installed program and its resources, without any setting or sign-in.
  const program = await realpath(codex)
  const release = dirname(dirname(program))
  const manifest = await lstat(join(release, 'codex-package.json')).catch(() => null)
  assert.ok(manifest?.isFile() && basename(dirname(program)) === 'bin', 'expected a standalone Codex package')
  await cp(release, folder, { recursive: true, mode: constants.COPYFILE_FICLONE, verbatimSymlinks: true })
  const path = join(bin, 'codex')
  return { path, sha256: await fileSha256(path), version: text(path, ['--version'], { env: { HOME: folder } }) }
}
