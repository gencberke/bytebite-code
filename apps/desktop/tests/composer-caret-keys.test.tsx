import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { ComponentProps } from 'react'

// ⌘↑ and ⌘↓ (Ctrl off macOS) choose the previous and next Session. While a draft is written they
// moved the selection in the sidebar instead of the caret to the draft's start or end.
test('⌘↑ and ⌘↓ move the caret in a written draft and change the Session from an empty one', async () => {
  const dom = new JSDOM('<!doctype html><div id="composer-root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  Object.defineProperty(window.navigator, 'platform', { value: 'Win32' })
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
    const { Composer } = await import('../src/components/composer/composer')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { useShortcuts } = await import('../src/lib/use-shortcuts')
    const { isMacPlatform } = await import('../src/lib/platform-keys')

    const { matchesShortcut } = await import('../src/lib/shortcuts')
    for (const [key, id] of [
      ['[', 'navigate-back'],
      [']', 'navigate-forward'],
      ['/', 'show-shortcuts']
    ] as const) {
      const altGr = { key, ctrlKey: true, altKey: true, metaKey: false, shiftKey: false }
      assert.equal(matchesShortcut(altGr, id), false)
      assert.ok(matchesShortcut({ ...altGr, altKey: false }, id))
    }

    const moves: string[] = []
    const drafts: string[] = []
    function SessionShortcuts() {
      useShortcuts({ 'previous-session': () => moves.push('previous'), 'next-session': () => moves.push('next') })
      return null
    }
    const container = document.getElementById('composer-root')!
    const root = createRoot(container)
    const render = (draft: string, staged: Partial<ComponentProps<typeof Composer>> = {}) =>
      React.act(async () =>
        root.render(
          <TooltipProvider>
            <SessionShortcuts />
            <Composer
              {...staged}
              draft={draft}
              turn="idle"
              sendMode="send"
              interrupted
              onBringBack={() => drafts.push('Run the tests again')}
              onDraftChange={(value) => drafts.push(value)}
              onSend={() => {}}
              onStop={() => {}}
            />
          </TooltipProvider>
        )
      )
    const press = (key: 'ArrowUp' | 'ArrowDown' | 'Tab', modified = true) => {
      const event = new window.KeyboardEvent('keydown', {
        key,
        bubbles: true,
        cancelable: true,
        metaKey: modified && isMacPlatform,
        ctrlKey: modified && !isMacPlatform
      })
      container.querySelector('textarea')!.dispatchEvent(event)
      return event
    }

    try {
      await render('First line\nsecond line')
      const up = press('ArrowUp')
      const down = press('ArrowDown')
      assert.deepEqual(moves, [], 'a written draft keeps the keys')
      assert.equal(up.defaultPrevented || down.defaultPrevented, false, 'the field moves its caret itself')

      press('ArrowUp', false)
      assert.deepEqual(drafts, [], 'a written draft is never replaced')

      const field = container.querySelector('textarea')!
      field.setSelectionRange(11, 11)
      assert.equal(press('Tab', false).defaultPrevented, true)
      assert.equal(drafts.pop(), 'First line\n    second line')
      await render('First line\n    second line')
      assert.equal(field.selectionStart, 15)
      assert.equal(press('Tab').defaultPrevented, false)
      await render('one\ntwo\nthree')
      field.setSelectionRange(1, 8, 'backward')
      press('Tab', false)
      assert.equal(drafts.pop(), '    one\n    two\nthree')
      await render('    one\n    two\nthree')
      assert.deepEqual([field.selectionStart, field.selectionEnd, field.selectionDirection], [5, 16, 'backward'])

      const stagedItems: Partial<ComponentProps<typeof Composer>>[] = [
        { restoredAttachmentCount: 1 },
        { attachments: [{ id: 'a', name: 'notes', status: 'pending', kind: 'file' }] },
        { skills: [{ id: 'review', label: 'Review' }] },
        { comments: [{ path: 'a', sectionIndex: 0, label: '1', layer: 'staged', diff: '+x', comment: 'Why?' }] }
      ]
      for (const staged of stagedItems) {
        await render('', staged)
        assert.equal(press('ArrowUp', false).defaultPrevented, false)
        assert.deepEqual(drafts, [])
      }
      await render('')
      for (const slot of ['dropdown-menu-content', 'popover-content', 'context-menu-content']) {
        const overlay = document.createElement('div')
        overlay.dataset.slot = slot
        document.body.append(overlay)
        assert.equal(press('ArrowUp').defaultPrevented, false)
        assert.deepEqual(moves, [])
        overlay.remove()
      }
      const edit = [...container.querySelectorAll('button')].find((button) =>
        button.textContent?.includes('Edit stopped message')
      )
      assert.ok(edit)
      edit.click()
      assert.equal(drafts.pop(), 'Run the tests again')
      press('ArrowUp')
      press('ArrowDown')
      assert.deepEqual(moves, ['previous', 'next'], 'an empty draft leaves them to the Session list')
      assert.deepEqual(drafts, [])
      press('ArrowUp', false)
      assert.deepEqual(drafts, ['Run the tests again'], '↑ alone brings the last message back')
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else delete (globalThis as Record<string, unknown>)[name]
    }
  }
})
