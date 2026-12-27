import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { SidePanels } from '../src/components/side-panel/side-panels'

/** A jsdom window for the React controls; each test restores the globals it replaced. */
async function withDom(run: (window: JSDOM['window']) => Promise<void>) {
  const { window } = new JSDOM('<div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  class LayoutObserver {
    observe() {}
    unobserve() {}
    disconnect() {}
  }
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['Document', window.Document],
    ['navigator', window.navigator],
    ['Node', window.Node],
    ['Element', window.Element],
    ['HTMLElement', window.HTMLElement],
    ['CustomEvent', window.CustomEvent],
    ['MutationObserver', window.MutationObserver],
    ['ResizeObserver', LayoutObserver],
    ['IntersectionObserver', LayoutObserver],
    ['requestAnimationFrame', window.requestAnimationFrame.bind(window)],
    ['cancelAnimationFrame', window.cancelAnimationFrame.bind(window)],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  try {
    await run(window)
  } finally {
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else delete (globalThis as Record<string, unknown>)[name]
    }
    window.close()
  }
}

test('a file link refused at the tab limit opens a closed panel, so its notice is visible', () =>
  withDom(async () => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { useSidePanel } = await import('../src/components/side-panel/use-side-panel')
    const { fileTabLimit, showFileTab, closeSidePanel } = await import('../src/components/side-panel/side-panels')

    let panels: SidePanels = {}
    for (let index = 0; index < fileTabLimit; index++) panels = showFileTab(panels, 's', { path: `file-${index}` })
    panels = closeSidePanel(panels, 's')
    const listeners = new Set<() => void>()
    const store = {
      read: () => panels,
      subscribe(listener: () => void) {
        listeners.add(listener)
        return () => listeners.delete(listener)
      },
      save(next: SidePanels) {
        panels = next
        for (const listener of listeners) listener()
      }
    }
    let panel: ReturnType<typeof useSidePanel> | undefined
    function Probe() {
      panel = useSidePanel('s', { store })
      return null
    }
    const root = createRoot(document.getElementById('root')!)
    await React.act(async () => root.render(<Probe />))
    assert.equal(panel?.open, false)

    await React.act(async () => panel?.showFile({ path: 'one-more.ts', line: 3 }))
    assert.equal(panel?.open, true, 'the panel opens where the refusal is explained')
    assert.equal(panel?.fileLimitReached, true)
    assert.equal(panel?.tabs.length, fileTabLimit, 'no tab is opened or evicted')
    assert.equal(panels.s?.open, true)
    await React.act(async () => root.unmount())
  }))

test('switching computers isolates the same Session id and discards delayed panel actions', () =>
  withDom(async () => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { useSidePanel, useRecentFiles } = await import('../src/components/side-panel/use-side-panel')
    const root = createRoot(document.getElementById('root')!)
    let panel!: ReturnType<typeof useSidePanel>
    let recent: string[] = []
    const saved: SidePanels[] = []
    const store = {
      read: () => saved.at(-1) ?? empty,
      subscribe: () => () => {},
      save: (panels: SidePanels) => saved.push(panels)
    }
    const empty: SidePanels = {}
    function Probe({ scope, desktop }: { scope?: string; desktop?: boolean }) {
      panel = useSidePanel('same', { scope, store: desktop ? store : undefined })
      const active = panel.tabs.find((tab) => tab.id === panel.activeTabId)
      recent = useRecentFiles(panel.sessionKey, active?.kind === 'file' ? active : undefined).map(([path]) => path)
      return null
    }
    try {
      await React.act(async () => root.render(<Probe scope="grant-a" />))
      await React.act(async () => panel.showFile({ path: 'a/private.ts' }))
      await React.act(async () => panel.showSubagent('child-a'))
      assert.deepEqual(recent, ['a/private.ts'])
      const pending = panel.showFile

      await React.act(async () => root.render(<Probe scope="grant-b" />))
      assert.equal(panel.open, false)
      assert.deepEqual(recent, [])
      await React.act(async () => panel.showFile({ path: 'b/report.ts' }))
      await React.act(async () => root.render(<Probe desktop />))
      assert.deepEqual(recent, [])
      await React.act(async () => pending({ path: 'a/late.ts' }))
      assert.equal(saved.length, 0, 'a late remote file cannot write into desktop settings')
      await React.act(async () => panel.showTool('changes'))
      assert.equal(saved[0]?.same?.activeTabId, 'changes', 'desktop settings keep the original Session key')

      await React.act(async () => root.render(<Probe scope="grant-a" />))
      assert.deepEqual(recent, ['a/private.ts'])
      assert.deepEqual(panel.tabs.at(-1), { id: 'subagents', kind: 'subagents', childId: 'child-a' })
      await React.act(async () => root.render(<Probe scope="grant-b" />))
      assert.deepEqual(recent, ['b/report.ts'])
      assert.equal(panel.activeTabId, 'file:b/report.ts')
    } finally {
      await React.act(async () => root.unmount())
    }
  }))

test('a busy refresh keeps keyboard focus and ignores another press', () =>
  withDom(async () => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { ChangesRefreshButton } = await import('../src/components/changes-panel/changes-panel')
    const { FilesActions } = await import('../src/components/files-panel/files-actions')

    const root = createRoot(document.getElementById('root')!)
    for (const label of ['Refresh changes', 'Refresh files']) {
      let presses = 0
      function Harness() {
        const [refreshing, setRefreshing] = React.useState(false)
        const refresh = () => {
          presses++
          setRefreshing(true)
        }
        return (
          <TooltipProvider>
            {label === 'Refresh changes' ? (
              <ChangesRefreshButton refreshing={refreshing} onRefresh={refresh} />
            ) : (
              <FilesActions refreshing={refreshing} canCollapse={false} refresh={refresh} collapse={() => {}} />
            )}
          </TooltipProvider>
        )
      }
      await React.act(async () => root.render(<Harness key={label} />))
      const button = document.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)!
      await React.act(async () => button.focus())
      await React.act(async () => button.click())
      assert.equal(presses, 1)
      assert.equal(button.getAttribute('aria-busy'), 'true')
      assert.equal(document.activeElement, button, `${label} keeps focus while it reads`)
      await React.act(async () => button.blur())
      await React.act(async () => button.focus())
      assert.equal(document.activeElement, button, `${label} stays in the tab order while busy`)
      await React.act(async () => button.click())
      assert.equal(presses, 1, 'a press while busy starts no second read')
    }
    await React.act(async () => root.unmount())
  }))
