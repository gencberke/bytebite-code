// Two real desktops, one throwaway loopback directory. Private protocol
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
import { journeys, checkDelivery, checkComputerArchive } from './journeys.mjs'
import { initializeWorkspace, privateEnvironment } from './scratch.mjs'

async function prepare(root, name, driverFiles, binary) {
  const { steps, reply } = journeys[name]
  assert.ok(reply && steps.length && steps.length <= 128)
  const dir = join(root, name)
  await mkdir(dir, { mode: 0o700 })
  for (const sub of ['bin', 'trace', 'control', 'template', 'home']) {
    await mkdir(join(dir, sub), { mode: 0o700 })
  }
  const bin = join(dir, 'bin')
  const files = await driverFiles(bin)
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
  await writeFile(join(control, 'measure-stream.json'), JSON.stringify({ reply, fragments: 1, perTick: 1 }))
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
  const { child } = launch(
    gateway,
    ['--listen', address, '--origin', origin, '--allow-loopback-http', '--data-dir', data, '--web-root', web],
    { cwd: root, env, stdio: 'ignore', windowsHide: true }
  )
  const until = Date.now() + 12000
  while (Date.now() < until && child.exitCode === null && child.signalCode === null) {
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

async function bounded(task, deadline, stage) {
  let timer
  try {
    return await Promise.race([
      task,
      new Promise((_, reject) => {
        timer = setTimeout(() => reject(new Error('timeout during ' + stage)), Math.max(0, deadline - Date.now()))
      })
    ])
  } finally {
    clearTimeout(timer)
  }
}

function desktop(profile, launch, deadline) {
  const { app, dir, env, name, files, steps } = profile
  const { child, done } = launch(app, ['--acceptance-steps', join(dir, 'steps.json')], {
    cwd: dir,
    env,
    stdio: ['pipe', 'pipe', 'ignore']
  })
  child.stdin.on('error', () => {}) // The response reader checks closure.
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]()
  async function read(until, stage) {
    const line = await bounded(lines.next(), Math.min(deadline, until), name + ' ' + stage)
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
    assert.ok((await read(until, stage)) === stage, name + ' expected ' + stage)
  }
  function send(message) {
    child.stdin.write(JSON.stringify(message) + '\n')
  }
  async function events(sensitive) {
    child.stdin.end()
    assert.ok((await bounded(done, deadline, name + ' exit')) === 0, name + ' failed')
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

export async function desktopPair({ driverFiles, binary, gateway }) {
  // Use the short scratch prefix from flow.mjs for the macOS launcher.
  const root = process.platform === 'darwin' ? await mkdtemp('/private/tmp/bb-') : createPrivateRoot()
  const children = []
  function launch(file, args, options) {
    const child = spawn(file, args, options)
    const done = once(child, 'close').then(
      ([code]) => code,
      () => -1
    )
    const task = { child, done }
    children.push(task)
    return task
  }
  let evidence
  let result
  try {
    await privateDirectory(root)
    const primary = await prepare(root, 'archive-host', driverFiles, binary)
    const secondary = await prepare(root, 'archive-reader', driverFiles, binary)
    assert.deepEqual(primary.files, secondary.files, 'mismatched desktop binaries')
    const port = await directory(root, gateway, launch)
    const account = {
      port,
      username: 'native-' + randomBytes(8).toString('hex'),
      password: randomBytes(24).toString('hex')
    }
    const sensitive = [account.username, account.password]
    const deadline = Date.now() + 240000
    const host = desktop(primary, launch, deadline)
    await host.expect('host')
    host.send(account)
    await host.expect('online', Date.now() + 30000)
    const reader = desktop(secondary, launch, deadline)
    for (const phase of ['read', 'manage']) {
      await reader.expect(phase)
      const until = Date.now() + 30000
      if (phase === 'read') reader.send(account)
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
    }
    await reader.expect('restored')
    host.send('restored')
    await host.expect('host_archive')
    await reader.expect('finish')
    const readerEvents = await reader.events(sensitive)
    host.send('finish')
    const hostEvents = await host.events(sensitive)
    await checkComputerArchive(hostEvents, readerEvents)
    evidence = createPrivateRoot()
    await privateDirectory(evidence)
    await publish(primary, hostEvents, evidence)
    await publish(secondary, readerEvents, evidence)
    result = { result: 'passed', evidence, ...primary.files }
  } finally {
    for (const { child } of children.reverse()) {
      child.stdin?.end()
      if (child.exitCode === null && child.signalCode === null) child.kill('SIGTERM')
    }
    const hard = setTimeout(() => {
      for (const { child } of children) {
        if (child.exitCode === null && child.signalCode === null) child.kill('SIGKILL')
      }
    }, 4000)
    await Promise.all(children.map(({ done }) => done))
    clearTimeout(hard)
    if (evidence && !result) await rm(evidence, { recursive: true, force: true, maxRetries: 5 })
    await rm(root, { recursive: true, force: true, maxRetries: 5 })
  }
  console.log(JSON.stringify(result))
}
