import assert from 'node:assert/strict'
import test from 'node:test'
import { setTimeout } from 'node:timers/promises'
import { JSDOM } from 'jsdom'

test('Escape returns focus to the control that opened window capture', async () => {
  const { window } = new JSDOM('<!doctype html><button>Review capture</button><div id="root"></div>', {
    url: 'http://localhost/',
    pretendToBeVisual: true
  })
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const name of [
    'window',
    'document',
    'navigator',
    'HTMLElement',
    'HTMLInputElement',
    'HTMLButtonElement',
    'Element',
    'Node',
    'NodeFilter',
    'Document',
    'DocumentFragment',
    'ShadowRoot',
    'SVGElement',
    'MutationObserver',
    'Event',
    'CustomEvent',
    'KeyboardEvent',
    'FocusEvent',
    'getComputedStyle',
    'requestAnimationFrame',
    'cancelAnimationFrame',
    'IS_REACT_ACT_ENVIRONMENT'
  ]) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    const value = name === 'IS_REACT_ACT_ENVIRONMENT' ? true : Reflect.get(window, name)
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  try {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { WindowCapture } = await import('../src/components/attachments/window-capture')
    const root = createRoot(document.getElementById('root')!)
    const opener = document.querySelector('button')!
    const session = { id: 'draft', title: 'Draft' }
    const view = { session, id: 'preview', app: 'Chart', title: 'Timing', timeLabel: 'Now' }
    opener.focus()
    try {
      await React.act(async () => {
        root.render(
          <WindowCapture view={view} currentSession={session} onDiscard={() => root.render(null)} onAdd={() => {}} />
        )
      })
      assert.ok(document.querySelector('[role="dialog"]')?.contains(document.activeElement))
      await React.act(async () => {
        const escape = new window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
        document.activeElement!.dispatchEvent(escape)
      })
      // Radix restores focus on the next task after unmount.
      await React.act(async () => {
        await setTimeout(0)
      })
      assert.equal(document.querySelector('[role="dialog"]'), null)
      assert.ok(document.activeElement === opener)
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
})
