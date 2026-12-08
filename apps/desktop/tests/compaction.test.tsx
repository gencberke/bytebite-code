import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { Compaction, HistoryItem, SessionSummary } from '../src/generated/contracts'

/** A compaction Item as the history reads it; an unfinished one carries no saved words. */
function notice(compaction: Compaction, completed = compaction.state !== 'running'): HistoryItem {
  return {
    id: `item-${compaction.state}-${compaction.trigger}`,
    sessionId: 's1',
    turnId: 't1',
    position: 1,
    kind: 'notice',
    completed,
    createdAtMs: 0,
    text: { preview: '', complete: true, byteLength: '0', revision: 'r' },
    compaction
  } as unknown as HistoryItem
}

async function withDom(
  run: (React: typeof import('react'), root: import('react-dom/client').Root, container: HTMLElement) => Promise<void>
) {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['Element', window.Element],
    ['Node', window.Node],
    ['HTMLFormElement', window.HTMLFormElement],
    ['HTMLInputElement', window.HTMLInputElement],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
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
    const container = window.document.getElementById('root')!
    const root = createRoot(container)
    try {
      await run(React, root, container)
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

// GEN-73: the compaction Item is drawn from its state in every state, whatever its saved words.
test('a compaction Item shows its notice in every state', async () => {
  await withDom(async (React, root, container) => {
    const { HistoryMessage } = await import('../src/screens/history-messages')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const show = (item: HistoryItem) =>
      React.act(async () =>
        root.render(
          <TooltipProvider>
            <HistoryMessage history={{} as never} item={item} sequence={0} active />
          </TooltipProvider>
        )
      )
    const state = () => container.querySelector('[data-slot="compaction-notice"]')?.getAttribute('data-state')
    const spinner = () => !!container.querySelector('[data-slot="spinner"]')

    await show(notice({ trigger: 'onReturn', state: 'running', skippedForQueued: false }))
    assert.equal(state(), 'running')
    assert.match(container.textContent!, /Compacting context…/)
    const automaticSpinner = spinner()
    // A manual compaction's Turn line already says it works, so its line has no spinner.
    await show(notice({ trigger: 'manual', state: 'running', skippedForQueued: false }))
    assert.equal(state(), 'running')
    assert.equal(spinner(), false)
    assert.equal(automaticSpinner, true, 'an automatic one has no Turn line and keeps its spinner')

    await show(
      notice({ trigger: 'manual', state: 'completed', tokensBefore: 29516, tokensAfter: 9196, skippedForQueued: false })
    )
    assert.match(container.textContent!, /Context compacted · 29,516 → 9,196 tokens/)
    await show(notice({ trigger: 'onReturn', state: 'completed', tokensBefore: 245031, skippedForQueued: false }))
    assert.equal(container.textContent, 'Context compacted before sending', 'tokens show only when both are known')
    await show(notice({ trigger: 'onReturn', state: 'stopped', skippedForQueued: true }))
    assert.equal(container.textContent, 'Skipped compaction to send a queued message')
    // A restart stops a running compaction with its Turn.
    await show(notice({ trigger: 'manual', state: 'stopped', skippedForQueued: false }))
    assert.equal(container.textContent, 'Context compaction stopped')
    await show(
      notice({
        trigger: 'manual',
        state: 'failed',
        failure: 'Antigravity did not compact the conversation.',
        failureDetail: 'stopReason: end_turn',
        skippedForQueued: false
      })
    )
    assert.equal(state(), 'failed')
    assert.match(container.textContent!, /Context compaction failed/)
    assert.match(container.textContent!, /Antigravity did not compact the conversation\./)
  })
})

// GEN-73: only a compaction seen running is a status region; settled history announces nothing.
test('a compaction notice is a status region only when it was running as it appeared', async () => {
  await withDom(async (React, root, container) => {
    const { HistoryMessage } = await import('../src/screens/history-messages')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const show = (item: HistoryItem, key: string) =>
      React.act(async () =>
        root.render(
          <TooltipProvider>
            <HistoryMessage key={key} history={{} as never} item={item} sequence={0} active />
          </TooltipProvider>
        )
      )
    const role = () => container.querySelector('[data-slot="compaction-notice"]')?.getAttribute('role') ?? null
    await show(notice({ trigger: 'onReturn', state: 'completed', skippedForQueued: false }), 'read-back')
    assert.equal(role(), null, 'a settled line read back')
    await show(notice({ trigger: 'onReturn', state: 'running', skippedForQueued: false }), 'live')
    assert.equal(role(), 'status')
    await show(notice({ trigger: 'onReturn', state: 'completed', skippedForQueued: false }), 'live')
    assert.equal(role(), 'status', 'its settling is announced')
  })
})

// GEN-73 (CP5): the app's own compaction stays out of the sidebar unless it fails.
test('an automatic compaction leaves the Session row as the Turn before it left it', async () => {
  const { sessionRow } = await import('../src/screens/session-list-mapping')
  const session = (patch: Partial<SessionSummary>) =>
    ({
      id: 's1',
      title: 'Ledger',
      latestTurnStatus: 'completed',
      pendingRequests: 0,
      pendingQuestions: 0,
      unread: false,
      lastActivityAtMs: 1,
      queue: { paused: false, entries: [] },
      ...patch
    }) as SessionSummary
  assert.equal(sessionRow(session({ latestTurnStatus: 'working', latestTurnCompaction: 'onReturn' })).state, 'done')
  assert.equal(sessionRow(session({ latestTurnStatus: 'completed', latestTurnCompaction: 'onReturn' })).state, 'done')
  assert.equal(sessionRow(session({ latestTurnStatus: 'failed', latestTurnCompaction: 'onReturn' })).state, 'failed')
  assert.equal(sessionRow(session({ latestTurnStatus: 'working', latestTurnCompaction: 'manual' })).state, 'working')
})

// GEN-73: Settings → General's "Compact idle sessions" saves the chosen mode. "Before the cache
// expires" is not built (slice 5), so it is not offered, and a saved one shows as what it does.
test('Compact idle sessions offers what is built and shows a saved mode as it behaves', async () => {
  await withDom(async (React, root, container) => {
    const { ApplicationSettings } = await import('../src/components/settings/application-settings')
    const { applicationSettingsView } = await import('../src/screens/settings-mapping')
    const chosen: string[] = []
    const render = (idleCompaction: 'onReturn' | 'beforeCacheExpires' | 'off') =>
      React.act(async () =>
        root.render(
          <ApplicationSettings
            view={{
              ...applicationSettingsView({
                draft: { idleCompaction },
                load: { status: 'loaded' }
              } as unknown as Parameters<typeof applicationSettingsView>[0]),
              autoContinue: false,
              save: { status: 'saved' }
            }}
            onAutoContinue={() => {}}
            onIdleCompaction={(value) => chosen.push(value)}
          />
        )
      )
    await render('onReturn')
    const select = () => container.querySelector<HTMLSelectElement>('select[aria-label="Compact idle sessions"]')!
    assert.equal(select().value, 'onReturn')
    assert.deepEqual(
      [...select().options].map((option) => option.textContent),
      ['When you return', 'Never']
    )
    assert.match(container.textContent!, /OpenCode sessions are not compacted\./)
    await React.act(async () => {
      select().value = 'off'
      select().dispatchEvent(new window.Event('change', { bubbles: true }))
    })
    assert.deepEqual(chosen, ['off'])
    await render('beforeCacheExpires')
    assert.equal(select().value, 'onReturn', 'a saved Before the cache expires compacts when you return')
  })
})
