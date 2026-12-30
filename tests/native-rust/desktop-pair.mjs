// Two or three real desktops, one throwaway loopback directory. Private protocol
// payloads never belong in arguments, step files, assertions or diagnostics.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { once } from 'node:events'
import { copyFile, lstat, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { createServer } from 'node:net'
import { join, resolve } from 'node:path'
import { createInterface } from 'node:readline'
import { setTimeout as sleep } from 'node:timers/promises'
import { createPrivateRoot, privateDirectory } from '../remote/private-exchange.mjs'
import { journeys, checkDelivery, checkComputerArchive, checkRetainedOwners, checkSiblingReaders } from './journeys.mjs'
import { initializeWorkspace, privateEnvironment } from './scratch.mjs'

async function prepare(root, name, files, binary) {
  const { steps, reply } = journeys[name]
  assert.ok(reply && steps.length && steps.length <= 128)
  const dir = join(root, name)
  await mkdir(dir, { mode: 0o700 })
  for (const sub of ['trace', 'control', 'template', 'home']) {
    await mkdir(join(dir, sub), { mode: 0o700 })
  }
  const bin = join(root, 'bin')
  const workspace = join(dir, 'workspace')
  const control = join(dir, 'control')
  const env = await privateEnvironment(join(dir, 'home'), root, { remote: true })
  Object.assign(env, {
    BYTEBITE_CODE_DATA_DIR: join(dir, 'store'),
    BYTEBITE_CODE_WORKSPACE: workspace,
    BYTEBITE_CODE_CODEX_EXECUTABLE: join(bin, binary('scripted-codex')),
    BYTEBITE_CODE_CODEX_CONTROL_DIR: control,
    BYTEBITE_CODE_CODEX_TRACE_DIR: join(dir, 'trace'),
    BYTEBITE_CODE_CODEX_SCENARIO: 'measure-reply',
    CODEX_HOME: join(dir, 'store/codex-home')
  })
  if (process.platform !== 'win32') env.SHELL = '/bin/sh'
  await initializeWorkspace(dir, workspace, env)
  await writeFile(join(dir, 'steps.json'), JSON.stringify(steps))
  if (Buffer.byteLength(reply) > 64 * 1024) {
    env.BYTEBITE_CODE_CODEX_SCENARIO = 'large-content'
    await writeFile(join(workspace, 'large-command-source.txt'), 'Completed', { flag: 'wx' })
    await writeFile(join(workspace, 'large-reply-source.md'), reply, { flag: 'wx' })
  } else {
    await writeFile(join(control, 'measure-stream.json'), JSON.stringify({ reply, fragments: 1, perTick: 1 }))
  }
  await writeFile(join(control, 'continue'), '')
  return { dir, env, files, steps, name, app: join(bin, binary('native')) }
}

async function directory(root, gateway, launch) {
  assert.ok((await lstat(gateway)).isFile(), 'expected a loopback directory build in --bin')
  const web = join(root, 'web')
  await mkdir(web, { mode: 0o700 })
  await copyFile(resolve('apps/remote/index.html'), join(web, 'index.html'))
  const env = await privateEnvironment(join(root, 'service-home'), root, { remote: true })
  const socket = createServer()
  socket.listen(0, '127.0.0.1')
  await once(socket, 'listening')
  const { port } = socket.address()
  await new Promise((resolve) => socket.close(resolve))
  const address = '127.0.0.1:' + port
  const origin = 'http://' + address
  const data = join(root, 'directory')
  const { child, signal } = launch(
    gateway,
    ['--listen', address, '--origin', origin, '--allow-loopback-http', '--data-dir', data, '--web-root', web],
    { cwd: root, env, stdio: 'ignore', windowsHide: true }
  )
  const until = Date.now() + 12000
  while (Date.now() < until && child.exitCode === null && child.signalCode === null) {
    signal.throwIfAborted()
    const health = await fetch(origin + '/generate_204', {
      redirect: 'error',
      signal: AbortSignal.timeout(1000)
    }).catch(() => null)
    if (health?.status === 204) {
      const marker = await readFile(join(data, '.loopback-http'), 'utf8')
      assert.ok(marker === 'ByteBite Code loopback HTTP v1\n', 'expected --no-default-features')
      return port
    }
    await sleep(100)
  }
  throw new Error('private loopback directory did not start')
}

async function bounded(task, deadline, stage, signal) {
  signal.throwIfAborted()
  let timer
  let abort
  try {
    return await Promise.race([
      task,
      new Promise((_, reject) => {
        abort = () => reject(signal.reason)
        signal.addEventListener('abort', abort, { once: true })
        timer = setTimeout(() => reject(new Error('timeout during ' + stage)), Math.max(0, deadline - Date.now()))
      })
    ])
  } finally {
    clearTimeout(timer)
    signal.removeEventListener('abort', abort)
  }
}

function desktop(profile, launch, deadline) {
  const { app, dir, env, name, files, steps } = profile
  const driver = launch(
    app,
    ['--acceptance-steps', join(dir, 'steps.json')],
    { cwd: dir, env, stdio: ['pipe', 'pipe', 'ignore'] },
    name
  )
  const { child, done, signal } = driver
  child.stdin.on('error', () => {}) // The response reader checks closure.
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]()
  async function read(until, stage) {
    const line = await bounded(lines.next(), Math.min(deadline, until), name + ' ' + stage, signal)
    if (line.done) {
      // Keep diagnostics useful without echoing private messages or events.
      const log = await readFile(join(dir, 'evidence/events.jsonl'), 'utf8').catch(() => '')
      const completed = Math.max(0, log.trim().split(/\r?\n/).length - 1)
      const failed = steps[completed]
      throw new Error(name + ' closed during ' + stage + ' at step ' + completed + ' (' + failed?.op + ')')
    }
    assert.ok(Buffer.byteLength(line.value) < 4096, 'oversized driver response')
    try {
      return JSON.parse(line.value)
    } catch {
      throw new Error(name + ' invalid private response')
    }
  }
  async function expect(stage, until = deadline) {
    if (stage === 'finish') driver.finishing = true
    assert.ok((await read(until, stage)) === stage, name + ' expected ' + stage)
  }
  function send(message) {
    child.stdin.write(JSON.stringify(message) + '\n')
  }
  async function events(sensitive) {
    driver.finishing = true
    child.stdin.end()
    assert.ok((await bounded(done, deadline, name + ' exit', signal)) === 0, name + ' failed')
    async function parse(path) {
      const bytes = await readFile(join(dir, path), 'utf8')
      assert.ok(
        sensitive.every((value) => value && !bytes.includes(value)),
        'unexpected private data'
      )
      try {
        return bytes.trim().split(/\r?\n/).filter(Boolean).map(JSON.parse)
      } catch {
        throw new Error(name + ' invalid evidence')
      }
    }
    const events = await parse('evidence/events.jsonl')
    assert.ok(events.pop()?.result === 'passed' && events.length === steps.length)
    assert.ok(events.every((e, i) => e.index === i && e.protocol === files.protocol && e.op === steps[i].op))
    checkDelivery(name, await parse('trace/codex.jsonl'), events)
    return events
  }
  return { expect, read, send, events }
}

async function publish(profile, events, evidence) {
  const dir = join(evidence, profile.name)
  await mkdir(dir, { mode: 0o700 })
  await writeFile(join(dir, 'events.jsonl'), events.map((e) => JSON.stringify(e) + '\n').join(''))
  for (const event of events.filter((e) => e.capture)) {
    const file = String(event.index).padStart(3, '0') + '.png'
    await copyFile(join(profile.dir, 'evidence', file), join(dir, file))
  }
}

async function shutdown({ child, done }) {
  // EOF lets a desktop leave its pairing loop and reap its own scripted peer.
  // Only signal the child we spawned. Never look up processes by name or PID.
  const running = () => child.pid && child.exitCode === null && child.signalCode === null
  if (child.stdin && running()) {
    child.stdin.end()
    await Promise.race([done, sleep(2000, null, { ref: false })])
  }
  if (running()) {
    child.kill('SIGTERM')
    await Promise.race([done, sleep(4000, null, { ref: false })])
  }
  if (running() && !child.kill('SIGKILL')) throw new Error('could not terminate desktop pair child')
  // An inherited pipe should not extend the lifetime of an exited process.
  child.stdout?.destroy()
  child.stdin?.destroy()
  await done
}

export async function desktopPair({ driverFiles, binary, gateway, readerCase }) {
  const dual = readerCase === 'retain-reader'
  const siblings = readerCase === 'sibling-reader'
  // Use the short scratch prefix from flow.mjs for the macOS launcher.
  const root = process.platform === 'darwin' ? await mkdtemp('/private/tmp/bb-') : createPrivateRoot()
  const children = []
  const controller = new AbortController()
  const { signal } = controller
  const interrupt = () => controller.abort(new Error('desktop pairing interrupted'))
  process.on('SIGINT', interrupt)
  process.on('SIGTERM', interrupt)
  function launch(file, args, options, name = 'gateway') {
    signal.throwIfAborted()
    const child = spawn(file, args, options)
    const done = new Promise((resolve) => child.once('close', resolve))
    const task = { child, done, signal, finishing: false }
    const failed = () => controller.abort(new Error(name + ' stopped during desktop pairing'))
    child.on('error', failed)
    child.once('exit', (code) => {
      if (!task.finishing || code !== 0) return failed()
      // An inherited pipe can keep 'close' pending even after a clean exit.
      const drain = setTimeout(failed, 2000)
      done.then(() => clearTimeout(drain))
    })
    children.push(task)
    return task
  }
  let evidence
  let result
  try {
    await privateDirectory(root)
    // The private executable set is immutable for this run. Verify it once
    // before launch. Stores, homes, workspaces and traces stay per process.
    const bin = join(root, 'bin')
    await mkdir(bin, { mode: 0o700 })
    const files = await driverFiles(bin)
    const hostCase = dual ? 'retain-host-a' : siblings ? 'sibling-host' : 'archive-host'
    const primary = await prepare(root, hostCase, files, binary)
    const other = dual ? await prepare(root, 'retain-host-b', files, binary) : null
    const secondary = await prepare(root, readerCase, files, binary)
    const port = await directory(root, gateway, launch)
    const account = {
      port,
      username: 'native-' + randomBytes(8).toString('hex'),
      password: randomBytes(24).toString('hex')
    }
    const sensitive = [account.username, account.password]
    const deadline = Date.now() + 240000
    async function startHost(profile, phase) {
      const host = desktop(profile, launch, deadline)
      await host.expect(phase)
      host.send(account)
      await host.expect('online', Date.now() + 30000)
      return host
    }
    const host = await startHost(primary, siblings ? 'host_sibling' : dual ? 'host_a' : 'host')
    const second = other && (await startHost(other, 'host_b'))
    const reader = desktop(secondary, launch, deadline)
    async function connect(host, phase, enroll) {
      await reader.expect(phase)
      const until = Date.now() + 30000
      if (enroll) reader.send(account)
      // Each side compares the full other prompt against its own, including
      // the digits, identities, scope set and expiry. Never print either.
      const request = await reader.read(until, 'request')
      assert.ok(request && typeof request.digits === 'string', 'missing prompt')
      sensitive.push(request.digits, request.clientId, request.hostId, request.requestId)
      host.send(request)
      reader.send(await host.read(until, 'prompt'))
      host.send(await reader.read(until, 'confirmation'))
      await host.expect('granted', until)
      await reader.expect('connected', until)
      return request
    }
    if (second) {
      const a = await connect(host, 'bind_a', true)
      const b = await connect(second, 'bind_b', false)
      assert.ok(
        a.clientId === b.clientId && a.hostId !== b.hostId && a.requestId !== b.requestId,
        'expected one reader and two independent hosts'
      )
    } else if (siblings) {
      const request = await connect(host, 'bind_sibling', true)
      await reader.expect('revoke_sibling')
      const until = Date.now() + 30000
      const mounted = await reader.read(until, 'mounted grant')
      assert.ok(typeof mounted === 'string' && mounted && mounted === request.requestId, 'unexpected sibling grant')
      host.send(mounted)
      await host.expect('revoked', until)
      reader.send('revoked')
    } else {
      await connect(host, 'read', true)
      await connect(host, 'manage', false)
      await reader.expect('restored')
      host.send('restored')
      await Promise.all([host.expect('host_archive'), reader.expect('offered')])
      host.send('offered')
      await host.expect('host_restore')
      reader.send('host_restore')
    }
    await reader.expect('finish')
    const readerEvents = await reader.events(sensitive)
    host.send('finish')
    const hostEvents = await host.events(sensitive)
    let secondEvents
    if (second) {
      second.send('finish')
      secondEvents = await second.events(sensitive)
      checkRetainedOwners(hostEvents, secondEvents, readerEvents)
    } else if (siblings) {
      checkSiblingReaders(hostEvents, readerEvents)
    } else {
      await checkComputerArchive(hostEvents, readerEvents)
    }
    evidence = createPrivateRoot()
    await privateDirectory(evidence)
    await publish(primary, hostEvents, evidence)
    if (other) await publish(other, secondEvents, evidence)
    await publish(secondary, readerEvents, evidence)
    signal.throwIfAborted()
    result = { result: 'passed', evidence, ...primary.files }
  } finally {
    controller.abort()
    // Reverse launch order: reader, host, then the private gateway.
    const errors = []
    for (const task of children.reverse()) await shutdown(task).catch((err) => errors.push(err))
    const remove = (path) => rm(path, { recursive: true, force: true, maxRetries: 5 }).catch((err) => errors.push(err))
    if (evidence && !result) await remove(evidence)
    await remove(root)
    process.off('SIGINT', interrupt)
    process.off('SIGTERM', interrupt)
    if (errors.length) throw new AggregateError(errors, 'desktop pair cleanup failed')
  }
  console.log(JSON.stringify(result))
}
