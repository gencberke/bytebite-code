import assert from 'node:assert/strict'
import test from 'node:test'
import React, { act, useSyncExternalStore } from 'react'
import { createRoot } from 'react-dom/client'
import { useDashboardRefresh } from '../src/app/use-dashboard-refresh'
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
  Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true })
  document.hasFocus = () => true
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
    watchUsageLimits: () => () => {},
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
test('an opened recap keeps the draft without a new request and directs questions to its project', async () => {
  const { flow, source, reload, requests } = setup()
  const text = 'Recent activity. '.repeat(40) + 'The final decision was green.'
  const list = [project('today'), project('other')]
  source.request = async (q) => {
    requests.push(q)
    return { ...reply, recaps: list.map((p) => ({ projectId: p.projectId, text })) }
  }
  await flow.refresh(selection, list)
  flow.update({ prompt: 'What color?' })
  flow.selectProject('other')
  assert.equal(flow.view.read().prompt, 'What color?')
  assert.deepEqual(flow.view.read().opened, [{ projectId: 'other', before: 0 }])
  assert.equal(reload().view.read().recaps.other?.text, text)
  assert.equal(requests.length, 1)
  await flow.ask(selection, 'a'.repeat(799) + '🌊', list)
  await flow.ask(selection, 'What should I do next?', [...list, project('Next', 1)], {
    focusSuggestion: true,
    resume: true
  })
  const followup = JSON.parse(requests[2]!.input)
  assert.deepEqual(followup.projects, [list[1]])
  assert.equal(followup.reading.recap, text)
  assert.equal(followup.history[0].question, 'a'.repeat(799))
  assert.equal(requests[2]!.previousRequestId, requests[1]!.requestId)
  flow.clear()
  assert.deepEqual(flow.view.read().opened, [])
  await flow.ask(selection, 'Start again', list, { resume: true })
  assert.equal(requests[3]!.previousRequestId, undefined)
  assert.deepEqual(JSON.parse(requests[3]!.input).projects, list)
  flow.undo()
  assert.equal(flow.view.read().selectedProject, 'other')
  assert.deepEqual(flow.view.read().opened, [{ projectId: 'other', before: 0 }])
})

test('layout changes keep one conversation and use the visible project until it ages out', async () => {
  const { flow, requests, reload } = setup()
  const list = [project('alpha'), project('beta')]
  flow.configure(10)
  flow.setLayout('reading')
  await flow.ask(selection, 'Where are we?', list, { resume: true })
  assert.deepEqual(JSON.parse(requests[0]!.input).projects, [list[0]])
  flow.selectProject('beta')
  await flow.ask(selection, 'What changed?', list, { resume: true })
  assert.equal(JSON.parse(requests[1]!.input).reading.projectId, 'beta')
  flow.update({ prompt: 'Keep writing' })
  assert.equal(reload().view.read().selectedProject, 'beta', 'the reader returns to its project')
  flow.setLayout('overview')
  flow.foldUsage(true)
  const restored = reload().view.read()
  assert.equal(restored.layout, 'overview')
  assert.equal(restored.interval, 10)
  assert.equal(restored.usageFolded, true)
  assert.equal(restored.selectedProject, undefined, 'a new window starts Overview across projects')
  assert.equal(flow.view.read().prompt, 'Keep writing')
  assert.equal(flow.view.read().turns.length, 2)
  assert.equal(requests.length, 2)
  await flow.ask(selection, 'And now?', list, { resume: true })
  assert.equal(requests[2]!.previousRequestId, requests[1]!.requestId)
  assert.deepEqual(JSON.parse(requests[2]!.input).projects, [list[1]])
  const changed = [list[0]!, project('gamma'), project('beta', 1)]
  await flow.ask(selection, 'What is left?', changed)
  assert.deepEqual(JSON.parse(requests[3]!.input).projects, changed.slice(0, 2))
  flow.setLayout('reading')
  await flow.ask(selection, 'How is it going?', changed)
  assert.deepEqual(JSON.parse(requests[4]!.input).projects, [changed[0]])
  await flow.ask(selection, 'How about gamma?', changed)
  assert.deepEqual(JSON.parse(requests[5]!.input).projects, [changed[1]])
})

test('preferences from the earlier layouts and Focus open one of the two layouts and keep the notes', () => {
  const { flow, reload } = setup()
  flow.addNote('Keep this')
  const key = 'bytebite.dashboard.default'
  const saved = JSON.parse(window.localStorage.getItem(key)!)
  const restore = (earlier: object) => {
    window.localStorage.setItem(key, JSON.stringify({ ...saved, layout: undefined, ...earlier }))
    const state = reload().view.read()
    assert.deepEqual(state.notes, ['Keep this'])
    assert.ok(!('focusProject' in state))
    return [state.layout, state.selectedProject]
  }
  assert.deepEqual(restore({ focusProject: 'alpha' }), ['overview', undefined])
  assert.deepEqual(restore({ layout: 'priorities', selectedProject: 'alpha' }), ['overview', undefined])
  assert.deepEqual(restore({ layout: 'reading', focusProject: 'alpha' }), ['reading', 'alpha'])
})

test('browsing replaces an unread recap, and a failed question stays in the draft', async () => {
  const { flow, source } = setup()
  const list = [project('alpha'), project('beta')]
  flow.selectProject('alpha')
  flow.selectProject('beta')
  assert.deepEqual(flow.view.read().opened, [{ projectId: 'beta', before: 0 }])
  let finish!: (reply: DashboardReply) => void
  source.request = () => new Promise((resolve) => (finish = resolve))
  flow.update({ prompt: 'What changed?' })
  const answer = flow.ask(selection, 'What changed?', list)
  assert.equal(flow.view.read().asking, 'What changed?')
  flow.selectProject('alpha')
  finish(reply)
  await answer
  assert.equal(flow.view.read().asking, undefined)
  assert.equal(flow.view.read().prompt, '')
  assert.deepEqual(
    flow.view.read().opened,
    [
      { projectId: 'beta', before: 0 },
      { projectId: 'alpha', before: 1 }
    ],
    'a recap opened while waiting follows the answer'
  )
  source.request = async () => {
    throw Error('unavailable')
  }
  flow.update({ prompt: 'And now?' })
  await flow.ask(selection, 'And now?', list)
  assert.equal(flow.view.read().asking, undefined)
  assert.equal(flow.view.read().prompt, 'And now?')
})

test('a reply links the Session of the one project it concerns', async () => {
  const { flow, source } = setup()
  const list = [project('api'), project('docs')]
  const linked = async (answer: string) => {
    source.request = async () => ({ ...reply, answer })
    await flow.ask(selection, 'What needs me?', list)
    return flow.view.read().turns.at(-1)!.sessionId
  }
  assert.equal(await linked('Only docs waits for approval.'), 'docs')
  assert.equal(await linked('Rapid progress everywhere.'), undefined)
  assert.equal(await linked('Both api and docs are done.'), undefined)
  flow.selectProject('api')
  assert.equal(await linked('It is ready.'), 'api')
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

test('automatic recap requires focus and stops on blur, hiding, coverage or unmount', async (t) => {
  t.mock.timers.enable({ apis: ['Date'], now: Date.now() })
  for (const reason of ['blur', 'hidden', 'covered', 'unmount']) {
    const { flow, controller, source, requests } = setup()
    const stops: string[] = []
    source.cancel = async (id) => {
      stops.push(id)
    }
    source.request = (query) => {
      requests.push(query)
      return new Promise<DashboardReply>(() => {})
    }
    flow.configure(5)
    t.mock.timers.tick(300000)
    document.hasFocus = () => false
    const activity = project('active')
    await flow.refresh(selection, [activity], true)
    assert.equal(requests.length, 0)
    function Screen({ covered }: { covered: boolean }) {
      const state = useSyncExternalStore(flow.view.subscribe, flow.view.read)
      useDashboardRefresh(controller as unknown as SessionController, flow, state, selection, [activity], covered)
      return null
    }
    const root = createRoot(document.body.appendChild(document.createElement('div')))
    await act(async () => root.render(<Screen covered={false} />))
    document.hasFocus = () => true
    await act(async () => {
      window.dispatchEvent(new window.Event('focus'))
    })
    await act(async () => {
      await new Promise((resolve) => window.setTimeout(resolve, 0))
    })
    assert.equal(requests.length, 1)
    await act(async () => {
      if (reason === 'blur') window.dispatchEvent(new window.Event('blur'))
      if (reason === 'hidden') {
        Object.defineProperty(document, 'visibilityState', { value: 'hidden' })
        document.dispatchEvent(new window.Event('visibilitychange'))
      }
      if (reason === 'covered') root.render(<Screen covered />)
      if (reason === 'unmount') root.unmount()
    })
    assert.deepEqual(stops, [requests[0]!.requestId])
    if (reason !== 'unmount') await act(async () => root.unmount())
    window.close()
  }
})

test('Dashboard holds the usage-limit watch only while focused and uncovered', async () => {
  const { flow, controller } = setup()
  let acquires = 0
  let releases = 0
  let active = 0
  controller.watchUsageLimits = () => {
    acquires++
    active++
    let done = false
    return () => {
      if (done) return
      done = true
      releases++
      active--
    }
  }
  let visibility: 'visible' | 'hidden' = 'visible'
  Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => visibility })
  const root = createRoot(document.body.appendChild(document.createElement('div')))
  function Screen({ covered }: { covered: boolean }) {
    const state = useSyncExternalStore(flow.view.subscribe, flow.view.read)
    useDashboardRefresh(
      controller as unknown as SessionController,
      flow,
      state,
      selection,
      [project('active')],
      covered
    )
    return null
  }
  try {
    await act(async () => root.render(<Screen covered={false} />))
    assert.equal(acquires, 1)
    assert.equal(active, 1)
    await act(async () => root.render(<Screen covered />))
    assert.equal(releases, 1)
    assert.equal(active, 0)
    await act(async () => root.render(<Screen covered={false} />))
    assert.equal(acquires, 2)
    assert.equal(active, 1)
    document.hasFocus = () => false
    await act(async () => {
      window.dispatchEvent(new window.Event('blur'))
    })
    assert.equal(releases, 2)
    assert.equal(active, 0)
    document.hasFocus = () => true
    await act(async () => {
      window.dispatchEvent(new window.Event('focus'))
    })
    assert.equal(acquires, 3)
    assert.equal(active, 1)
    visibility = 'hidden'
    await act(async () => {
      document.dispatchEvent(new window.Event('visibilitychange'))
    })
    assert.equal(releases, 3)
    assert.equal(active, 0)
    visibility = 'visible'
    await act(async () => {
      document.dispatchEvent(new window.Event('visibilitychange'))
    })
    assert.equal(acquires, 4)
    assert.equal(active, 1)
    await act(async () => {
      window.dispatchEvent(new window.Event('focus'))
    })
    assert.equal(acquires, 4, 'an already held lease is not acquired again')
    assert.equal(active, 1)
  } finally {
    await act(async () => root.unmount())
  }
  assert.equal(active, 0)
  assert.equal(releases, 4)
})

test('automatic cancellation leaves explicit requests alone and Undo clear survives a late answer', async () => {
  const { flow, source, requests } = setup()
  source.cancel = async () => assert.fail('explicit request cancelled')
  await flow.ask(selection, 'first', [])
  flow.clear()
  const answer = flow.ask(selection, 'second', [])
  flow.cancelAutomatic()
  flow.undo()
  await answer
  assert.deepEqual(
    flow.view.read().turns.map((turn) => turn.question),
    ['first', 'second']
  )
  await flow.ask(selection, 'third', [], { resume: true })
  assert.equal(requests[2]!.previousRequestId, undefined)
  assert.equal(JSON.parse(requests[2]!.input).history.length, 2)
})

test('Antigravity can recover more than four confirmed exchanges after merging a cleared chat', async () => {
  const { flow, requests } = setup()
  for (const q of ['one', 'two', 'three', 'four', 'five']) await flow.ask(selection, q, [], { resume: true })
  flow.clear()
  await flow.ask(selection, 'six', [], { resume: true })
  flow.undo()
  await flow.ask(selection, 'seven', [], { resume: true })
  assert.equal(requests[6]!.previousRequestId, undefined)
  assert.equal(JSON.parse(requests[6]!.input).history.length, 6)
  await flow.ask(selection, 'eight', [], { resume: true })
  assert.equal(requests[7]!.previousRequestId, requests[6]!.requestId)
})

test('storage failure blocks Ask and Write until preferences can be saved', async (t) => {
  const { flow, requests } = setup()
  flow.update({ target: 'chosen', prompt: 'Run tests' })
  const save = t.mock.method(window.Storage.prototype, 'setItem', () => {
    throw Error('full')
  })
  flow.configure(5)
  assert.ok(flow.view.read().storageError)
  await flow.ask(selection, 'question', [])
  await flow.write(selection, true)
  assert.equal(requests.length, 0)
  save.mock.restore()
  flow.configure(5)
  await flow.ask(selection, 'question', [])
  assert.equal(requests.length, 1)
})

test('failed receipt cleanup does not turn an accepted delivery into a retry', async (t) => {
  const { flow, deliveries, reload } = setup()
  t.mock.method(window.Storage.prototype, 'removeItem', () => {
    throw Error('denied')
  })
  flow.update({ target: 'chosen', prompt: 'Run tests' })
  await flow.write(selection, true)
  assert.equal(flow.view.read().pending, undefined)
  assert.equal(flow.view.read().receipt?.label, 'Queued for Selected')
  assert.equal(reload().view.read().pending, undefined)
  await flow.retry()
  assert.equal(deliveries.length, 1)
})

test('repeated deletion cannot hit a neighbor and each note has its own undo window', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const { flow, reload } = setup()
  for (const note of ['first', 'second', 'third']) flow.addNote(note)
  const restored = reload()
  restored.removeNote('first')
  restored.removeNote('first')
  assert.deepEqual(restored.view.read().notes, ['second', 'third'])
  restored.removeNote('second')
  restored.undo()
  restored.undo()
  assert.deepEqual(reload().view.read().notes, ['first', 'second', 'third'])
  restored.removeNote('first')
  t.mock.timers.tick(5000)
  restored.removeNote('second')
  t.mock.timers.tick(5001)
  restored.undo()
  assert.deepEqual(restored.view.read().notes, ['second', 'third'])
  assert.equal(restored.view.read().undo, undefined)
})

test('Dashboard callbacks stay stable while typing and use the latest selection and projects', async () => {
  const { flow, controller, requests } = setup()
  const calls: ReturnType<typeof useDashboardRefresh>[] = []
  const opened: string[] = []
  function Screen({ name }: { name: string }) {
    const state = useSyncExternalStore(flow.view.subscribe, flow.view.read)
    const actions = useDashboardRefresh(
      controller as unknown as SessionController,
      flow,
      state,
      selection,
      [project(name)],
      false,
      (id) => opened.push(name + id)
    )
    React.useLayoutEffect(() => {
      calls.push(actions)
    })
    return null
  }
  const root = createRoot(document.body.appendChild(document.createElement('div')))
  try {
    await act(async () => root.render(<Screen name="old" />))
    const first = calls.at(-1)!
    await act(async () => flow.update({ prompt: 'typing' }))
    assert.equal(first.open, calls.at(-1)!.open)
    assert.equal(first.refresh, calls.at(-1)!.refresh)
    await act(async () => root.render(<Screen name="new" />))
    first.open('1')
    assert.deepEqual(opened, ['new1'])
    await act(async () => first.refresh())
    assert.equal(JSON.parse(requests.at(-1)!.input).projects[0].name, 'new')
  } finally {
    await act(async () => root.unmount())
  }
})

test('oversized model output is bounded across reload and Ask budgets escaped project context', async () => {
  const { flow, source, reload, requests } = setup()
  const text = 'x'.repeat(120000)
  const p = project('visible', Date.now() - 7 * 86400000 - 1)
  source.request = async (query) => {
    requests.push(query)
    return { ...reply, recaps: [{ projectId: p.projectId, text }], suggestions: [text], answer: text, draft: text }
  }
  await flow.refresh(selection, [p])
  const saved = reload().view.read()
  assert.equal(saved.recaps.visible?.text.length, 8000)
  assert.equal(saved.suggestions[0]?.length, 300)
  flow.selectProject(p.projectId)
  await flow.ask(selection, 'What changed?', [p], { recent: [p] })
  assert.equal(JSON.parse(requests[1]!.input).reading.recap.length, 8000)
  assert.equal(flow.view.read().turns[0]?.answer.length, 24000)
  const large = { ...p, sessions: [...p.sessions, { ...p.sessions[0]!, preview: '\u0001'.repeat(20000) }] }
  await flow.ask(selection, 'What next?', [large], { recent: [large] })
  const input = requests[2]!.input
  assert.ok(input.length <= 96 * 1024)
  assert.deepEqual(JSON.parse(input).projects, [p])
  flow.update({ prompt: 'Draft this', target: 'chosen' })
  await flow.write(selection, false)
  assert.equal(flow.view.read().draft.length, 16000)
})
