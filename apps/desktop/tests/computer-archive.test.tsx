import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type {
  ArchivedSessionsSource,
  ArchivedSessionsState,
  SessionArchiveSource
} from '../src/app-source/session-archive-source'
import type { SessionController } from '../src/app/session-controller'
import type { ArchivedSession } from '../src/generated/contracts'
import type { ListedEnvironment } from '../src/screens/merged-lists'

const closed = (): ArchivedSessionsState => ({
  status: 'closed',
  sessions: [],
  hasMore: false,
  loadingMore: false,
  restoring: new Set(),
  restoreErrors: {}
})

function session(sessionId: string, title: string, threadId: string): ArchivedSession {
  return {
    sessionId,
    providerConversationReference: threadId,
    title,
    projectId: null,
    projectName: 'Project',
    workspace: 'Work',
    archivedAtMs: 1_000,
    reason: 'manual'
  }
}

function archiveSource(opened: ArchivedSessionsState) {
  let state = closed()
  const listeners = new Set<() => void>()
  const calls = { open: 0, close: 0, more: 0, retry: 0 }
  const emit = () => {
    for (const listener of [...listeners]) listener()
  }
  const source = {
    readArchived: () => state,
    subscribeArchived(listener: () => void) {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    openArchived() {
      calls.open++
      state = opened
      emit()
    },
    closeArchived() {
      calls.close++
      state = closed()
      emit()
    },
    loadMoreArchived() {
      calls.more++
    },
    retryArchived() {
      calls.retry++
    },
    set(next: ArchivedSessionsState) {
      state = next
      emit()
    }
  }
  return { source: source as unknown as ArchivedSessionsSource, calls, set: source.set }
}

function receipt(commandId = 'command') {
  return { commandId, projectId: null, sessionId: null, turnId: null, accepted: true, error: null }
}

async function withDom(run: (dom: { window: JSDOM['window']; document: Document }) => Promise<void>) {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const window = dom.window
  class Observer {
    observe() {}
    unobserve() {}
    disconnect() {}
  }
  window.HTMLElement.prototype.scrollTo = function () {}
  window.HTMLElement.prototype.scrollIntoView = function () {}
  window.HTMLElement.prototype.hasPointerCapture = () => false
  window.HTMLElement.prototype.releasePointerCapture = () => {}
  window.matchMedia = ((query: string) => ({
    matches: false,
    media: query,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {}
  })) as unknown as typeof window.matchMedia
  window.document.documentElement.dataset.motion = 'reduced'
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['HTMLButtonElement', window.HTMLButtonElement],
    ['HTMLInputElement', window.HTMLInputElement],
    ['HTMLFormElement', window.HTMLFormElement],
    ['HTMLTextAreaElement', window.HTMLTextAreaElement],
    ['Element', window.Element],
    ['Node', window.Node],
    ['NodeFilter', window.NodeFilter],
    ['Document', window.Document],
    ['DocumentFragment', window.DocumentFragment],
    ['ShadowRoot', window.ShadowRoot],
    ['AbortController', window.AbortController],
    ['Event', window.Event],
    ['CustomEvent', window.CustomEvent],
    ['MouseEvent', window.MouseEvent],
    ['PointerEvent', window.MouseEvent],
    ['KeyboardEvent', window.KeyboardEvent],
    ['FocusEvent', window.FocusEvent],
    ['DOMRect', window.DOMRect],
    ['SVGElement', window.SVGElement],
    [
      'CSSStyleSheet',
      class {
        replaceSync() {}
      }
    ],
    ['IntersectionObserver', Observer],
    ['MutationObserver', window.MutationObserver],
    ['ResizeObserver', Observer],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['requestAnimationFrame', window.requestAnimationFrame.bind(window)],
    ['cancelAnimationFrame', window.cancelAnimationFrame.bind(window)],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  try {
    await run({ window, document: window.document })
  } finally {
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
}

test('one tray reads every computer lazily, scopes errors and actions, and undoes the newest archive', async () => {
  await withDom(async ({ window, document }) => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { ClipboardWriter } = await import('../src/components/session-timeline/copy-button')
    const { ComputerArchive } = await import('../src/screens/computer-archive')
    const { ArchiveUndo } = await import('../src/app/archive-undo')

    const localRow = session('same', 'Local archive', 'thread-local')
    const remoteRow = session('same', 'Remote archive', 'thread-remote')
    const local = archiveSource({
      ...closed(),
      status: 'ready',
      sessions: [localRow]
    })
    const remote = archiveSource({
      ...closed(),
      status: 'ready',
      sessions: [remoteRow],
      hasMore: true
    })
    const restored: string[] = []
    const writable = Object.assign(local.source, {
      archive: async () => receipt(),
      archiveWithDelegatedTasks: async () => receipt(),
      cancelArchiveWait: async () => receipt(),
      restore: async (sessionId: string) => {
        restored.push(sessionId)
        return receipt()
      }
    }) as SessionArchiveSource
    const localUndo = new ArchiveUndo()
    const remoteUndo = new ArchiveUndo()
    const undoCounts = { local: 0, remote: 0 }
    const localController = {
      source: { sessionArchive: writable },
      archiveUndo: localUndo,
      undoArchive: async () => {
        undoCounts.local++
        localUndo.take()
      },
      setError: () => undefined
    } as unknown as SessionController
    const remoteAccess = {
      archivedSessions: remote.source,
      sessionArchive: undefined as SessionArchiveSource | undefined
    }
    const remoteController = {
      source: remoteAccess,
      archiveUndo: remoteUndo,
      undoArchive: async () => {
        undoCounts.remote++
        remoteUndo.take()
      },
      setError: () => undefined
    } as unknown as SessionController
    const localList = {
      id: 'local',
      controller: localController,
      device: { name: 'MacBook', kind: 'desktop', online: true },
      projects: [],
      sessions: []
    } as unknown as ListedEnvironment
    const remoteList = {
      id: 'studio',
      controller: remoteController,
      device: { name: 'Studio', kind: 'desktop', online: true },
      projects: [],
      sessions: [],
      other: {} as never
    } as unknown as ListedEnvironment
    const lists = [localList, remoteList]
    const opened: [ListedEnvironment, string][] = []
    const copied: string[] = []
    const container = document.getElementById('root')!
    const root = createRoot(container)
    const flush = async () => {
      for (let round = 0; round < 4; round++) await React.act(() => setImmediate())
    }
    const act = async (action: () => void) => {
      await React.act(async () => action())
      await flush()
    }
    const tree = (selected?: string) => (
      <TooltipProvider>
        <ClipboardWriter.Provider
          value={async (text: string) => {
            copied.push(text)
          }}
        >
          <ComputerArchive
            lists={lists}
            selected={selected}
            onOpen={(list, sessionId) => {
              opened.push([list, sessionId])
            }}
          />
        </ClipboardWriter.Provider>
      </TooltipProvider>
    )
    const heading = () => [...document.querySelectorAll<HTMLButtonElement>('button[aria-label="Archived"]')][0]!
    const buttonIn = (container: ParentNode, label: string) =>
      [...container.querySelectorAll<HTMLButtonElement>('button')].find(
        (button) => button.getAttribute('aria-label') === label || button.textContent?.trim() === label
      )!
    try {
      await act(() => root.render(tree('same')))
      assert.equal(heading().getAttribute('aria-expanded'), 'false')
      assert.equal(local.calls.open, 0)
      assert.equal(remote.calls.open, 0)
      assert.ok(!document.body.textContent?.includes('Local archive'))
      assert.ok(!document.body.textContent?.includes('Remote archive'))

      await act(() => heading().click())
      assert.equal(local.calls.open, 1)
      assert.equal(remote.calls.open, 1)
      assert.ok(document.body.textContent?.includes('MacBook'))
      assert.ok(document.body.textContent?.includes('Studio'))
      assert.ok(document.body.textContent?.includes('Local archive'))
      assert.ok(document.body.textContent?.includes('Remote archive'))
      const localSurface = document.querySelector<HTMLElement>('[role="button"][aria-label="Local archive"]')!
      const remoteSurface = document.querySelector<HTMLElement>('[role="button"][aria-label="Remote archive"]')!
      assert.equal(localSurface.getAttribute('data-current'), 'true')
      assert.equal(
        remoteSurface.getAttribute('data-current'),
        null,
        'a colliding id on another computer is not current'
      )

      // Opening passes the exact computer list, even for the same Session id.
      await act(() => remoteSurface.click())
      await act(() => localSurface.click())
      assert.deepEqual(
        opened.map(([list, id]) => [list.id, id]),
        [
          ['studio', 'same'],
          ['local', 'same']
        ]
      )
      assert.equal(opened[0]![0], remoteList)
      assert.equal(opened[1]![0], localList)

      // Restore is offered only where that computer's source can write.
      assert.equal([...document.querySelectorAll('button[aria-label^="Restore "]')].length, 1)
      await act(() => buttonIn(document, 'Restore Local archive').click())
      assert.deepEqual(restored, ['same'])
      assert.equal(remote.calls.more, 0)
      const studio = document.querySelector<HTMLElement>('section[aria-label="Studio"]')!
      await act(() => buttonIn(studio, 'Show more').click())
      assert.equal(remote.calls.more, 1)
      assert.equal(local.calls.more, 0)

      const older = session('older', 'Earlier remote work', 'earlier-thread')
      await act(() => remote.set({ ...closed(), status: 'ready', sessions: [remoteRow, older] }))
      // A writable facade comes and goes over the same remote archive reader.
      for (const writableNow of [true, false]) {
        remoteAccess.sessionArchive = writableNow ? { ...writable, ...remote.source } : undefined
        await act(() => root.render(tree('same')))
        assert.ok(document.body.textContent?.includes(older.title), 'a capability change keeps the loaded page')
        assert.equal(!!buttonIn(document, 'Restore Earlier remote work'), writableNow)
        assert.equal(remote.calls.open, 1)
        assert.equal(local.calls.open, 1)
      }

      // Read errors and retry stay with their computer.
      remote.set({
        ...closed(),
        status: 'ready',
        sessions: [remoteRow],
        hasMore: false,
        loadingMore: false,
        error: 'Studio archive failed.'
      })
      await act(() => undefined)
      assert.ok(studio.textContent?.includes('Studio archive failed.'))
      await act(() => buttonIn(studio, 'Retry').click())
      assert.equal(remote.calls.retry, 1)
      assert.equal(local.calls.retry, 0)
      assert.ok(document.body.textContent?.includes('Local archive'))

      // Copying from the context menu copies the raw Session id, never a device label.
      const localRow = document.querySelector<HTMLElement>('[role="button"][aria-label="Local archive"]')!
      await act(() => localRow.dispatchEvent(new window.MouseEvent('contextmenu', { bubbles: true, cancelable: true })))
      const copy = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find(
        (item) => item.textContent === 'Copy session ID'
      )
      assert.ok(copy)
      copy.focus()
      await act(() => copy.dispatchEvent(new window.KeyboardEvent('keydown', { bubbles: true, key: 'Enter' })))
      assert.deepEqual(copied, ['same'])

      // Undo follows the newest archive and calls that computer's own controller.
      await act(() =>
        localUndo.offer({
          sessionId: 'local',
          title: 'Local just archived',
          wasOpen: false,
          selectionGeneration: 0
        })
      )
      assert.ok(document.body.textContent?.includes('Local just archived'))
      await act(() =>
        remoteUndo.offer({
          sessionId: 'remote',
          title: 'Remote just archived',
          wasOpen: false,
          selectionGeneration: 0
        })
      )
      assert.ok(document.body.textContent?.includes('Remote just archived'))
      await act(() => buttonIn(document, 'Undo').click())
      assert.deepEqual(undoCounts, { local: 0, remote: 1 })
      assert.ok(document.body.textContent?.includes('Local just archived'))
      await act(() => buttonIn(document, 'Undo').click())
      assert.deepEqual(undoCounts, { local: 1, remote: 1 })

      await act(() => heading().click())
      assert.equal(local.calls.close, 1)
      assert.equal(remote.calls.close, 1)
    } finally {
      await React.act(async () => root.unmount())
      localUndo.take()
      localUndo.close()
      remoteUndo.take()
      remoteUndo.close()
    }
  })
})

test('the tray shares its archive watch count with Settings', async () => {
  await withDom(async () => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { ComputerArchive } = await import('../src/screens/computer-archive')
    const { useArchivedSessions } = await import('../src/screens/use-archived-sessions')
    const { ArchiveUndo } = await import('../src/app/archive-undo')
    const source = archiveSource({ ...closed(), status: 'ready', sessions: [] })
    const undo = new ArchiveUndo()
    const controller = {
      source: { archivedSessions: source.source },
      archiveUndo: undo,
      undoArchive: async () => undefined,
      setError: () => undefined
    } as unknown as SessionController
    const list = {
      id: 'local',
      controller,
      device: { name: 'MacBook', kind: 'desktop', online: true },
      projects: [],
      sessions: []
    } as unknown as ListedEnvironment
    function SettingsReader({ show }: { show: boolean }) {
      const { watch } = useArchivedSessions(source.source)
      React.useEffect(() => (show ? watch() : undefined), [show, watch])
      return null
    }
    const container = document.getElementById('root')!
    const root = createRoot(container)
    const flush = async () => {
      for (let round = 0; round < 4; round++) await React.act(() => setImmediate())
    }
    const render = async (show: boolean) => {
      await React.act(async () => {
        root.render(
          <TooltipProvider>
            <SettingsReader show={show} />
            <ComputerArchive lists={[list]} onOpen={() => undefined} />
          </TooltipProvider>
        )
      })
      await flush()
    }
    const heading = () => [...container.querySelectorAll<HTMLButtonElement>('button[aria-label="Archived"]')][0]!
    try {
      await render(false)
      assert.equal(source.calls.open, 0, 'collapsed reads nothing')
      await render(true)
      assert.equal(source.calls.open, 1, 'Settings opens the source')
      await React.act(async () => heading().click())
      await flush()
      assert.equal(source.calls.open, 1, 'the tray shares the open source')
      await render(false)
      assert.equal(source.calls.close, 0, 'Settings leaving keeps the open tray alive')
      await React.act(async () => heading().click())
      await flush()
      assert.equal(source.calls.close, 1, 'closing the last reader closes the source')
    } finally {
      await React.act(async () => root.unmount())
      undo.close()
    }
  })
})
