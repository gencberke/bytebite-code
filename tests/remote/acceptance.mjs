// After building the scripted acceptance desktop (--release selects its release
// profile), bytebite-code-directory (matching profile on macOS, debug elsewhere)
// and apps/remote/dist, run with an
// absolute CHROME_BIN. Both desktops and the browser use disposable profiles.
// Linux can also exercise WebKitGTK by setting WEBKIT_BIN and installing
// WebKitWebDriver. No live provider. See docs/platforms.md.
import { execFileSync, spawn } from 'node:child_process'
import { once } from 'node:events'
import {
  accessSync,
  closeSync,
  constants,
  existsSync,
  mkdirSync,
  openSync,
  readFileSync,
  realpathSync,
  statSync
} from 'node:fs'
import { rm, writeFile } from 'node:fs/promises'
import { createServer } from 'node:net'
import { createPrivateRoot, privateDirectory } from './private-exchange.mjs'
import { delimiter, isAbsolute, join, resolve } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'
import { cleanupStage, stageProcesses } from '../../scripts/process-staging.mjs'
import { busyWebdriverPorts } from '../native/webdriver-ports.mjs'

const repo = resolve(import.meta.dirname, '../..')
const windows = process.platform === 'win32'
const linux = process.platform === 'linux'
const mac = process.platform === 'darwin'
let macStage
const profile = process.argv[2] === '--release' ? 'release' : 'debug'
const executablePath = (name, build = profile) =>
  resolve(repo, 'target', build, 'bytebite-code-' + name + (windows ? '.exe' : ''))
const binary = executablePath('desktop')
const gateway = executablePath('directory', mac ? profile : 'debug')
const chrome = process.env.CHROME_BIN
const webkit = linux ? process.env.WEBKIT_BIN : undefined
const groups = []
let root
let stage = 'platform and profile'
let failure
let stopping = false

function executable(path) {
  try {
    accessSync(path, constants.X_OK)
    return statSync(path).isFile()
  } catch {
    return false
  }
}

async function preflight() {
  if ((!windows && !linux && !mac) || process.argv.length !== (profile === 'release' ? 3 : 2)) throw new Error()
  stage = 'CHROME_BIN (set it to the absolute path of a Chromium executable)'
  if (!chrome || !isAbsolute(chrome) || !executable(chrome)) throw new Error()
  if (webkit !== undefined) {
    stage = 'WEBKIT_BIN (set it to the absolute path of an executable MiniBrowser)'
    if (!isAbsolute(webkit) || !executable(webkit)) throw new Error()
  }
  const tools = windows ? ['git.exe', 'powershell.exe'] : ['ps', 'git']
  if (mac) tools.push('swift')
  if (linux)
    tools.push(
      ...(webkit ? ['WebKitWebDriver'] : []),
      'bash',
      'head',
      'base64',
      'tr',
      'xvfb-run',
      'Xvfb',
      'xauth',
      'dbus-run-session',
      'dbus-daemon',
      'xfwm4',
      'gnome-keyring-daemon'
    )
  for (const name of tools) {
    stage = 'required tool ' + name
    if (!process.env.PATH.split(delimiter).some((dir) => executable(join(dir, name)))) throw new Error()
  }
  for (const file of [gateway, binary, executablePath('scripted-codex'), executablePath('launcher')]) {
    stage = 'prebuilt ' + file.slice(repo.length + 1)
    if (!executable(file)) throw new Error()
  }
  stage = 'prebuilt apps/remote/dist'
  accessSync(resolve(repo, 'apps/remote/dist/index.html'), constants.R_OK)
  stage = 'free WebDriver ports 4445 and 4446'
  if ((await busyWebdriverPorts()).length) throw new Error()
}

function environment(name) {
  // Keep system library and locale settings, without inheriting a desktop bus,
  // agent credentials, provider overrides, proxy settings or a personal profile.
  const env = {}
  for (const key of [
    'PATH',
    ...(windows
      ? [
          'BYTEBITE_CODE_ACCEPTANCE_ORIGIN',
          'SystemRoot',
          'WINDIR',
          'SystemDrive',
          'COMSPEC',
          'PATHEXT',
          'ProgramFiles',
          'ProgramFiles(x86)',
          'ProgramData',
          'CommonProgramFiles',
          'OS',
          'PROCESSOR_ARCHITECTURE',
          'NUMBER_OF_PROCESSORS'
        ]
      : []),
    'LANG',
    'LC_ALL',
    'LC_CTYPE',
    'LD_LIBRARY_PATH',
    'XDG_DATA_DIRS',
    'GSETTINGS_SCHEMA_DIR',
    'GI_TYPELIB_PATH',
    'GIO_EXTRA_MODULES',
    'FONTCONFIG_FILE',
    'FONTCONFIG_PATH'
  ]) {
    if (process.env[key]) env[key] = process.env[key]
  }
  const dir = join(root, name)
  for (const key of [
    'HOME',
    'XDG_RUNTIME_DIR',
    'XDG_CONFIG_HOME',
    'XDG_CACHE_HOME',
    'XDG_DATA_HOME',
    'XDG_STATE_HOME',
    'TMPDIR',
    ...(windows ? ['APPDATA', 'LOCALAPPDATA', 'USERPROFILE', 'TMP', 'TEMP'] : [])
  ]) {
    env[key] = join(dir, key)
    mkdirSync(env[key], { recursive: true, mode: 0o700 })
  }
  if (windows) {
    env.HOME = env.USERPROFILE
    env.WEBVIEW2_USER_DATA_FOLDER = join(dir, 'WebView2')
  }
  return env
}

function signalGroup(pid, signal) {
  try {
    process.kill(-pid, signal)
  } catch (error) {
    if (error.code !== 'ESRCH') failure ??= 'process cleanup'
  }
}

function launch(name, command, args, env) {
  if (failure) throw new Error()
  stage = name + ' startup'
  console.log('Starting ' + name)
  const log = openSync(join(root, name + '.log'), 'wx', 0o600)
  try {
    const child = spawn(command, args, {
      cwd: repo,
      env,
      detached: !windows,
      windowsHide: true,
      stdio: ['ignore', log, log]
    })
    const job = { name, pid: child.pid, done: false }
    groups.push(job)
    child.once('error', () => {
      failure ??= name + ' startup'
    })
    child.once('exit', (code, signal) => {
      job.done = true
      if (stopping) return
      // Retire the group immediately. A finished client's PID may be recycled
      // while the browser is still exercising the primary desktop.
      if (!windows) signalGroup(job.pid, 'SIGTERM')
      if (name === 'gateway' || name === 'WebKitWebDriver' || code !== 0)
        failure ??= name + ' (' + (signal ?? 'exit ' + code) + ')'
    })
    return job
  } finally {
    closeSync(log)
  }
}

// xvfb-run and dbus-run-session propagate the final driver's exit status.
// The unlock secret exists only in the pipe, never in arguments or a file.
const desktop = `
set -euo pipefail
xfwm4 --compositor=off &
export GNOME_KEYRING_CONTROL="$XDG_RUNTIME_DIR/keyring"
mkdir -m 700 "$GNOME_KEYRING_CONTROL"
head -c 24 /dev/urandom | base64 | tr -d '\\n' | gnome-keyring-daemon --unlock --components=secrets --control-directory="$GNOME_KEYRING_CONTROL"
gnome-keyring-daemon --start --components=secrets --control-directory="$GNOME_KEYRING_CONTROL"
exec "$@"
`

function native(name, origin) {
  const dir = join(root, name)
  const env = environment(name)
  const results = join(dir, 'results')
  mkdirSync(results, { mode: 0o700 })
  // Both runners write privately. The normal outer runner copies logs to artifacts/native.
  return launch(
    name,
    linux ? 'xvfb-run' : process.execPath,
    [
      ...(!linux
        ? []
        : [
            '-a',
            '-e',
            join(dir, 'xvfb.log'),
            '-s',
            '-screen 0 1600x1000x24 -nolisten tcp',
            'dbus-run-session',
            '--',
            'bash',
            '-c',
            desktop,
            'desktop',
            process.execPath
          ]),
      'scripts/native-acceptance.mjs',
      '--runner',
      results,
      '--binary',
      macStage ? join(macStage.bin, 'bytebite-code-desktop') : binary,
      '--codex',
      '--case',
      'remote-access'
    ],
    {
      ...env,
      ...(linux ? { GDK_BACKEND: 'x11', LIBGL_ALWAYS_SOFTWARE: '1' } : {}),
      BYTEBITE_REMOTE_TEST_ORIGIN: origin,
      BYTEBITE_REMOTE_TEST_DIR: dir,
      ...(name === 'client' ? { BYTEBITE_REMOTE_CLIENT_TEST: '1', BYTEBITE_REMOTE_TEST_SECONDARY: '1' } : {})
    }
  )
}

async function until(label, check, timeout) {
  stage = label
  const deadline = Date.now() + timeout
  while (!failure && Date.now() < deadline) {
    if (await check()) return
    await wait(100)
  }
  throw new Error()
}

async function loopbackPort() {
  stage = 'loopback port allocation'
  const server = createServer()
  server.listen(0, '127.0.0.1')
  await once(server, 'listening')
  const { port } = server.address()
  await new Promise((resolve) => server.close(resolve))
  return port
}

async function webkitSmoke(origin) {
  const port = await loopbackPort()
  const env = { ...environment('webkit'), GDK_BACKEND: 'x11', LIBGL_ALWAYS_SOFTWARE: '1' }
  launch(
    'WebKitWebDriver',
    'xvfb-run',
    [
      '-a',
      '-s',
      '-screen 0 1600x1000x24 -nolisten tcp',
      'dbus-run-session',
      '--',
      'WebKitWebDriver',
      '--host=local',
      '--port=' + port
    ],
    env
  )
  await until(
    'WebKitWebDriver readiness',
    async () => {
      const response = await globalThis
        .fetch('http://127.0.0.1:' + port + '/status', {
          redirect: 'error',
          signal: globalThis.AbortSignal.timeout(1000)
        })
        .catch(() => undefined)
      return response?.ok
    },
    15000
  )
  const smoke = launch('webkit', process.execPath, ['tests/remote/webkit.mjs'], {
    ...env,
    WEBKIT_BIN: webkit,
    BYTEBITE_REMOTE_TEST_ORIGIN: origin,
    WEBKIT_PORT: String(port)
  })
  await until('WebKitGTK sign-in and reload', () => smoke.done, 120000)
}

async function run() {
  await preflight()
  stage = 'private run directory'
  // launchd cannot inherit Documents access. Keep executables and socket paths
  // in the same short, private stage used by the other native macOS checks.
  if (mac) macStage = await stageProcesses([binary, executablePath('scripted-codex'), executablePath('launcher')])
  root = macStage?.temporary ?? createPrivateRoot()
  await privateDirectory(root)
  const address = '127.0.0.1:' + (await loopbackPort())
  const origin = 'http://' + address
  launch(
    'gateway',
    gateway,
    [
      '--listen',
      address,
      '--origin',
      origin,
      '--allow-loopback-http',
      '--web-root',
      'apps/remote/dist',
      '--data-dir',
      join(root, 'directory')
    ],
    environment('gateway')
  )
  await until(
    'loopback gateway',
    async () => {
      const result = await globalThis
        .fetch(origin + '/generate_204', { redirect: 'error', signal: globalThis.AbortSignal.timeout(1000) })
        .catch(() => undefined)
      return result?.status === 204
    },
    30000
  )
  const primary = native('primary', origin)
  const connected = launch('browser', process.execPath, ['tests/remote/connected.mjs'], {
    ...environment('browser'),
    CHROME_BIN: chrome,
    BYTEBITE_REMOTE_RUN: root,
    BYTEBITE_REMOTE_CLIENT: '1'
  })
  await until('client account handoff', () => existsSync(join(root, 'client', 'account.json')), 5 * 60_000)
  const client = native('client', origin)
  await until(
    'connected workspace and both native exits',
    () => connected.done && primary.done && client.done,
    15 * 60_000
  )
  if (failure) throw new Error()
  if (webkit) await webkitSmoke(origin)
}

// Playwright and native tools can start separate process groups. Capture their
// IDs before stopping the wrappers, when their parentage is still observable.
function processGroups() {
  const ids = new Set(groups.filter((job) => !job.done && job.pid).map((job) => job.pid))
  if (!ids.size || !failure) return ids
  try {
    const rows = execFileSync('ps', ['-e', '-o', 'pid=,ppid=,pgid='], {
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore']
    })
      .trim()
      .split('\n')
      .map((line) => line.trim().split(/\s+/).map(Number))
    const owned = new Set(ids)
    let before
    do {
      before = owned.size
      for (const [pid, parent, group] of rows) {
        if (!owned.has(parent) && !ids.has(group)) continue
        owned.add(pid)
        if (group === pid) ids.add(group)
      }
    } while (owned.size !== before)
  } catch {
    // The original process groups can still be terminated.
  }
  return ids
}

async function cleanup() {
  stopping = true
  if (failure && root) {
    for (const name of ['primary', 'client']) {
      try {
        const { error, at } = JSON.parse(readFileSync(join(root, name, 'failed.json'), 'utf8'))
        if (/^[a-zA-Z 0-9]+$/.test(error))
          console.error(name + ' failed during ' + error + (/^\d+:\d+$/.test(at) ? ' at ' + at : ''))
      } catch {
        // The driver may not have started or reported an assertion.
      }
    }
    // connected.mjs emits only a named step and source position on failure.
    // Do not copy WebDriver logs, account data or screenshots to artifacts.
    try {
      const hint = readFileSync(join(root, 'browser.log'), 'utf8').match(
        /^Connected workspace check failed during [a-zA-Z .]+(?: at \d+:\d+)?$/m
      )
      if (hint) console.error(hint[0])
    } catch {
      // The browser may not have started.
    }
  }
  if (failure && root) {
    // Let both drivers sign out of their temporary accounts before killing
    // processes. On Windows the system credential store survives a test home.
    const drivers = groups.filter(({ name, done }) => !done && (name === 'primary' || name === 'client'))
    for (const { name } of drivers)
      await writeFile(join(root, name, 'stop'), '', { flag: 'wx', mode: 0o600 }).catch(() => {})
    // A driver checks stop between requests. Allow the full two-minute
    // enrollment budget or the current request, then a minute to sign out.
    const deadline = Date.now() + 3 * 60_000
    while (drivers.some((job) => !job.done) && Date.now() < deadline) await wait(100)
  }
  if (windows) {
    // Only stop still-running children owned by this driver. The native runner
    // normally closes its own desktop and peers after signing out.
    for (const job of groups) {
      if (job.done || !job.pid) continue
      try {
        execFileSync(join(process.env.SystemRoot, 'System32/taskkill.exe'), ['/PID', String(job.pid), '/T', '/F'], {
          windowsHide: true,
          stdio: 'ignore',
          timeout: 15000
        })
      } catch {
        if (!job.done) failure ??= 'child process cleanup'
      }
    }
  }
  const ids = windows ? new Set() : processGroups()
  for (const signal of ['SIGTERM', 'SIGKILL']) {
    for (const pid of ids) signalGroup(pid, signal)
    if (signal === 'SIGTERM' && ids.size) await wait(1500)
  }
  if (root && realpathSync.native(root) !== root) throw new Error('private run directory changed')
  if (macStage) await cleanupStage(macStage)
  else if (root) {
    await rm(root, { force: true, recursive: true, maxRetries: 10 })
  }
}

if (!windows) process.umask(0o077)
for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP'])
  process.on(signal, () => {
    failure ??= signal
  })
try {
  await run()
} catch {
  failure ??= stage
} finally {
  await cleanup().catch(() => {
    failure ??= 'private directory cleanup'
  })
}
if (failure) {
  console.error('Remote acceptance failed during ' + failure)
  process.exitCode = 1
} else {
  console.log('Remote acceptance passed on both desktops and Chromium' + (webkit ? ' and WebKitGTK.' : '.'))
}
