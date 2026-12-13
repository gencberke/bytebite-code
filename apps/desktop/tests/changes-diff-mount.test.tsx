import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { ChangedFileView } from '../src/components/changes-panel/changes-view'

type Observed = { callback: IntersectionObserverCallback; margin?: string; targets: Set<Element> }

test('expanding every file mounts only the diffs near the reader, grouped under one heading per layer', async () => {
  const { window } = new JSDOM('<div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const observers: Observed[] = []
  class IntersectionObserverStub {
    private observed: Observed
    constructor(callback: IntersectionObserverCallback, options?: IntersectionObserverInit) {
      this.observed = { callback, margin: options?.rootMargin, targets: new Set() }
      observers.push(this.observed)
    }
    observe(target: Element) {
      this.observed.targets.add(target)
    }
    unobserve(target: Element) {
      this.observed.targets.delete(target)
    }
    disconnect() {
      this.observed.targets.clear()
    }
  }
  class ResizeObserverStub {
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
    ['SVGElement', window.SVGElement],
    ['customElements', window.customElements],
    [
      'CSSStyleSheet',
      class {
        replaceSync() {}
      }
    ],
    ['DOMRect', window.DOMRect],
    ['CustomEvent', window.CustomEvent],
    ['MutationObserver', window.MutationObserver],
    ['ResizeObserver', ResizeObserverStub],
    ['IntersectionObserver', IntersectionObserverStub],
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
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { ChangesPanel } = await import('../src/components/changes-panel/changes-panel')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')

    const layers = ['untracked', 'staged', 'unstaged'] as const
    const labels = { staged: 'Staged', unstaged: 'Unstaged', untracked: 'Untracked' }
    const files: ChangedFileView[] = Array.from({ length: 200 }, (_, index) => {
      const layer = layers[index % layers.length]!
      const path = `src/file-${index}.ts`
      return {
        id: `${layer}:${path}`,
        path,
        layer,
        layerLabel: labels[layer],
        change: 'modified',
        additions: 1,
        deletions: 1,
        hunks: [],
        patch: `diff --git a/${path} b/${path}\n--- a/${path}\n+++ b/${path}\n@@ -1 +1 @@\n-old ${index}\n+new ${index}\n`
      }
    })
    const container = document.getElementById('root')!
    const root = createRoot(container)
    await React.act(async () =>
      root.render(
        <TooltipProvider>
          <ChangesPanel state={{ kind: 'ready', files }} />
        </TooltipProvider>
      )
    )

    const headings = [...container.querySelectorAll('h3')].map((heading) => heading.textContent)
    assert.deepEqual(headings, ['Staged', 'Unstaged', 'Untracked'], 'each layer is named once, above its files')
    const firstRow = container.querySelector('section button[aria-expanded]')!
    assert.doesNotMatch(firstRow.textContent ?? '', /Staged|Unstaged|Untracked/, 'rows no longer repeat their layer')
    assert.equal(container.querySelector('section')?.getAttribute('aria-label'), 'src/file-1.ts (Staged)')

    assert.equal(firstRow.getAttribute('aria-expanded'), 'true')
    await React.act(async () =>
      container.querySelector<HTMLButtonElement>('button[aria-label="Collapse all"]')!.click()
    )
    assert.equal(firstRow.getAttribute('aria-expanded'), 'false')
    const expandAll = container.querySelector<HTMLButtonElement>('button[aria-label="Expand all"]')!
    await React.act(async () => expandAll.click())
    const sections = [...container.querySelectorAll('section')]
    const placeholders = () => container.querySelectorAll('[data-diff-placeholder]').length
    assert.equal(sections.filter((section) => section.dataset.expanded).length, 200)
    assert.equal(placeholders(), 200, 'nothing mounts before the scroll view reports what is near')

    // The sections the panel's observers report near the visible area mount their diffs; the rest hold their place.
    const sectionObservers = () => observers.filter(({ margin }) => margin === '800px 0px')
    const report = (near: (section: Element) => boolean) =>
      React.act(async () => {
        for (const { callback, targets } of sectionObservers()) {
          const entries = [...targets].map((target) => ({ target, isIntersecting: near(target) }))
          if (entries.length) callback(entries as IntersectionObserverEntry[], {} as IntersectionObserver)
        }
      })
    assert.equal(
      sectionObservers().reduce((count, { targets }) => count + targets.size, 0),
      200
    )
    await report((section) => sections.indexOf(section as HTMLElement) < 6)
    assert.equal(placeholders(), 194, 'six diffs near the reader are mounted')
    await report((section) => {
      const index = sections.indexOf(section as HTMLElement)
      return index >= 100 && index < 106
    })
    assert.equal(placeholders(), 194, 'scrolling away unmounts the far diffs while the near ones mount')
    assert.ok(sections.slice(0, 6).every((section) => section.querySelector('[data-diff-placeholder]')))

    await React.act(async () => root.unmount())
  } finally {
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else delete (globalThis as Record<string, unknown>)[name]
    }
    window.close()
  }
})
