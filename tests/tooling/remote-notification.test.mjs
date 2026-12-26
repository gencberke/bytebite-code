import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import test from 'node:test'
import { URL, URLSearchParams } from 'node:url'
import { runInNewContext } from 'node:vm'
import { MessageChannel } from 'node:worker_threads'
import { clearTimeout, setTimeout } from 'node:timers'

const worker = await readFile(new URL('../../apps/remote/public/worker.js', import.meta.url), 'utf8')
const origin = 'https://remote.example'
const notice = { hostId: 'a'.repeat(64), clientId: 'b'.repeat(64), eventId: 'c'.repeat(64), reference: 'd'.repeat(32) }

async function click({ tabs = [], owner, data = notice, denyFocus = false }) {
  const handlers = {}
  const focused = []
  const messages = []
  const opened = []
  const probes = []
  const self = {
    location: { origin },
    addEventListener(type, handler) {
      handlers[type] = handler
    },
    clients: {
      async matchAll() {
        return tabs.map(([id, url = origin + '/']) => ({
          id,
          url,
          async focus() {
            focused.push(id)
            if (denyFocus) throw new Error('No window activation')
          },
          postMessage(message, ports) {
            if (id === 'closed') throw new Error('Window disappeared')
            if (ports) {
              probes.push([id, structuredClone(message)])
              if (id === owner) ports[0].postMessage(true)
              ports[0].close()
              return
            }
            messages.push([id, structuredClone(message)])
          }
        }))
      },
      async openWindow(path) {
        opened.push(new URL(path, origin))
      }
    }
  }
  runInNewContext(worker, { self, URL, URLSearchParams, MessageChannel, setTimeout, clearTimeout })
  let work
  handlers.notificationclick({
    notification: { data, close() {} },
    waitUntil(promise) {
      work = promise
    }
  })
  await work
  return { focused, messages, opened, probes }
}

test('a notification reaches the lock owner even when a blocked tab is foremost and focus fails', async () => {
  const result = await click({
    tabs: [['blocked'], ['closed'], ['owner']],
    owner: 'owner',
    denyFocus: true,
    data: { ...notice, extra: 'ignored' }
  })
  assert.deepEqual(result, {
    focused: ['owner'],
    messages: [['owner', { kind: 'notification', data: notice }]],
    opened: [],
    probes: [
      ['blocked', { kind: 'remote-active' }],
      ['owner', { kind: 'remote-active' }]
    ]
  })
})

test('a single eligible app window needs no probe', async () => {
  const tabs = [['foreign', 'https://other.example/'], ['asset', origin + '/icon.png'], ['app']]
  const result = await click({ tabs })
  assert.deepEqual(result.probes, [])
  assert.deepEqual(result.messages, [['app', { kind: 'notification', data: notice }]])
})

test(
  'unresponsive pages fall back to an existing reachable window without opening another',
  { timeout: 3000 },
  async () => {
    const result = await click({ tabs: [['closed'], ['first'], ['other']] })
    assert.deepEqual(result.opened, [])
    assert.deepEqual(result.focused, ['first'])
    assert.deepEqual(result.messages, [['first', { kind: 'notification', data: notice }]])
  }
)

test('without a recipient only the validated route goes in the new window fragment', async () => {
  const { opened, messages } = await click({ data: { ...notice, extra: 'ignored' } })
  assert.equal(messages.length, 0)
  assert.equal(opened.length, 1)
  assert.equal(opened[0].origin + opened[0].pathname + opened[0].search, origin + '/')
  assert.deepEqual(Object.fromEntries(new URLSearchParams(opened[0].hash.slice(1))), notice)
})

test('invalid notification data never raises, opens or messages a window', async () => {
  for (const data of [
    { ...notice, reference: 'invalid' },
    { ...notice, hostId: [notice.hostId] }
  ]) {
    assert.deepEqual(await click({ tabs: [['app']], data }), { focused: [], messages: [], opened: [], probes: [] })
  }
})
