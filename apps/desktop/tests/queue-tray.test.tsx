import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { WorkControlView } from '../src/components/composer/work-control-view'
import type { Snapshot } from '../src/generated/contracts'

async function withTray(
  run: (ui: {
    render(view: WorkControlView, collapsed?: boolean): Promise<void>
    click(label: string): Promise<void>
    button(label: string): HTMLButtonElement | undefined
    text(): string
    collapsedChanges: boolean[]
    steers: string[]
    resumes: number
    finishResume(accepted: boolean): Promise<void>
  }) => Promise<void>
) {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['CustomEvent', window.CustomEvent],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['MutationObserver', window.MutationObserver],
    ['Element', window.Element],
    ['Node', window.Node],
    ['DOMRect', window.DOMRect],
    ['requestAnimationFrame', () => 0],
    ['cancelAnimationFrame', () => {}],
    [
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    ],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  try {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { QueueTray } = await import('../src/components/composer/work-control-dock')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const container = window.document.getElementById('root')!
    const root = createRoot(container)
    const collapsedChanges: boolean[] = []
    const steers: string[] = []
    let settle: ((accepted: boolean) => void) | undefined
    const state = { resumes: 0 }
    const render = (view: WorkControlView, collapsed = false) =>
      React.act(async () =>
        root.render(
          <TooltipProvider>
            <QueueTray
              view={view}
              collapsed={collapsed}
              onCollapsedChange={(value) => collapsedChanges.push(value)}
              onResume={() => {
                state.resumes++
                return new Promise<boolean>((resolve) => (settle = resolve))
              }}
              onDelete={() => {}}
              onSteer={(id) => steers.push(id)}
            />
          </TooltipProvider>
        )
      )
    const button = (label: string) =>
      [...container.querySelectorAll<HTMLButtonElement>('button')].find(
        (candidate) => (candidate.getAttribute('aria-label') ?? candidate.textContent) === label
      )
    try {
      await run({
        render,
        click: (label) =>
          React.act(async () => {
            const target = button(label)
            assert.ok(target && !target.disabled, label)
            target.click()
          }),
        button,
        text: () => container.textContent ?? '',
        collapsedChanges,
        steers,
        get resumes() {
          return state.resumes
        },
        finishResume: (accepted) => React.act(async () => settle?.(accepted))
      })
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    window.close()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
}

const messages = [
  { id: 'q1', text: 'First waiting message', settingsLabel: 'A · High' },
  { id: 'q2', text: 'Second waiting message', settingsLabel: 'A · High' }
]

test('a collapsed queue shows its count and next message, and the choice belongs to the caller', async () => {
  await withTray(async (ui) => {
    const view = { messages, canSteer: false, active: true }
    await ui.render(view)
    assert.match(ui.text(), /Queued2/)
    assert.match(ui.text(), /Second waiting message/)
    await ui.click('Hide queued messages')
    assert.deepEqual(ui.collapsedChanges, [true])
    // The caller keeps the choice, so a new message or a remounted tray stays folded.
    await ui.render({ ...view, messages: [...messages, { id: 'q3', text: 'Third' }] }, true)
    assert.match(ui.text(), /Queued3Next: First waiting message/)
    const list = document.querySelector('[data-slot="queued-messages"] ul')!
    assert.equal(list.hasAttribute('hidden'), true)
    assert.equal(ui.button('Show queued messages')?.getAttribute('aria-expanded'), 'false')
  })
})

test('Resume spins until the queue moves and says so when it pauses again right away', async () => {
  await withTray(async (ui) => {
    const paused = {
      messages,
      canSteer: false,
      active: false,
      paused: true,
      pausedReason: 'Conversation not confirmed'
    }
    await ui.render(paused)
    await ui.click('Resume')
    assert.equal(ui.resumes, 1)
    assert.equal(ui.button('Resume')?.disabled, true, 'a second click sends nothing while Resume is pending')
    await ui.finishResume(true)
    assert.equal(ui.button('Resume')?.getAttribute('aria-busy'), 'true', 'accepted, it waits for the queue to move')
    // The queue ran, its head met the same obstacle and paused again.
    await ui.render({ ...paused, paused: false, pausedReason: undefined })
    await ui.render(paused)
    assert.match(ui.text(), /Tried to resume just now\. Conversation not confirmed/)
    assert.equal(ui.button('Resume')?.disabled, false)
  })
})

test('a refused Resume leaves the pause as it was', async () => {
  await withTray(async (ui) => {
    const paused = { messages, canSteer: false, active: false, paused: true, pausedReason: 'Stopped' }
    await ui.render(paused)
    await ui.click('Resume')
    await ui.finishResume(false)
    assert.equal(ui.button('Resume')?.disabled, false)
    assert.doesNotMatch(ui.text(), /Tried to resume/)
  })
})

test('Resume says it was tried just now when the run and the new pause arrive in one render', async () => {
  const { createRealWorkControlSource } = await import('../src/real-source/work-control-source')
  const { workControlView } = await import('../src/screens/work-control-mapping')
  const selection = { provider: 'Codex', model: 'model-a', effort: 'high' }
  const entry = { id: 'q1', text: 'First waiting message', modelSelection: selection, runtimeMode: 'Default' }
  // The engine's Session summaries through the real projection, one event at a time as the
  // connection delivers them; the tray renders only the latest.
  const snapshot = (sequence: number, paused: boolean) =>
    ({
      sequence,
      providerChecks: [],
      sessions: [
        {
          id: 's1',
          provider: 'Codex',
          providerInstance: 'codex',
          latestTurnStatus: 'completed',
          latestModelSelection: selection,
          nextWorkModes: null,
          queue: { entries: [entry], paused, pauseReason: paused ? 'Conversation not confirmed' : null }
        }
      ]
    }) as unknown as Snapshot
  for (const receiptFirst of [false, true]) {
    await withTray(async (ui) => {
      const source = createRealWorkControlSource(async () => {
        throw new Error('The tray sends nothing itself')
      })
      const view = () => workControlView(source.read().sessions.s1!, undefined, (id) => id)
      source.update(snapshot(1, true))
      await ui.render(view())
      await ui.click('Resume')
      if (receiptFirst) await ui.finishResume(true)
      // Resume unpaused the queue, its head met the obstacle and the queue paused again.
      source.update(snapshot(2, false), true, { kind: 'sessionChanged', session: snapshot(2, false).sessions[0]! })
      source.update(snapshot(3, true), true, { kind: 'sessionChanged', session: snapshot(3, true).sessions[0]! })
      await ui.render(view())
      if (!receiptFirst) await ui.finishResume(true)
      assert.match(ui.text(), /Tried to resume just now\. Conversation not confirmed/, `receipt first: ${receiptFirst}`)
      assert.equal(ui.button('Resume')?.disabled, false)
    })
  }
})

// GEN-73: nothing steers into a compaction and nothing the queue offers stops it (the owner,
// 2026-12-08): on every provider a queued message just waits, with no Steer and no note.
test('while a compaction runs a queued message offers no Steer and waits', async () => {
  const { workControlView } = await import('../src/screens/work-control-mapping')
  const control = {
    queue: [
      {
        id: 'q1',
        text: 'Where were we?',
        options: { selection: { provider: 'claude', model: 'm', effort: null }, runtimeMode: 'default' }
      }
    ],
    paused: false,
    unpaused: 0,
    appliedGuidance: [],
    canSteer: false,
    providerSteers: false
  } as unknown as Parameters<typeof workControlView>[0]
  const compacting = { id: 't2', status: 'working', compaction: 'onReturn' } as const
  // A provider that steers otherwise (Codex) offers none into a compaction either.
  for (const providerSteers of [false, true]) {
    const view = workControlView({ ...control, providerSteers }, compacting, (id) => id, {
      followUp: 'steer',
      providerName: 'Codex'
    })
    assert.equal(view.canSteer, false, `provider steers: ${providerSteers}`)
    assert.equal(view.messages[0]!.steerUnavailable, undefined)
    assert.equal(view.messages[0]!.note, undefined, 'the tray shows it waiting; no note repeats it')
    await withTray(async (ui) => {
      await ui.render(view)
      assert.match(ui.text(), /Where were we\?/)
      assert.equal(ui.button('Steer'), undefined)
    })
  }
  // An ordinary Turn of a provider that never steers offers no Steer at all.
  const ordinary = workControlView(control, { id: 't3', status: 'working' }, (id) => id)
  assert.equal(ordinary.canSteer, false)
})
