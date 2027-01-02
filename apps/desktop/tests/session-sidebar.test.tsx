import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { Project, SessionSummary } from '../src/generated/contracts'

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

const project = (id: string, position: number, pinned = false): Project => ({
  id,
  name: id,
  pinned,
  position,
  root: `/workspace/${id}`
})

const session = (id: string, projectId: string | null, createdAtMs: number, pinned = false): SessionSummary => ({
  id,
  projectId,
  title: id,
  provider: 'Codex',
  providerInstance: 'default',
  workspace: '/workspace',
  pinned,
  unread: false,
  queue: { entries: [], paused: false, pauseReason: null },
  providerConversationReference: null,
  nextWorkModes: null,
  createdAtMs,
  lastActivityAtMs: 0,
  continuationUnavailableReason: null,
  latestTurnStatus: 'completed',
  latestTurnPreview: null,
  latestModelSelection: { provider: 'Codex', model: 'example-model', effort: null },
  pendingRequests: 0,
  pendingQuestions: 0
})

/** Runs `body` with a JSDOM window as the global DOM, then restores the globals. */
async function inDom(body: (window: JSDOM['window']) => Promise<void>) {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const { window } = dom
  const globals = {
    window,
    document: window.document,
    navigator: window.navigator,
    HTMLElement: window.HTMLElement,
    Element: window.Element,
    Node: window.Node,
    MutationObserver: window.MutationObserver,
    CustomEvent: window.CustomEvent,
    DOMRect: window.DOMRect,
    ResizeObserver: class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
    getComputedStyle: window.getComputedStyle.bind(window),
    IS_REACT_ACT_ENVIRONMENT: true
  }
  const saved = Object.keys(globals).map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)] as const)
  for (const [name, value] of Object.entries(globals))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  try {
    await body(window)
  } finally {
    window.close()
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
}

test('a read Done mark fades on the clock without preparing menus, and a selected Session opens its group', async () => {
  await inDom(async (window) => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { PresentationClock } = await import('../src/lib/presentation-clock')
    const { SessionSidebar } = await import('../src/screens/session-sidebar')
    const listeners = new Set<() => void>()
    let now = 0
    const clock = {
      now: () => now,
      subscribe(listener: () => void) {
        listeners.add(listener)
        return () => {
          listeners.delete(listener)
        }
      }
    }
    const projects = [project('Open', 0), project('Folded', 1, true)]
    const sessions = [
      session('b', 'Folded', 100),
      session('top', 'Folded', 10, true),
      session('a', 'Folded', 100),
      session('folder', null, 500),
      session('open', 'Open', 110)
    ]
    const container = window.document.getElementById('root')!
    let root = createRoot(container)
    const menus: string[] = []
    const noOp = () => {}
    const show = (selected?: string) =>
      React.act(async () =>
        root.render(
          <TooltipProvider>
            <PresentationClock.Provider value={clock}>
              <SessionSidebar
                projects={projects}
                sessions={sessions}
                selected={selected}
                onRenameDone={noOp}
                onNew={noOp}
                onSelect={noOp}
                onCommand={async () => true}
                commandId={() => 'test'}
                sessionActions={(session) => {
                  menus.push(session.id)
                  return {
                    onRename: noOp,
                    onTogglePin: noOp,
                    onToggleUnread: noOp,
                    onDelete: noOp
                  }
                }}
              />
            </PresentationClock.Provider>
          </TooltipProvider>
        )
      )
    const rowIds = (root: ParentNode = container) =>
      [...root.querySelectorAll('[data-session-row-id]')].map((node) => node.getAttribute('data-session-row-id'))
    const folded = () => container.querySelector<HTMLElement>('[data-project-id="Folded"]')!
    try {
      await show()
      assert.deepEqual(rowIds(), ['top', 'a', 'b', 'open', 'folder'])
      menus.length = 0
      await React.act(async () => folded().querySelector<HTMLButtonElement>('button[aria-expanded]')!.click())
      assert.deepEqual(rowIds(), ['top', 'open', 'folder'])
      assert.ok(!menus.includes('a') && !menus.includes('b'), 'folding does not prepare the hidden Sessions')
      menus.length = 0
      const openRow = container.querySelector('[data-session-row-id="open"]')!
      assert.ok(openRow.querySelector('[data-slot="provider-mark"][title="Codex"]'))
      assert.doesNotMatch(openRow.textContent!, /example-model/)
      const tick = (time: number) =>
        React.act(async () => {
          now = time
          for (const listener of listeners) listener()
        })
      // A read Done keeps its mark for 30 seconds after it finished; no row shows an age (GEN-290).
      assert.match(openRow.textContent!, /Done/)
      assert.doesNotMatch(openRow.textContent!, /\bnow\b/)
      await tick(29_999)
      assert.match(openRow.textContent!, /Done/)
      await tick(30_000)
      assert.doesNotMatch(openRow.textContent!, /Done/)
      assert.deepEqual(menus, [], 'clock ticks do not prepare Session menus')
      await show('top')
      assert.deepEqual(rowIds(folded()), [], 'a pinned Session shows under Pinned, so its Project stays folded')
      await show('b')
      assert.deepEqual(rowIds(folded()), ['a', 'b'])
      // Recents folds from its heading the same way and opens for a selected Session without a Project.
      const recents = container.querySelector<HTMLElement>('section[aria-label="Recents"]')!
      const heading = recents.querySelector<HTMLButtonElement>('button[aria-expanded]')!
      await React.act(async () => heading.click())
      assert.equal(heading.getAttribute('aria-expanded'), 'false')
      assert.deepEqual(rowIds(), ['top', 'a', 'b', 'open'])
      await show('open')
      assert.deepEqual(rowIds(recents), [], 'selecting a Session in a Project leaves Recents folded')
      await show()
      assert.deepEqual(rowIds(recents), [], 'an empty selection leaves Recents folded')
      await show('folder')
      assert.equal(heading.getAttribute('aria-expanded'), 'true')
      assert.deepEqual(rowIds(recents), ['folder'])
      // Folds outlive the list: a relaunch, or a hidden sidebar shown again, keeps them, also for the
      // group of the Session already selected.
      const reopen = async (selected?: string) => {
        await React.act(async () => root.unmount())
        root = createRoot(container)
        await show(selected)
      }
      await React.act(async () => heading.click())
      await React.act(async () => folded().querySelector<HTMLButtonElement>('button[aria-expanded]')!.click())
      await reopen()
      assert.deepEqual(rowIds(), ['top', 'open'])
      await reopen('b')
      assert.deepEqual(rowIds(folded()), [])
      await show('a')
      assert.deepEqual(rowIds(folded()), ['a', 'b'], 'a new selection still opens its group')
      await reopen()
      assert.deepEqual(rowIds(), ['top', 'a', 'b', 'open'], 'an opened group stays open')
      window.localStorage.setItem('bytebite.foldedGroups', '{')
      await reopen()
      assert.deepEqual(rowIds(), ['top', 'a', 'b', 'open', 'folder'], 'an unreadable value opens every group')
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})

test('a group lists its newest five Sessions and the ones waiting past them, then Show more and Show less', async () => {
  await inDom(async (window) => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { SessionSidebar } = await import('../src/screens/session-sidebar')
    const numbered = (prefix: string, count: number, projectId: string | null) =>
      Array.from({ length: count }, (_, index) => session(`${prefix}${index + 1}`, projectId, 1_000 - index))
    const big = numbered('b', 12, 'Big')
    // Past the first five: background tasks, a working Turn, an unread failure, a read failure and a
    // pending question.
    big[8] = { ...big[8]!, latestTurnStatus: 'working' }
    big[9] = { ...big[9]!, latestTurnStatus: 'failed', unread: true }
    big[10] = { ...big[10]!, latestTurnStatus: 'failed' }
    big[11] = { ...big[11]!, pendingRequests: 1, pendingQuestions: 1 }
    const sessions = [
      ...big,
      ...numbered('h', 32, 'Huge'),
      ...numbered('p', 7, 'Big').map((row) => ({ ...row, pinned: true })),
      ...numbered('r', 7, null)
    ]
    const container = window.document.getElementById('root')!
    const root = createRoot(container)
    const noOp = () => {}
    const show = (selected?: string) =>
      React.act(async () =>
        root.render(
          <TooltipProvider>
            <SessionSidebar
              projects={[project('Big', 0), project('Huge', 1)]}
              sessions={sessions}
              backgroundTaskSessions={new Map([['b6', { hasAgent: false, hasCommand: true }]])}
              selected={selected}
              onRenameDone={noOp}
              onNew={noOp}
              onSelect={noOp}
              onCommand={async () => true}
              commandId={() => 'test'}
              sessionActions={() => ({ onRename: noOp, onTogglePin: noOp, onToggleUnread: noOp, onDelete: noOp })}
            />
          </TooltipProvider>
        )
      )
    const group = (label: string) => container.querySelector<HTMLElement>(`section[aria-label="${label}"]`)!
    const rowIds = (root: ParentNode) =>
      [...root.querySelectorAll('[data-session-row-id]')].map((node) => node.getAttribute('data-session-row-id'))
    const rows = (label: string) => rowIds(group(label))
    const control = (label: string, slot: 'more' | 'less') =>
      group(label).querySelector<HTMLButtonElement>(`button[data-slot="show-${slot}-sessions"]`)
    const press = (button: HTMLButtonElement | null) =>
      React.act(async () => {
        assert.ok(button, 'the control is listed')
        button.focus()
        button.click()
      })
    try {
      await show()
      assert.deepEqual(rows('Big'), ['b1', 'b2', 'b3', 'b4', 'b5', 'b6', 'b9', 'b10', 'b12'])
      assert.equal(control('Big', 'more')?.textContent, 'Show 3 more')
      assert.equal(control('Big', 'less'), null)
      // Pinned Sessions have their own group and no limit; Recents lists the same way as a Project.
      assert.deepEqual(rows('Pinned'), ['p1', 'p2', 'p3', 'p4', 'p5', 'p6', 'p7'])
      assert.deepEqual(rows('Recents'), ['r1', 'r2', 'r3', 'r4', 'r5'])
      assert.equal(control('Recents', 'more')?.textContent, 'Show 2 more')

      // The selected Session stays listed past the limit.
      await show('b7')
      assert.deepEqual(rows('Big'), ['b1', 'b2', 'b3', 'b4', 'b5', 'b6', 'b7', 'b9', 'b10', 'b12'])
      assert.equal(control('Big', 'more')?.textContent, 'Show 2 more')

      // Show more lists the rest and hands keyboard focus to Show less; Show less hands it back.
      const more = control('Big', 'more')!
      assert.equal(more.type, 'button')
      assert.notEqual(more.tabIndex, -1)
      await press(more)
      assert.deepEqual(
        rows('Big'),
        big.map((row) => row.id)
      )
      assert.equal(control('Big', 'more'), null)
      assert.equal(window.document.activeElement, control('Big', 'less'))
      await press(control('Big', 'less'))
      assert.deepEqual(rows('Big'), ['b1', 'b2', 'b3', 'b4', 'b5', 'b6', 'b7', 'b9', 'b10', 'b12'])
      assert.equal(window.document.activeElement, control('Big', 'more'))

      // A long group reveals 25 at a time and can fold back before it is shown in full.
      assert.equal(rows('Huge').length, 5)
      assert.equal(control('Huge', 'more')?.textContent, 'Show 25 more')
      await press(control('Huge', 'more'))
      assert.equal(rows('Huge').length, 30)
      assert.equal(control('Huge', 'more')?.textContent, 'Show 2 more')
      assert.ok(control('Huge', 'less'))
      assert.equal(window.document.activeElement, control('Huge', 'more'), 'focus stays on a row that stays')
      await press(control('Huge', 'more'))
      assert.equal(rows('Huge').length, 32)
      assert.equal(window.document.activeElement, control('Huge', 'less'))
      // Each group keeps its own count.
      assert.deepEqual(rows('Recents'), ['r1', 'r2', 'r3', 'r4', 'r5'])
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})

test('peeking borrows the status bar, preserves the draft and keeps a dragging row connected until release', async () => {
  await inDom(async (window) => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { AppShell } = await import('../src/components/app-shell/app-shell')
    const container = window.document.getElementById('root')!
    const root = createRoot(container)
    const changes: boolean[] = []
    const peek = () => container.querySelector('[aria-label="Sessions"]')
    const enter = () =>
      React.act(async () => {
        container
          .querySelector('[data-slot="sidebar-edge"]')!
          .dispatchEvent(new window.MouseEvent('pointerover', { bubbles: true }))
      })
    try {
      await React.act(async () =>
        root.render(
          <TooltipProvider>
            <AppShell
              sidebarCollapsed
              onSidebarCollapsedChange={(collapsed) => changes.push(collapsed)}
              sidebar={<div data-session-row-id="one">First</div>}
              statusBar={<footer>Settings</footer>}
            >
              <textarea />
            </AppShell>
          </TooltipProvider>
        )
      )
      const draft = container.querySelector('textarea')!
      draft.value = 'unfinished'
      draft.focus()
      await enter()
      assert.equal(window.document.activeElement, draft)
      assert.equal(peek()?.querySelector('footer')?.textContent, 'Settings')
      assert.equal(container.querySelectorAll('footer').length, 1)
      await React.act(async () => {
        peek()!.dispatchEvent(new window.MouseEvent('pointerout', { bubbles: true, relatedTarget: draft }))
      })
      assert.equal(peek(), null)
      assert.ok(container.querySelector('[data-slot="app-panel"] footer'))
      await enter()
      const row = peek()!.querySelector('[data-session-row-id]')!
      await React.act(async () => {
        row.dispatchEvent(new window.MouseEvent('pointerout', { buttons: 1, bubbles: true, relatedTarget: draft }))
      })
      assert.ok(row.isConnected)
      await React.act(async () => {
        window.dispatchEvent(new window.MouseEvent('pointerup'))
      })
      assert.equal(peek(), null)
      await enter()
      const keys: string[] = []
      draft.addEventListener('keydown', (event) => keys.push(event.key))
      await React.act(async () => {
        draft.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
      })
      assert.deepEqual(keys, [], 'Escape must not reach the focused Composer')
      assert.equal(peek(), null)
      assert.equal(container.querySelector('textarea')?.value, 'unfinished')
      assert.deepEqual(changes, [])
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})

test('a quick sidebar reversal keeps the scroll position without keeping its watches active', async () => {
  await inDom(async (window) => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { AppShell } = await import('../src/components/app-shell/app-shell')
    const container = window.document.getElementById('root')!
    const root = createRoot(container)
    let watching = 0
    function List() {
      React.useEffect(() => {
        watching++
        return () => {
          watching--
        }
      }, [])
      return <div data-list="" />
    }
    const render = (collapsed: boolean) =>
      React.act(async () =>
        root.render(
          <TooltipProvider>
            <AppShell sidebarCollapsed={collapsed} onSidebarCollapsedChange={() => {}} sidebar={<List />}>
              <textarea />
            </AppShell>
          </TooltipProvider>
        )
      )
    try {
      await render(false)
      const list = () => container.querySelector<HTMLElement>('[data-list]')
      list()!.scrollTop = 960
      await render(true)
      assert.equal(watching, 0)
      assert.equal(container.querySelector('[aria-label="Resize sidebar"]'), null)
      await render(false)
      assert.equal(list()?.scrollTop, 960)
      assert.equal(watching, 1)
      await render(true)
      await React.act(() => new Promise<void>((resolve) => setTimeout(resolve, 850)))
      assert.equal(list(), null, 'a sidebar left closed releases the list')
      assert.equal(watching, 0)
    } finally {
      await React.act(() => root.unmount())
    }
  })
})

test('typing outside Activity does not schedule more pointer listeners as the list grows', async (t) => {
  await inDom(async (window) => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { SessionSidebar } = await import('../src/screens/session-sidebar')
    const { document } = window
    const root = createRoot(document.getElementById('root')!)
    const sessions = Array.from({ length: 40 }, (_, i) => session(String(i), null, i))
    const noOp = () => {}
    const registrations = t.mock.method(document, 'addEventListener')
    const typingCost = async (count: number) => {
      await React.act(async () =>
        root.render(
          <TooltipProvider>
            <textarea />
            <SessionSidebar
              view="activity"
              projects={[]}
              sessions={sessions.slice(0, count)}
              onRenameDone={noOp}
              onNew={noOp}
              onSelect={noOp}
              onCommand={async () => true}
              commandId={() => 'test'}
              sessionActions={() => ({ onRename: noOp, onTogglePin: noOp, onToggleUnread: noOp, onDelete: noOp })}
            />
          </TooltipProvider>
        )
      )
      assert.equal(document.querySelectorAll('[data-session-row-id]').length, count)
      const field = document.querySelector('textarea')!
      field.focus()
      registrations.mock.resetCalls()
      field.dispatchEvent(new window.KeyboardEvent('keydown', { bubbles: true, key: 'a' }))
      return registrations.mock.calls.filter(({ arguments: [type] }) => type.startsWith('pointer')).length
    }
    try {
      const single = await typingCost(1)
      assert.equal(await typingCost(40), single)
    } finally {
      registrations.mock.restore()
      await React.act(async () => root.unmount())
    }
  })
})

test('a Project orders its own Sessions, and its right-click menu changes that order', async () => {
  await inDom(async (window) => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { SessionSidebar } = await import('../src/screens/session-sidebar')
    const rows = [
      { ...session('b', 'One', 3), lastActivityAtMs: 30 },
      // Its events are the newest, but its Turn started before the others were last active.
      {
        ...session('c', 'One', 2),
        lastActivityAtMs: 99,
        latestTurnStatus: 'working' as const,
        latestTurnStartedAtMs: 5
      },
      { ...session('a', 'One', 1), lastActivityAtMs: 20 }
    ]
    const sessions = [...rows, ...rows.map((row) => ({ ...row, id: `${row.id}2`, projectId: 'Two' }))]
    const container = window.document.getElementById('root')!
    const root = createRoot(container)
    const noOp = () => {}
    const chosen: [string, string][] = []
    const show = (projectSort?: Record<string, 'activity' | 'name'>) =>
      React.act(async () =>
        root.render(
          <TooltipProvider>
            <SessionSidebar
              projects={[project('One', 0), project('Two', 1)]}
              sessions={sessions}
              projectSort={projectSort}
              onProjectSortChange={(key, sort) => chosen.push([key, sort])}
              onRenameDone={noOp}
              onNew={noOp}
              onSelect={noOp}
              onCommand={async () => true}
              commandId={() => 'test'}
              sessionActions={() => ({ onRename: noOp, onTogglePin: noOp, onToggleUnread: noOp, onDelete: noOp })}
            />
          </TooltipProvider>
        )
      )
    const group = (label: string) => container.querySelector<HTMLElement>(`section[aria-label="${label}"]`)!
    const ids = (label: string) =>
      [...group(label).querySelectorAll('[data-session-row-id]')].map((node) =>
        node.getAttribute('data-session-row-id')
      )
    try {
      await show()
      assert.deepEqual(ids('One'), ['b', 'c', 'a'])
      await show({ One: 'activity' })
      assert.deepEqual(ids('One'), ['b', 'a', 'c'])
      assert.deepEqual(ids('Two'), ['b2', 'c2', 'a2'], 'another Project keeps its order')
      await show({ One: 'name' })
      assert.deepEqual(ids('One'), ['a', 'b', 'c'])

      await React.act(async () => {
        group('One')
          .querySelector('button')!
          .dispatchEvent(new window.MouseEvent('contextmenu', { bubbles: true, cancelable: true }))
      })
      const item = (role: string, text: string) =>
        [...window.document.querySelectorAll<HTMLElement>(`[role="${role}"]`)].find(
          (entry) => entry.textContent === text
        )!
      await React.act(async () => item('menuitem', 'Sort sessions').click())
      assert.equal(item('menuitemradio', 'Name').getAttribute('aria-checked'), 'true')
      await React.act(async () => item('menuitemradio', 'Last activity').click())
      assert.deepEqual(chosen, [['One', 'activity']])
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})
