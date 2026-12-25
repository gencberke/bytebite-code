import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { ComponentProps } from 'react'

test('the working composer keeps Stop in the send slot and submits drafts by keyboard', async () => {
  const dom = new JSDOM('<!doctype html><div id="composer-root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    // The Stop tooltip opens on focus, and Radix announces it with a custom event.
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
    const { isMacPlatform } = await import('../src/lib/platform-keys')

    const events: string[] = []
    const container = document.getElementById('composer-root')!
    const root = createRoot(container)
    const render = (overrides: Partial<ComponentProps<typeof Composer>> = {}) =>
      React.act(async () =>
        root.render(
          <TooltipProvider>
            <Composer
              draft="Keep the draft until accepted"
              turn="working"
              sendMode="queue"
              alternateMode="steer"
              onDraftChange={() => {}}
              onSend={(mode) => events.push(mode)}
              onStop={() => events.push('stop')}
              {...overrides}
            />
          </TooltipProvider>
        )
      )
    const enter = (withModifier = false) =>
      React.act(async () => {
        container.querySelector('textarea')!.dispatchEvent(
          new window.KeyboardEvent('keydown', {
            key: 'Enter',
            bubbles: true,
            cancelable: true,
            metaKey: withModifier && isMacPlatform,
            ctrlKey: withModifier && !isMacPlatform
          })
        )
      })
    const stop = () => container.querySelector<HTMLButtonElement>('button[aria-label="Stop the agent"]')

    try {
      await render()
      assert.equal(stop()?.disabled, false, 'a working Turn keeps Stop enabled with a draft')
      assert.equal(container.querySelector('button[aria-label="Queue"]') === null, true, 'no Queue button')

      await render({
        // As `CardComposer` passes them: the work mode, then the model, on one track.
        locationControls: (
          <>
            <button>Permissions</button>
            <button>Current model</button>
          </>
        ),
        placeholder: 'Ask the selected provider',
        onAttach: () => events.push('attach')
      })
      const bar = container.querySelector('[data-slot="composer-bar"]')!
      // The card (GEN-290): the draft across the top, then one foot row inside the bar with Attach,
      // the controls and Stop, in that order; nothing sits under the bar.
      const foot = bar.querySelector('[data-slot="composer-foot"]')!
      assert.deepEqual(
        [...foot.querySelectorAll('button')].map((button) => button.getAttribute('aria-label') ?? button.textContent),
        ['Attach file', 'Permissions', 'Current model', 'Stop the agent']
      )
      assert.equal(bar.querySelector('[data-slot="composer-draft"]')?.nextElementSibling, foot)
      assert.equal(bar.nextElementSibling, null, 'nothing under the bar')
      const field = bar.querySelector('textarea')
      assert.equal(field?.placeholder, 'Ask the selected provider')
      const attach = bar.querySelector<HTMLButtonElement>('button[aria-label="Attach file"]')
      assert.ok(attach)
      assert.ok(bar.contains(stop()!))
      await React.act(async () => attach.click())
      assert.equal(events.pop(), 'attach')
      for (const init of [{ shiftKey: true }, { isComposing: true }]) {
        await React.act(async () =>
          field?.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Enter', bubbles: true, ...init }))
        )
      }
      assert.deepEqual(events, [], 'multiline and composing Enter do not send')

      await enter()
      await enter(true)
      assert.deepEqual(events, ['queue', 'steer'])

      await render({
        draft: '',
        alternateMode: undefined,
        allowPendingAttachments: true,
        attachments: [{ id: 'image', name: 'upload.png', kind: 'image', status: 'pending' }]
      })
      assert.equal(stop()?.disabled, false)
      await enter()
      assert.deepEqual(events, ['queue', 'steer', 'queue'], 'Enter submits pending attachment-only drafts')

      // GEN-172: Enter on a draft that cannot be queued says why, and Stop keeps its tooltip.
      const reason = () => container.querySelector('[data-slot="composer-reason"]')
      await render({ disabledReason: 'Provider model catalog is unavailable.' })
      assert.equal(reason()?.getAttribute('role'), 'status', 'the reason line is a status region')
      assert.equal(reason()?.textContent, '', 'nothing is said before the user acts')
      await enter()
      assert.equal(reason()?.textContent, 'Provider model catalog is unavailable.')
      await React.act(async () => stop()?.focus())
      assert.equal(
        document.querySelector('[role="tooltip"]')?.textContent,
        'Provider model catalog is unavailable.',
        'Stop names the reason'
      )
      await React.act(async () => stop()?.blur())
      await render({ disabledReason: 'Updating Codex…' })
      assert.equal(reason()?.textContent, '', 'a different reason waits for the next Enter')
      await enter()
      await enter(true)
      assert.equal(reason()?.textContent, 'Updating Codex…')
      const stopDuringUpdate = stop()
      assert.equal(stopDuringUpdate?.disabled, false)
      await React.act(async () => stopDuringUpdate?.click())
      assert.deepEqual(events, ['queue', 'steer', 'queue', 'stop'])
      assert.equal(container.querySelector('textarea')?.value, 'Keep the draft until accepted')

      await render()
      assert.equal(reason()?.textContent, '', 'the reason leaves once the draft can go')
      await render({ turn: 'stopping' })
      assert.equal(container.querySelector<HTMLButtonElement>('button[aria-label="Stopping…"]')?.disabled, true)
      await enter()
      assert.deepEqual(events, ['queue', 'steer', 'queue', 'stop', 'queue'])

      // GEN-378: one Escape only arms Stop and says so; a second, distinct press stops the same Turn once.
      events.length = 0
      const escape = (init: KeyboardEventInit = {}, key = 'Escape') =>
        React.act(async () => {
          container
            .querySelector('textarea')!
            .dispatchEvent(new window.KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init }))
        })
      const hint = 'Press Esc again to stop'
      await render({ stopTarget: 'turn-1' })
      await escape()
      assert.deepEqual(events, [])
      assert.equal(reason()?.textContent, hint)
      await escape({ repeat: true })
      assert.deepEqual(events, [], 'holding the key does not confirm')
      await escape()
      assert.deepEqual(events, ['stop'])
      assert.equal(reason()?.textContent, '')
      await escape()
      assert.deepEqual(events, ['stop'], 'the next press arms again')
      await render({ stopTarget: 'turn-2' })
      assert.equal(reason()?.textContent, '', 'another Turn starts unarmed')
      await escape()
      await escape({}, 'a')
      await escape()
      assert.deepEqual(events, ['stop'], 'another key between the presses disarms')
      await React.act(async () => {
        const field = container.querySelector('textarea')!
        field.focus()
        field.blur()
      })
      await escape()
      assert.deepEqual(events, ['stop'], 'leaving the box disarms')
      const draft = container.querySelector('textarea')!.value
      await render({ stopTarget: 'turn-2', draft: `${draft} pasted` })
      await escape()
      assert.deepEqual(events, ['stop'], 'text that arrives without a key press disarms')
      await render({ stopTarget: 'turn-2' })
      const tooltip = (event: Event) => event.preventDefault()
      window.document.addEventListener('keydown', tooltip, true)
      await escape()
      await escape()
      window.document.removeEventListener('keydown', tooltip, true)
      assert.equal(reason()?.textContent, '', 'Escape that closed something else does not count')
      await escape()
      assert.deepEqual(events, ['stop'])
      await React.act(async () => new Promise((resolve) => setTimeout(resolve, 2100)))
      assert.equal(reason()?.textContent, '', 'the first press expires')
      await escape()
      assert.deepEqual(events, ['stop'])
      const cancelled: string[] = []
      await render({
        stopTarget: 'turn-2',
        sendMode: 'save',
        editing: { id: 'q', onCancel: () => cancelled.push('q') }
      })
      assert.equal(reason()?.textContent, '')
      await escape()
      assert.deepEqual([cancelled, events], [['q'], ['stop']], 'Escape leaves a queue edit without arming Stop')
      await render({ stopTarget: 'turn-2' })
      await escape()
      assert.deepEqual(events, ['stop'])
      await React.act(async () => stop()?.click())
      assert.deepEqual(events, ['stop', 'stop'], 'the Stop button stays immediate')

      // GEN-285: an idle Session that cannot send says why on Enter too, beside the draft.
      await render({
        turn: 'idle',
        sendMode: 'send',
        alternateMode: undefined,
        disabledReason: 'Choose a folder first.'
      })
      assert.equal(reason()?.textContent, '')
      await enter()
      assert.equal(reason()?.textContent, 'Choose a folder first.')
      assert.deepEqual(events, ['stop', 'stop'], 'nothing was sent')
      // A short wait shows its progress in the send slot instead.
      await render({
        turn: 'idle',
        sendMode: 'send',
        alternateMode: undefined,
        disabledReason: 'Sending…',
        pending: true
      })
      await enter()
      assert.equal(reason()?.textContent, '')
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
})
