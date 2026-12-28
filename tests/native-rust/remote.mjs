// Pair the real phone client with the running GPUI host on loopback only.
// The browser exchange, local gateway and recovery code die with this run.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { once } from 'node:events'
import { mkdir, rename, rm, writeFile } from 'node:fs/promises'
import { createServer } from 'node:net'
import { isAbsolute, join, resolve } from 'node:path'
import { createInterface } from 'node:readline'
import { setTimeout as sleep } from 'node:timers/promises'
import { createPrivateRoot, privateDirectory, privateFile } from '../remote/private-exchange.mjs'

export async function connected(host, gateway, env, evidence) {
  assert.ok(env.CHROME_BIN && isAbsolute(env.CHROME_BIN), 'set CHROME_BIN to a Chromium executable')
  const root = createPrivateRoot()
  const children = []
  const deadline = Date.now() + 235000
  function launch(file, args, options) {
    const child = spawn(file, args, { cwd: root, env, windowsHide: true, stdio: 'ignore', ...options })
    const done = once(child, 'close').then(
      ([code]) => code,
      () => -1
    )
    children.push({ child, done })
    return { child, done }
  }
  try {
    await privateDirectory(root)
    const dir = join(root, 'primary')
    await mkdir(dir, { mode: 0o700 })
    await privateDirectory(dir)
    const socket = createServer()
    socket.listen(0, '127.0.0.1')
    await once(socket, 'listening')
    const { port } = socket.address()
    await new Promise((resolve) => socket.close(resolve))
    const address = '127.0.0.1:' + port
    const origin = 'http://' + address
    const service = launch(gateway, [
      '--listen',
      address,
      '--origin',
      origin,
      '--allow-loopback-http',
      '--data-dir',
      join(root, 'directory'),
      '--web-root',
      resolve('apps/remote/dist')
    ])
    const until = Date.now() + 12000
    while (true) {
      assert.ok(Date.now() < until && service.child.exitCode === null, 'private gateway did not start')
      const health = await fetch(origin + '/generate_204', {
        redirect: 'error',
        signal: AbortSignal.timeout(1000)
      }).catch(() => null)
      if (health?.status === 204) break
      await sleep(100)
    }
    const lines = createInterface({ input: host.stdout })[Symbol.asyncIterator]()
    host.stdin.on('error', () => {}) // A closed host is reported by the reply reader.
    async function call(request) {
      host.stdin.write(JSON.stringify(request) + '\n')
      const { done, value } = await lines.next()
      assert.ok(!done, 'native Remote host closed during ' + request.action)
      let reply
      try {
        reply = JSON.parse(value)
      } catch {
        throw new Error('invalid private driver response')
      }
      assert.ok(reply.ok)
      return reply
    }
    async function publish(file, data) {
      const pending = join(dir, file + '.tmp')
      await writeFile(pending, JSON.stringify(data), { mode: 0o600, flag: 'wx' })
      await rename(pending, join(dir, file))
    }
    const username = 'native-' + randomBytes(8).toString('hex')
    const password = randomBytes(24).toString('hex')
    const ready = await call({ action: 'start', port, username, password })
    await publish('ready.json', { ...ready, username, password, origin })
    const browser = launch(process.execPath, [resolve('tests/remote/connected.mjs')], {
      env: { ...env, BYTEBITE_REMOTE_RUN: root, BYTEBITE_REMOTE_CLIENT: '0', TMPDIR: root, TMP: root, TEMP: root },
      stdio: ['ignore', 'inherit', 'inherit']
    })
    for (let id = 1; id <= 24; id++) {
      let request
      while (!request) {
        assert.ok(
          Date.now() < deadline &&
            browser.child.exitCode === null &&
            browser.child.signalCode === null &&
            host.exitCode === null &&
            host.signalCode === null,
          'connected workspace check stopped'
        )
        try {
          request = await privateFile(join(dir, 'request-' + id + '.json'))
        } catch (error) {
          if (error.code !== 'ENOENT') throw error
          await sleep(75)
        }
      }
      const reply = await call(request)
      await publish('response-' + id + '.json', reply)
      if (request.action === 'close') {
        const timeout = setTimeout(() => browser.child.kill(), 10000)
        const status = await browser.done
        clearTimeout(timeout)
        assert.equal(status, 0, 'browser checks failed')
        await rename(join(root, 'screens'), join(evidence, 'browser'))
        return
      }
    }
    throw new Error('too many driver requests')
  } finally {
    host.stdin.end()
    for (const { child, done } of children.reverse()) {
      if (child.exitCode === null && child.signalCode === null) child.kill()
      const timeout = setTimeout(() => child.kill('SIGKILL'), 3000)
      await done
      clearTimeout(timeout)
    }
    await privateDirectory(root)
    await rm(root, { recursive: true, maxRetries: 4 })
  }
}
