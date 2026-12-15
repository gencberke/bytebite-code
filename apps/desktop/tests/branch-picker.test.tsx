import assert from 'node:assert/strict'
import test, { type TestContext } from 'node:test'
import { JSDOM } from 'jsdom'
import type { BranchListView } from '../src/components/composer/branch-picker-view'

// GEN-263: the checkout label opens the branch picker. Rendered with the real components:
// search filters the rows, a new name offers to create it, a branch in another worktree
// cannot be picked, the keyboard picks and Escape returns focus to the label.
async function withDom(t: TestContext, run: (window: JSDOM['window']) => Promise<void>) {
  const dom = new JSDOM('<!doctype html><html><body></body></html>', {
    url: 'http://localhost/',
    pretendToBeVisual: true
  })
  const window = dom.window
  window.HTMLElement.prototype.scrollIntoView = function () {}
  const names = [
    'window',
    'document',
    'navigator',
    'Node',
    'Element',
    'HTMLElement',
    'HTMLButtonElement',
    'HTMLInputElement',
    'SVGElement',
    'Document',
    'DocumentFragment',
    'ShadowRoot',
    'MutationObserver',
    'NodeFilter',
    'KeyboardEvent',
    'MouseEvent',
    'PointerEvent',
    'Event',
    'CustomEvent',
    'FocusEvent',
    'DOMRect',
    'getComputedStyle',
    'requestAnimationFrame',
    'cancelAnimationFrame'
  ] as const
  const previous = new Map<string, PropertyDescriptor | undefined>()
  const define = (name: string, value: unknown) => {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  for (const name of names) define(name, (window as unknown as Record<string, unknown>)[name])
  define(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  )
  define('IS_REACT_ACT_ENVIRONMENT', true)
  try {
    await run(window)
  } finally {
    t.mock.timers.reset()
    window.close()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
}

const list: BranchListView = {
  status: 'ready',
  branches: [
    { name: 'main', current: true },
    { name: 'feature/picker', current: false },
    { name: 'fix/focus', current: false },
    { name: 'release', current: false, worktree: 'bytebite-code-release' }
  ]
}

async function renderPicker(disabledReason?: string, branches: BranchListView = list) {
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { BranchPicker } = await import('../src/components/composer/branch-picker')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const picks: [string, boolean][] = []
  function Harness() {
    const [open, setOpen] = React.useState(false)
    return (
      <TooltipProvider>
        <BranchPicker
          checkout={{ label: 'main', isWorktree: false, detached: false }}
          list={open ? branches : undefined}
          open={open}
          onOpenChange={setOpen}
          onPick={(branch, create) => {
            picks.push([branch, create])
            setOpen(false)
          }}
          disabledReason={disabledReason}
          onConfirm={() => {}}
        />
      </TooltipProvider>
    )
  }
  const container = document.createElement('div')
  document.body.append(container)
  const root = createRoot(container)
  await React.act(async () => root.render(<Harness />))
  const label = container.querySelector<HTMLButtonElement>('[data-slot="composer-checkout"]')!
  const act = React.act
  return {
    label,
    picks,
    options: () => [...document.querySelectorAll<HTMLElement>('[role="option"]')],
    optionTexts: () => [...document.querySelectorAll<HTMLElement>('[role="option"]')].map((o) => o.textContent),
    search: () => document.querySelector<HTMLInputElement>('input[aria-label="Search branches"]'),
    // Radix moves focus into the popover after the click; keys sent before that would be lost.
    open: async () => {
      await act(async () => label.click())
      for (let tick = 0; tick < 50 && document.activeElement?.getAttribute('aria-label') !== 'Search branches'; tick++)
        await act(() => new Promise((resolve) => setTimeout(resolve, 10)))
    },
    type: (value: string) =>
      act(async () => {
        const input = document.querySelector<HTMLInputElement>('input[aria-label="Search branches"]')!
        Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')!.set!.call(input, value)
        input.dispatchEvent(new window.Event('input', { bubbles: true }))
      }),
    key: async (key: string) => {
      await act(async () => {
        const target = document.activeElement ?? document.body
        target.dispatchEvent(new window.KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
      })
      // Closing returns focus to the label a tick later; let it land before the next step.
      await act(() => new Promise((resolve) => setTimeout(resolve, 20)))
    },
    unmount: () => act(async () => root.unmount())
  }
}

test('the branch picker filters, offers to create a new name and picks from the keyboard', async (t) => {
  await withDom(t, async (window) => {
    const picker = await renderPicker()
    try {
      assert.equal(picker.search(), null)
      await picker.open()
      assert.equal(window.document.activeElement, picker.search(), 'the search field takes focus')
      assert.deepEqual(picker.optionTexts(), ['main', 'feature/picker', 'fix/focus', 'releasebytebite-code-release'])
      const locked = picker.options()[3]!
      assert.equal(locked.getAttribute('aria-disabled'), 'true', 'a branch in another worktree cannot be picked')

      await picker.type('fi')
      assert.deepEqual(picker.optionTexts(), ['fix/focus', 'Create branch fi'])
      await picker.type('main')
      assert.deepEqual(picker.optionTexts(), ['main'], 'an exact name offers no create row')

      await picker.type('new-topic')
      assert.deepEqual(picker.optionTexts(), ['Create branch new-topic'])
      await picker.key('Enter')
      assert.deepEqual(picker.picks, [['new-topic', true]])
      assert.equal(picker.search(), null, 'picking closes the picker')

      await picker.open()
      assert.equal(picker.search()?.value, '', 'each opening starts unfiltered')
      await picker.key('ArrowDown')
      await picker.key('Enter')
      assert.deepEqual(picker.picks.at(-1), ['feature/picker', false])

      await picker.open()
      await picker.key('Escape')
      assert.equal(picker.search(), null)
      assert.equal(window.document.activeElement, picker.label, 'Escape returns focus to the label')
    } finally {
      await picker.unmount()
    }
  })
})

test('a repository with thousands of branches mounts a page of rows and finds the rest by search', async (t) => {
  await withDom(t, async (window) => {
    const many: BranchListView = {
      status: 'ready',
      // Newest first, and `topic/7` older than the 110 longer names that contain it.
      branches: [
        ...Array.from({ length: 4999 }, (_, index) => ({ name: `topic/7${index}`, current: index === 0 })),
        { name: 'topic/7', current: false }
      ]
    }
    const picker = await renderPicker(undefined, many)
    try {
      await picker.open()
      assert.equal(picker.options().length, 100, 'only the first rows are mounted')
      assert.match(
        window.document.querySelector('[data-slot="command-status"]')?.textContent ?? '',
        /4,900 more branches/
      )
      await picker.type('topic/74998')
      assert.deepEqual(picker.optionTexts(), ['topic/74998'], 'the search covers every branch')
      await picker.type('topic/7')
      assert.equal(picker.optionTexts()[0], 'topic/7', 'an exact name leads, even past the cap')
    } finally {
      await picker.unmount()
    }
  })
})

test('the branch picker stays shut while the Session works and says why', async (t) => {
  await withDom(t, async () => {
    const picker = await renderPicker('Stop the agent to switch branch')
    try {
      assert.equal(picker.label.getAttribute('aria-disabled'), 'true')
      await picker.open()
      assert.equal(picker.search(), null)
      assert.deepEqual(picker.picks, [])
    } finally {
      await picker.unmount()
    }
  })
})

test("a new worktree's base list mounts a page of rows too and searches the rest", async (t) => {
  await withDom(t, async (window) => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { WorkspacePicker } = await import('../src/components/new-session/workspace-picker')
    const branches = Array.from({ length: 300 }, (_, index) => `topic/${index}`)
    const container = document.createElement('div')
    document.body.append(container)
    const root = createRoot(container)
    await React.act(async () =>
      root.render(
        <WorkspacePicker
          git={{ branch: 'main', branches, worktrees: [] }}
          choice={{ kind: 'new-worktree', baseBranch: 'main' }}
          onChoiceChange={() => {}}
          defaultOpen="base-branch"
        />
      )
    )
    try {
      const options = () => [...document.querySelectorAll<HTMLElement>('[role="option"]')]
      assert.equal(options().length, 100, 'only the first rows are mounted')
      assert.match(options()[0]?.textContent ?? '', /^maincurrent$/, 'the checked-out branch leads')
      assert.match(
        window.document.querySelector('[data-slot="command-status"]')?.textContent ?? '',
        /201 more branches/
      )
      await React.act(async () => {
        const input = document.querySelector<HTMLInputElement>('input[aria-label="Search branches"]')!
        Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')!.set!.call(input, 'topic/299')
        input.dispatchEvent(new window.Event('input', { bubbles: true }))
      })
      assert.deepEqual(
        options().map((option) => option.textContent),
        ['topic/299'],
        'the search covers every branch'
      )
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})
