import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import { DashboardFlow, type SummaryInput } from '../src/app/dashboard.ts'
import type { SessionController } from '../src/app/session-controller'
import type { DashboardSource } from '../src/app-source/dashboard-source'
import type { Command, DashboardQuery, DashboardReply } from '../src/generated/contracts'

const selection = { providerInstance: 'one', model: 'test', effort: null }
const reply: DashboardReply = {
  usedNotes: [0],
  answer: 'Check the migration',
  recaps: [],
  suggestions: [],
  draft: 'Run tests'
}
function project(name: string, time = Date.now()): SummaryInput {
  return { projectId: name, name, sessions: [{ id: name, title: name, preview: 'progress', time, status: 'Done' }] }
}
function setup() {
  const dom = new JSDOM('', { url: 'https://app.local', pretendToBeVisual: true })
  Object.assign(globalThis, { window: dom.window, document: dom.window.document })
  const requests: DashboardQuery[] = []
  const deliveries: Command[] = []
  const sessions = [
    {
      id: 'chosen',
      title: 'Selected',
      providerInstance: 'selected',
      latestTurnStatus: 'working',
      latestModelSelection: { model: 'target-model', effort: null },
      queue: { entries: [] }
    }
  ]
  let sequence = 0
  const controller = {
    commandId: () => String(++sequence),
    frame: { read: () => ({ dashboard: true }) },
    sidebar: { read: () => ({ sessions }) },
    source: {
      submit: async (command: Command) => {
        deliveries.push(command)
        return { accepted: true }
      }
    }
  }
  const source: DashboardSource = {
    usage: async () => {
      throw Error()
    },
    request: async (q) => {
      requests.push(q)
      return reply
    },
    cancel: async () => {}
  }
  const reload = () => new DashboardFlow(controller as unknown as SessionController, source)
  const flow = reload()
  flow.update({ model: 'test' })
  return { controller, source, requests, deliveries, sessions, flow, reload }
}
test('automatic recap spends only on due, visible changes and records failed attempts across reload', async (t) => {
  t.mock.timers.enable({ apis: ['Date'], now: Date.now() })
  const { source, controller, flow, reload, requests } = setup()
  const recent = [project('current')]
  source.request = async (q) => {
    requests.push(q)
    throw Error('unavailable')
  }
  t.mock.timers.tick(86400000)
  await flow.refresh(selection, recent, true)
  flow.configure(5)
  await flow.refresh(selection, recent, true)
  t.mock.timers.tick(300000)
  controller.frame.read = () => ({ dashboard: false })
  await flow.refresh(selection, recent, true)
  assert.equal(requests.length, 0)
  controller.frame.read = () => ({ dashboard: true })
  await flow.refresh(selection, recent, true)
  assert.equal(requests.length, 1)
  t.mock.timers.tick(300000)
  const restored = reload()
  await restored.refresh(selection, recent, true)
  assert.equal(requests.length, 1)
  await restored.refresh(selection, [project('current')], true)
  assert.equal(requests.length, 2)
})
test('only explicit questions include old projects, notes survive Clear and history stays with the model', async () => {
  const { flow, requests, reload } = setup()
  const list = [project('today'), project('dormant', Date.now() - 14 * 86400000)]
  flow.addNote('Flag migrations')
  await flow.ask(selection, 'What changed?', list)
  assert.doesNotMatch(requests[0]!.input, /dormant/)
  assert.deepEqual(flow.view.read().turns[0]?.notes, ['Flag migrations'])
  flow.update({ model: 'other' })
  await flow.ask({ ...selection, model: 'other' }, 'How is dormant?', list)
  const input = JSON.parse(requests[1]!.input)
  assert.deepEqual(input.history, [])
  assert.deepEqual(input.projects, [list[1]])
  flow.clear()
  assert.equal(flow.view.read().turns.length, 0)
  assert.deepEqual(reload().view.read().notes, ['Flag migrations'])
  flow.undo()
  assert.equal(flow.view.read().turns.length, 2)
})
test('a lost delivery receipt retries the identical queued command without generating or targeting again', async () => {
  const { controller, flow, reload, requests, deliveries } = setup()
  const submit = controller.source.submit
  controller.source.submit = async (command) => {
    await submit(command)
    throw Error('lost receipt')
  }
  flow.addNote('private')
  flow.update({ target: 'chosen', prompt: 'Ask to run tests' })
  await flow.write(selection, true)
  assert.equal(deliveries.length, 1)
  assert.equal(deliveries[0]?.kind, 'queueMessage')
  assert.doesNotMatch(requests[0]!.input, /private/)
  controller.source.submit = submit
  const restored = reload()
  await restored.retry()
  assert.equal(requests.length, 1)
  assert.equal(deliveries.length, 2)
  assert.deepEqual(deliveries[1], deliveries[0])
  assert.equal(reload().view.read().pending, undefined)
})
test('a failed Stop can be retried and a late answer cannot send to a removed or stopped target', async () => {
  for (const stop of [true, false]) {
    const { flow, source, sessions, deliveries } = setup()
    let finish!: (reply: DashboardReply) => void
    const pending = new Promise<DashboardReply>((resolve) => {
      finish = resolve
    })
    const stops: string[] = []
    source.request = () => pending
    source.cancel = async (id) => {
      stops.push(id)
      if (stops.length === 1) throw Error('lost Stop')
    }
    flow.update({ target: 'chosen', prompt: 'Run tests' })
    const writing = flow.write(selection, true)
    if (stop) {
      flow.cancel()
      await Promise.resolve()
      flow.cancel()
      assert.deepEqual(stops, ['1', '1'])
    } else sessions.length = 0
    finish(reply)
    await writing
    assert.equal(deliveries.length, 0)
    assert.equal(flow.view.read().busy, undefined)
  }
})

test('Dashboard remembers effort across reload and returns to the catalog default on model change', () => {
  const { flow, reload } = setup()
  flow.setEffort('high')
  const restored = reload()
  assert.equal(restored.view.read().effort, 'high')
  restored.update({ model: 'other' })
  assert.equal(reload().view.read().effort, undefined)
})
