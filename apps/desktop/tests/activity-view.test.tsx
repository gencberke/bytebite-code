import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { ActivityGrouping } from '../src/lib/activity-grouping'
import type { Project, SessionSummary, WorkspaceCheckout } from '../src/generated/contracts'

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

const minute = 60_000
// Local wall-clock times, so the date groups follow this machine's calendar like the app's.
const at = (month: number, day: number, hour: number, minutes = 0, year = 2026) =>
  new Date(year, month - 1, day, hour, minutes).getTime()
const now = at(11, 29, 10)

const project = (id: string, position: number): Project => ({ id, name: id, pinned: false, position, root: `/${id}` })

const session = (id: string, patch: Partial<SessionSummary> = {}): SessionSummary => ({
  id,
  projectId: 'app',
  title: id,
  provider: 'Codex',
  providerInstance: 'default',
  workspace: '/workspace',
  pinned: false,
  unread: false,
  queue: { entries: [], paused: false, pauseReason: null },
  providerConversationReference: null,
  nextWorkModes: null,
  createdAtMs: 1,
  lastActivityAtMs: now,
  continuationUnavailableReason: null,
  latestTurnStatus: 'completed',
  latestTurnPreview: null,
  latestModelSelection: { provider: 'Codex', model: 'example-model', effort: null },
  pendingRequests: 0,
  pendingQuestions: 0,
  ...patch
})

const projects = [project('app', 0), project('docs', 1)]
const sessions = [
  session('loose', { projectId: null, lastActivityAtMs: at(11, 29, 9) }),
  session('question', { pendingRequests: 1, pendingQuestions: 1, lastActivityAtMs: now - 2 * minute }),
  session('approve-old', { pendingRequests: 1, lastActivityAtMs: now - 30 * minute }),
  session('err', { latestTurnStatus: 'failed', unread: true, lastActivityAtMs: now - 5 * minute }),
  session('approve', { pendingRequests: 2, pendingQuestions: 1, lastActivityAtMs: now - minute }),
  session('run', { latestTurnStatus: 'working', lastActivityAtMs: now - 10 * minute }),
  session('bg', { lastActivityAtMs: now - 20 * minute }),
  session('pinned', { pinned: true, projectId: 'docs', lastActivityAtMs: at(11, 28, 15) }),
  session('tie-b', { lastActivityAtMs: at(11, 27, 12) }),
  session('tie-a', { lastActivityAtMs: at(11, 27, 12) }),
  session('old', { lastActivityAtMs: at(12, 31, 18, 0, 2025) })
]
const background = new Map([
  ['bg', { hasAgent: false, hasCommand: true }],
  ['run', { hasAgent: false, hasCommand: true }]
])

const attentionOnly = { attention: true, lastActivity: false }
const datesOnly = { attention: false, lastActivity: true }

type ShownProps = {
  mobile?: boolean
  otherRows?: SessionSummary[]
  readPreview?: (id: string) => Promise<{ prompt: string; reply: string }>
  view?: 'projects' | 'activity'
  grouping?: ActivityGrouping
  rows?: SessionSummary[]
  readAtMs?: Record<string, number>
  background?: typeof background
  selected?: string
  renaming?: string
  checkouts?: ReadonlyMap<string, WorkspaceCheckout>
}

async function withSidebar(
  verify: (sidebar: {
    show(props: ShownProps): Promise<void>
    sections(): [string, string[]][]
    card(id: string): HTMLElement
    tick(time: number): Promise<void>
    container: HTMLElement
    selected: string[]
    commands: string[]
    viewChanges: string[]
    groupingChanges: ActivityGrouping[]
    act: (run: () => void) => Promise<void>
  }) => Promise<void>
) {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const { window } = dom
  const globals = {
    window,
    document: window.document,
    navigator: window.navigator,
    HTMLElement: window.HTMLElement,
    NodeFilter: window.NodeFilter,
    HTMLInputElement: window.HTMLInputElement,
    HTMLButtonElement: window.HTMLButtonElement,
    Document: window.Document,
    DocumentFragment: window.DocumentFragment,
    Event: window.Event,
    Element: window.Element,
    Node: window.Node,
    MutationObserver: window.MutationObserver,
    CustomEvent: window.CustomEvent,
    // The view button's order menu measures and positions itself.
    DOMRect: window.DOMRect,
    MouseEvent: window.MouseEvent,
    PointerEvent: window.PointerEvent ?? window.MouseEvent,
    KeyboardEvent: window.KeyboardEvent,
    requestAnimationFrame: window.requestAnimationFrame.bind(window),
    cancelAnimationFrame: window.cancelAnimationFrame.bind(window),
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
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { PresentationClock } = await import('../src/lib/presentation-clock')
    const { SessionSidebar } = await import('../src/screens/session-sidebar')
    const listeners = new Set<() => void>()
    let time = now
    const clock = {
      now: () => time,
      subscribe(listener: () => void) {
        listeners.add(listener)
        return () => {
          listeners.delete(listener)
        }
      }
    }
    const container = window.document.getElementById('root')!
    const root = createRoot(container)
    const selected: string[] = []
    const commands: string[] = []
    const viewChanges: string[] = []
    const groupingChanges: ActivityGrouping[] = []
    const noOp = () => {}
    let current: ShownProps = {}
    const show = (props: typeof current) => {
      current = { ...current, ...props }
      return React.act(async () =>
        root.render(
          <TooltipProvider>
            <PresentationClock.Provider value={clock}>
              <SessionSidebar
                id="local"
                device={current.otherRows ? { name: 'MacBook', online: true, kind: 'laptop' } : undefined}
                others={
                  current.otherRows
                    ? [
                        {
                          id: 'office',
                          remote: true,
                          device: { name: 'Windows', online: true },
                          sessions: current.otherRows,
                          projects,
                          onSelect: (id) => selected.push('office/' + id),
                          onRenameDone: noOp,
                          onNew: noOp,
                          commandId: () => 'other',
                          onCommand: async () => true,
                          sessionActions: () => ({
                            onRename: noOp,
                            onTogglePin: noOp,
                            onToggleUnread: noOp,
                            onDelete: noOp
                          })
                        }
                      ]
                    : undefined
                }
                readPreview={current.readPreview}
                projects={projects}
                sessions={current.rows ?? sessions}
                backgroundTaskSessions={current.background ?? background}
                readAtMs={current.readAtMs}
                selected={'selected' in current ? current.selected : 'loose'}
                renaming={current.renaming}
                view={current.view}
                mobile={current.mobile}
                activityGrouping={current.grouping}
                onViewChange={(view) => viewChanges.push(view)}
                onActivityGroupingChange={(grouping) => groupingChanges.push(grouping)}
                checkouts={current.checkouts}
                onRenameDone={noOp}
                onNew={noOp}
                onSelect={(id) => selected.push(id)}
                onCommand={async (command) => {
                  commands.push(command.kind)
                  return true
                }}
                commandId={() => 'test'}
                sessionActions={() => ({
                  onRename: noOp,
                  onTogglePin: noOp,
                  onToggleUnread: noOp,
                  onDelete: noOp
                })}
              />
            </PresentationClock.Provider>
          </TooltipProvider>
        )
      )
    }
    const sections = () =>
      [...container.querySelectorAll<HTMLElement>('[data-slot="session-section"]')].map(
        (section) =>
          [
            section.getAttribute('aria-label')!,
            [...section.querySelectorAll('[data-session-row-id]')].map((node) =>
              node.getAttribute('data-session-row-id')!
            )
          ] as [string, string[]]
      )
    const card = (id: string) =>
      container
        .querySelector<HTMLElement>(`[data-session-row-id="${id}"]`)!
        .querySelector<HTMLElement>('[role="button"]')!
    const tick = (next: number) =>
      React.act(async () => {
        time = next
        for (const listener of listeners) listener()
      })
    try {
      await verify({
        show,
        sections,
        card,
        tick,
        container,
        selected,
        commands,
        viewChanges,
        groupingChanges,
        act: (run) => React.act(async () => run())
      })
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    window.close()
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
}

const listed = (groups: [string, string[]][]) => groups.flatMap(([, ids]) => ids)

test("a card's latest reply drops Markdown marks and keeps code and commands as written", async () => {
  const { sessionRow } = await import('../src/screens/session-list-mapping')
  const reply = (latestTurnPreview: string, pendingRequests = 0) =>
    sessionRow(session('preview', { latestTurnPreview, pendingRequests })).preview

  for (const [line, shown] of [
    ['**ByteBite Code Native 0.5.0 kuruldu.** Uygulama açık.', 'ByteBite Code Native 0.5.0 kuruldu. Uygulama açık.'],
    // The engine's cut can take the closing half.
    ['**Her versiyon yükseltmede 84 dakika', 'Her versiyon yükseltmede 84 dakika'],
    ['Archived bölümünü düzelttim ve `gen-41', 'Archived bölümünü düzelttim ve gen-41'],
    ['See [the plan](docs/plan.md) and [status](docs/sta', 'See the plan and status'],
    ['## Result **Fixed `a_b` in *two* places**', 'Result Fixed a_b in two places'],
    ['- [x] Run `__init__` over `src/**/*.ts`', 'Run __init__ over src/**/*.ts'],
    ['snake_case_name, 2 * 3 * 4 and src/**/*.ts stay', 'snake_case_name, 2 * 3 * 4 and src/**/*.ts stay']
  ] as const)
    assert.equal(reply(line), shown)

  assert.equal(reply('```'), undefined)
  const command = 'Wants to run echo `date` **/*.ts __tests__'
  assert.equal(reply(command, 1), command)
})

test('Attention puts errors, then approvals, then questions in Needs you, running work in Working and the rest in Recent', async () => {
  await withSidebar(async ({ show, sections, card, container }) => {
    await show({ view: 'activity', grouping: attentionOnly })
    assert.deepEqual(sections(), [
      ['Needs you', ['err', 'approve', 'approve-old', 'question']],
      ['Working', ['run']],
      ['Recent', ['bg', 'loose', 'pinned', 'tie-a', 'tie-b', 'old']]
    ])
    const ids = listed(sections())
    assert.equal(new Set(ids).size, sessions.length, 'every Session, pinned and projectless included, appears once')
    assert.equal(ids.length, sessions.length)
    const needsYou = container.querySelector('[aria-label="Needs you"]')!
    assert.match(needsYou.textContent!, /Needs approval/, "Needs you says why by each card's mark")
    card('approve').focus()
    assert.equal(card('approve').getAttribute('aria-description'), 'Needs approval, app')
    assert.match(container.querySelector('[data-session-row-id="loose"]')!.textContent!, /Without a project/)
    const cardText = (id: string) => container.querySelector(`[data-session-row-id="${id}"]`)!.textContent!
    assert.match(cardText('run'), /10m/, 'a working card dates its last activity')
    assert.match(cardText('bg'), /20m/)
    assert.equal(card('bg').getAttribute('aria-description'), 'Background tasks running, app')
    assert.match(cardText('loose'), /1h/, 'a settled card dates its last activity')
    for (const id of ['approve', 'question']) {
      assert.ok(card(id).querySelector('[data-slot="activity-age"]'))
    }
    assert.equal(card('loose').getAttribute('aria-current'), 'true', 'the selected Session stays selected')
    // GEN-245: a held queue waits for the user's Resume, so it needs them, after every Request.
    const entry = {
      id: 'q1',
      text: 'queued',
      modelSelection: { provider: 'Codex', model: 'example-model', effort: null },
      runtimeMode: 'default',
      workModes: null
    }
    const held = session('held', {
      queue: { entries: [entry], paused: true, pauseReason: null },
      lastActivityAtMs: now
    })
    await show({ rows: [...sessions, held] })
    assert.deepEqual(sections()[0], ['Needs you', ['err', 'approve', 'approve-old', 'question', 'held']])
    assert.match(cardText('held'), /Queue paused/, 'a held card keeps the pause mark')
    assert.equal(card('held').querySelector('[data-slot="activity-age"]')?.textContent, 'now')
    await show({ rows: [...sessions, { ...held, queue: { ...held.queue, paused: false } }] })
    assert.deepEqual(sections()[0], ['Needs you', ['err', 'approve', 'approve-old', 'question']])
    assert.ok(sections()[2]![1].includes('held'), 'after Resume it is recent work again')
    // A failure is news until read, as its mark is; a waiting Request stays until answered.
    await show({ rows: sessions.map((row) => (row.id === 'err' ? { ...row, unread: false } : row)) })
    assert.deepEqual(sections()[0], ['Needs you', ['approve', 'approve-old', 'question']])
    assert.ok(sections()[2]![1].includes('err'), 'a read failure moves to Recent')
    await show({ rows: sessions.filter((row) => !['err', 'approve', 'approve-old', 'question'].includes(row.id)) })
    assert.deepEqual(
      sections().map(([label]) => label),
      ['Working', 'Recent'],
      'an empty section disappears'
    )
  })
})

test('a preview moves from Done to Recent as its mark gives way to the background ring 30 seconds after reading', async () => {
  await withSidebar(async ({ show, sections, card, tick }) => {
    const preview = session('bg', { lastActivityAtMs: now, unread: true })
    const mark = () => card('bg').querySelector('[data-slot="session-state-icon"]')?.textContent
    await show({ view: 'activity', grouping: attentionOnly, rows: [preview] })
    await tick(now + 60_000)
    assert.equal(mark(), 'Done', 'unread completion does not expire')
    assert.deepEqual(sections(), [['Done', ['bg']]])
    await show({ rows: [{ ...preview, unread: false }], readAtMs: { bg: now + 60_000 } })
    await tick(now + 89_999)
    assert.deepEqual(sections(), [['Done', ['bg']]])
    assert.equal(mark(), 'Done')
    await tick(now + 90_000)
    assert.equal(mark(), 'Background tasks running')
    assert.deepEqual(sections(), [['Recent', ['bg']]])
    await show({ background: new Map() })
    assert.equal(mark(), undefined, 'ending the preview clears the ring')
  })
})

test('Done orders completions by activity and releases each read card to its own day', async () => {
  await withSidebar(async ({ show, sections, tick }) => {
    const rows = [
      session('older', { lastActivityAtMs: at(11, 28, 10), unread: true }),
      session('first', { lastActivityAtMs: now - 10_000 }),
      session('second'),
      session('running', { latestTurnStatus: 'working' })
    ]
    await show({ view: 'activity', grouping: datesOnly, rows })
    assert.deepEqual(sections(), [
      ['Working', ['running']],
      ['Done', ['second', 'first', 'older']]
    ])
    await tick(now + 20_000)
    assert.deepEqual(sections().slice(1), [
      ['Done', ['second', 'older']],
      ['Today', ['first']]
    ])
    await tick(now + 30_000)
    assert.deepEqual(sections().slice(1), [
      ['Done', ['older']],
      ['Today', ['second', 'first']]
    ])
  })
})

test('Last activity shows Working, then local dates newest first, and turns its labels over at midnight', async () => {
  await withSidebar(async ({ show, sections, tick }) => {
    await show({ view: 'activity', grouping: datesOnly })
    const groups = sections()
    assert.deepEqual(groups.slice(0, 3), [
      ['Working', ['run']],
      ['Today', ['approve', 'question', 'err', 'bg', 'approve-old', 'loose']],
      ['Yesterday', ['pinned']]
    ])
    const [older, oldest] = groups.slice(3)
    assert.deepEqual(older![1], ['tie-a', 'tie-b'], 'equal times keep their order by Session ID')
    const friday = new Date(at(11, 27, 12))
    assert.equal(older![0], friday.toLocaleDateString(undefined, { weekday: 'long' }))
    assert.match(oldest![0], /2025/, 'a date in another year names its year')
    assert.deepEqual(oldest![1], ['old'])
    assert.equal(groups.length, 5)

    await tick(at(11, 29, 23, 59))
    assert.equal(sections()[1]![0], 'Today', 'the labels hold until midnight')
    await tick(at(11, 30, 0, 1))
    const after = sections()
    assert.deepEqual(after[1], ['Yesterday', ['approve', 'question', 'err', 'bg', 'approve-old', 'loose']])
    assert.equal(after[2]![1][0], 'pinned')
    assert.equal(
      after[3]![0],
      friday.toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric' }),
      'Monday brings back the full date for Friday even though it is only three days ago'
    )
  })
})

test('both groups start on and an older approval stays above Working until answered', async () => {
  await withSidebar(async ({ show, sections }) => {
    const approval = session('approval', { pendingRequests: 1, lastActivityAtMs: at(11, 28, 16) })
    const rest = [
      session('running', { latestTurnStatus: 'working' }),
      session('today', { lastActivityAtMs: now - minute }),
      session('earlier', { lastActivityAtMs: at(11, 28, 9) })
    ]
    await show({ view: 'activity', rows: [approval, ...rest] })
    assert.deepEqual(sections(), [
      ['Needs you', ['approval']],
      ['Working', ['running']],
      ['Today', ['today']],
      ['Yesterday', ['earlier']]
    ])
    await show({ rows: [{ ...approval, pendingRequests: 0 }, ...rest] })
    assert.deepEqual(sections(), [
      ['Working', ['running']],
      ['Today', ['today']],
      ['Yesterday', ['approval', 'earlier']]
    ])
    await show({ grouping: { attention: false, lastActivity: false }, rows: [approval, ...rest] })
    assert.deepEqual(sections(), [
      ['Working', ['running']],
      ['Recent', ['today', 'approval', 'earlier']]
    ])
  })
})

test('running work keeps its place while its Turns produce events, and moves when a Turn starts', async () => {
  await withSidebar(async ({ show, sections }) => {
    const working = (id: string, startedAgo: number, activeAgo: number) =>
      session(id, {
        latestTurnStatus: 'working',
        latestTurnStartedAtMs: now - startedAgo * minute,
        lastActivityAtMs: now - activeAgo * minute
      })
    for (const grouping of [attentionOnly, datesOnly]) {
      await show({ view: 'activity', grouping, rows: [working('first', 9, 5), working('second', 4, 3)] })
      assert.deepEqual(sections(), [['Working', ['second', 'first']]])
      // A message or tool call in the older Turn is newer activity, not a newer Turn.
      await show({ rows: [working('first', 9, 0), working('second', 4, 3)] })
      assert.deepEqual(sections(), [['Working', ['second', 'first']]])
      await show({ rows: [working('first', 1, 0), working('second', 4, 3)] })
      assert.deepEqual(sections(), [['Working', ['first', 'second']]], 'a new Turn leads')
    }
  })
})

test('a Session whose state changes moves once to its new section and keeps keyboard focus', async () => {
  await withSidebar(async ({ show, sections, card, act, container, tick }) => {
    await show({ view: 'activity', grouping: attentionOnly })
    await act(() => card('run').focus())
    assert.equal(container.ownerDocument.activeElement, card('run'))
    const finished = sessions.map((row) =>
      row.id === 'run' ? { ...row, latestTurnStatus: 'completed' as const, lastActivityAtMs: now } : row
    )
    await show({ rows: finished })
    assert.deepEqual(sections()[1], ['Done', ['run']])
    assert.equal(container.ownerDocument.activeElement, card('run'))
    await tick(now + 30_000)
    const groups = sections()
    assert.equal(groups[1]![0], 'Recent')
    assert.deepEqual(groups[1]![1].slice(0, 2), ['run', 'bg'], 'it joins Recent at its completion time')
    assert.equal(listed(groups).filter((id) => id === 'run').length, 1)
    assert.equal(container.ownerDocument.activeElement, card('run'), 'focus follows the card to its new section')

    // Focus the user moved elsewhere stays where it went.
    const outside = container.ownerDocument.createElement('button')
    container.ownerDocument.body.append(outside)
    await act(() => outside.focus())
    await show({ rows: sessions })
    assert.equal(container.ownerDocument.activeElement, outside)
  })
})

test('switching views and reordering select nothing, mark nothing read and keep folded Projects', async () => {
  await withSidebar(async ({ show, sections, container, selected, commands, viewChanges, act }) => {
    await show({ view: 'projects' })
    const folded = () => container.querySelector<HTMLElement>('[data-project-id="app"]')!
    await act(() => folded().querySelector<HTMLButtonElement>('button[aria-expanded]')!.click())
    assert.equal(folded().querySelectorAll('[data-session-row-id]').length, 0)
    const toggle = () => container.querySelector<HTMLButtonElement>('button[aria-label="Activity view"]')!
    assert.equal(toggle().getAttribute('aria-pressed'), 'false')
    await act(() => toggle().click())
    assert.deepEqual(viewChanges, ['activity'])

    await show({ view: 'activity', grouping: attentionOnly })
    assert.equal(toggle().getAttribute('aria-pressed'), 'true')
    await show({ grouping: datesOnly })
    await show({ rows: sessions.map((row) => (row.id === 'err' ? { ...row, unread: true } : row)) })
    assert.equal(listed(sections()).length, sessions.length)
    await act(() => toggle().click())
    assert.deepEqual(viewChanges, ['activity', 'projects'])
    await show({ view: 'projects', rows: sessions })

    assert.equal(folded().querySelectorAll('[data-session-row-id]').length, 0, 'the folded Project is still folded')
    assert.deepEqual(selected, [], 'no Session was opened')
    assert.deepEqual(commands, [], 'no command, such as marking read, was sent')
  })
})

test('selecting or renaming a Session while Activity shows leaves its folded Project folded', async () => {
  await withSidebar(async ({ show, container, act }) => {
    await show({ view: 'projects' })
    const app = () => container.querySelector<HTMLElement>('[data-project-id="app"]')!
    const rowsUnderApp = () => app().querySelectorAll('[data-session-row-id]').length
    await act(() => app().querySelector<HTMLButtonElement>('button[aria-expanded]')!.click())
    assert.equal(rowsUnderApp(), 0)

    await show({ view: 'activity' })
    await show({ selected: 'err' })
    await show({ renaming: 'run' })
    await show({ renaming: undefined })
    await show({ view: 'projects' })
    assert.equal(rowsUnderApp(), 0, 'switching back to Projects keeps the Project folded')

    // In Projects, selecting a Session in a folded Project still opens it.
    await show({ selected: 'bg' })
    assert.ok(rowsUnderApp() > 0)
  })
})

test('renaming a Session waits for the input method to finish composing', async () => {
  await withSidebar(async ({ show, card, act, commands }) => {
    await show({ view: 'projects', renaming: 'run' })
    const input = card('run').querySelector('input')!
    await act(() => {
      const setValue = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')!.set!
      setValue.call(input, '作業')
      input.dispatchEvent(new window.Event('input', { bubbles: true }))
    })
    const press = (key: string, isComposing: boolean) =>
      act(() => {
        input.dispatchEvent(new window.KeyboardEvent('keydown', { bubbles: true, key, isComposing }))
      })
    await press('Enter', true)
    await press('Escape', true)
    assert.deepEqual(commands, [], 'candidate selection does not rename the Session')
    await press('Enter', false)
    assert.deepEqual(commands, ['renameSession'], 'candidate dismissal did not cancel the editor')
  })
})

test("an activity card shows its worktree beside its Project; the view button's right-click orders Activity", async () => {
  await withSidebar(async ({ show, card, container, act, groupingChanges, commands, selected }) => {
    const rows = [
      session('in-worktree', { workspace: '/worktrees/feature' }),
      session('on-main', { projectId: null, workspace: '/plain', lastActivityAtMs: now - minute }),
      session('outside-git', { workspace: '/no-git', lastActivityAtMs: now - 2 * minute }),
      session('detached', { workspace: '/bisect', lastActivityAtMs: now - 3 * minute })
    ]
    const checkouts = new Map<string, WorkspaceCheckout>([
      ['/worktrees/feature', { label: 'feature/cards', isWorktree: true, detached: false }],
      ['/plain', { label: 'main', isWorktree: false, detached: false }],
      ['/bisect', { label: 'a1b2c3d', isWorktree: false, detached: true }]
    ])
    const text = (id: string) => container.querySelector(`[data-session-row-id="${id}"]`)!.textContent!
    await show({ view: 'activity', grouping: attentionOnly, rows, checkouts })
    assert.match(card('in-worktree').getAttribute('aria-description')!, /app, Worktree feature\/cards/)
    assert.match(
      text('in-worktree'),
      /app\s*Worktree\s*feature\/cards/,
      'a worktree names its branch beside the Project'
    )
    assert.match(
      text('on-main'),
      /^Without a project\s*1m.*on-main/,
      "a plain checkout leaves its branch to the Session's details"
    )
    assert.doesNotMatch(text('outside-git'), /Branch|Worktree/, 'a workspace outside Git shows nothing')
    assert.doesNotMatch(text('detached'), /a1b2c3d|Worktree/, 'a detached plain checkout shows nothing')

    await show({ view: 'projects' })
    assert.equal(card('in-worktree').getAttribute('aria-description'), 'Done')
    assert.doesNotMatch(text('in-worktree'), /feature\/cards/, 'a project-view row shows no branch')
    await show({ view: 'activity' })

    const toggle = container.querySelector<HTMLButtonElement>('button[aria-label="Activity view"]')!
    await act(() => {
      toggle.dispatchEvent(new window.MouseEvent('contextmenu', { bubbles: true, clientX: 10, clientY: 10 }))
    })
    const items = [...document.querySelectorAll<HTMLElement>('[role="menuitemcheckbox"]')].slice(0, 2)
    assert.deepEqual(
      items.map((item) => [item.textContent, item.getAttribute('aria-checked')]),
      [
        ['Attention', 'true'],
        ['Last activity', 'false']
      ]
    )
    await act(() => items[1]!.click())
    assert.deepEqual(groupingChanges, [{ attention: true, lastActivity: true }])
    assert.deepEqual(selected, [], 'choosing an order opens no Session')
    assert.deepEqual(commands, [])
  })
})

test('Projects and Activity preview only the focused Session without opening it or marking it read', async () => {
  await withSidebar(async ({ show, act, commands, selected, card }) => {
    const reads: string[] = []
    let release!: () => void
    const slow = new Promise<void>((resolve) => {
      release = resolve
    })
    const readPreview = async (id: string) => {
      reads.push(id)
      if (id === 'old') await slow
      return { prompt: `Question for ${id}`, reply: `Answer for ${id}` }
    }
    const content = () => document.querySelector('[role="tooltip"]')?.textContent
    for (const view of ['projects', 'activity'] as const) {
      await show({ view, readPreview, rows: [session('old'), session('err', { unread: true })] })
      if (view === 'projects') {
        assert.deepEqual(reads, [])
        await act(() => card('old').focus())
      }
      await act(() => card('err').focus())
      await act(() => release())
      assert.match(content()!, /Done.*example-model.*Question for err.*Answer for err/)
      assert.doesNotMatch(content()!, /Question for old/)
      assert.equal(card('err').closest('[data-unread]')?.getAttribute('data-unread'), 'true')
      assert.equal(document.activeElement, card('err'))
      await act(() => {
        card('err').dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
      })
      assert.equal(content(), undefined)
    }
    assert.deepEqual(reads, ['old', 'err', 'err'])
    assert.deepEqual(commands, [])
    assert.deepEqual(selected, [])
    await act(() => card('err').click())
    assert.deepEqual(selected, ['err'])
  })
})

/** Opens Activity's menus as a keyboard does, and picks their items. */
function menus(act: (run: () => void) => Promise<void>) {
  const press = (target: EventTarget, key: string) =>
    act(() => {
      target.dispatchEvent(new window.KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
    })
  // A closing menu returns focus to its trigger on the next task, which would close one opened before it.
  const settle = () => act(() => new Promise<void>((resolve) => setTimeout(resolve, 0)))
  const item = (text: string) =>
    [...document.querySelectorAll<HTMLElement>('[role="menuitemcheckbox"], [role="menuitem"]')].find((entry) =>
      entry.textContent!.startsWith(text)
    )
  const pick = async (text: string) => {
    assert.ok(item(text), text)
    await act(() => item(text)!.click())
  }
  const close = async () => {
    await press(document.activeElement ?? document, 'Escape')
    await settle()
  }
  const open = async (label: string) => {
    const trigger = document.querySelector<HTMLElement>(`[aria-label^="${label}"]`)
    assert.ok(trigger, label)
    await settle()
    // Enter switches the view; the down arrow opens its options.
    await press(trigger, 'ArrowDown')
  }
  return {
    item,
    pick,
    close,
    open,
    async filter(field: string, value: string) {
      await open('Activity view')
      await pick(field)
      await pick(value)
      await close()
    }
  }
}
const button = (text: string) =>
  [...document.querySelectorAll<HTMLButtonElement>('button')].find((entry) => entry.textContent === text)
const filterCount = () => document.querySelector('[aria-label="Activity view"]')!.getAttribute('aria-description')

test('filtering across computers keeps identical Session and Project IDs separate and never changes selection', async () => {
  await withSidebar(async ({ show, sections, card, act, commands, selected }) => {
    const { open, pick, close, filter } = menus(act)
    await show({
      view: 'activity',
      rows: [session('same', { pendingRequests: 1 })],
      otherRows: [
        session('same', { latestTurnStatus: 'working', latestTurnPreview: 'Reading the tests' }),
        session('second', { provider: 'Claude', projectId: 'docs' })
      ]
    })
    await filter('Computer', 'Windows')
    assert.deepEqual(listed(sections()), ['office/same', 'office/second'])
    assert.match(card('office/same').textContent!, /Windows.*Reading the tests/, 'a card names another computer')
    assert.match(document.body.textContent!, /1 hidden session needs you/)
    assert.equal(filterCount(), '1 filter')
    await filter('Project', 'app · Windows')
    assert.deepEqual(listed(sections()), ['office/same'])
    assert.equal(filterCount(), '2 filters')
    await filter('Computer', 'MacBook')
    assert.deepEqual(listed(sections()), ['office/same'])
    await open('Activity view')
    await pick('Clear filters')
    assert.equal(listed(sections()).length, 3)
    assert.equal(filterCount(), null, 'clearing removes the computer choice too')
    await close()
    await filter('Status', 'Working')
    await show({ view: 'projects' })
    assert.equal(listed(sections()).length, 3)
    await show({ view: 'activity' })
    assert.deepEqual(listed(sections()), ['office/same'])

    // A phone chooses a computer outside this list; saved desktop filters and groups do not reach it.
    await show({ mobile: true, grouping: { attention: false, lastActivity: false } })
    assert.equal(listed(sections()).length, 3)
    assert.equal(sections()[0]![0], 'Needs you')
    assert.equal(
      document.querySelector('[aria-label="Activity view"]')!.hasAttribute('aria-haspopup'),
      false,
      'a phone only switches the view'
    )
    await show({ mobile: false, grouping: undefined })

    assert.deepEqual(selected, [])
    assert.deepEqual(commands, [])
    await act(() => card('office/same').click())
    assert.deepEqual(selected, ['office/same'])
    await act(() => button('Show')!.click())
    assert.equal(listed(sections()).length, 3)
  })
})

test('the open Session stays in a filtered list after opening reads it, until another opens or the filter changes', async () => {
  await withSidebar(async ({ show, sections, card, act }) => {
    const { item, open, pick, close, filter } = menus(act)
    const rows = [session('first', { unread: true }), session('second', { unread: true })]
    const readFirst = [{ ...rows[0]!, unread: false }, rows[1]!]
    const listedIds = () => [...listed(sections())].sort()

    await show({ view: 'activity', rows, selected: undefined })
    await open('Activity view')
    assert.equal(item('Computer'), undefined, 'one computer leaves nothing to choose')
    await close()
    await filter('Read status', 'Unread')
    assert.deepEqual(listedIds(), ['first', 'second'])

    await act(() => card('first').click())
    await show({ rows: readFirst, selected: 'first' })
    assert.deepEqual(listedIds(), ['first', 'second'], 'opening it reads it, but its card stays')
    await show({ selected: 'second' })
    assert.deepEqual(listedIds(), ['second'], 'a read Session leaves once another is open')

    // A tab or notification can open it without its card being clicked.
    await show({ rows, selected: 'first' })
    await show({ rows: readFirst })
    assert.deepEqual(listedIds(), ['first', 'second'])

    await open('Activity view')
    await pick('Clear filters')
    await close()
    await filter('Status', 'Working')
    assert.deepEqual(listedIds(), [], 'a new filter applies to the open Session too')
    await act(() => button('Clear filters')!.click())
    assert.deepEqual(listedIds(), ['first', 'second'])
  })
})
