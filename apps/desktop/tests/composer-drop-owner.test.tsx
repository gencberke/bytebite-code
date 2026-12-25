import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'

test(
  'the composer drop owner listens while mounted and refuses drops while a dialog covers it',
  { timeout: 10000 },
  async () => {
    const dom = new JSDOM('<!doctype html><html><body><div id="root"></div></body></html>', {
      url: 'http://localhost/',
      pretendToBeVisual: true
    })
    const window = dom.window
    const names = [
      'window',
      'document',
      'navigator',
      'Node',
      'Element',
      'HTMLElement',
      'HTMLButtonElement',
      'SVGElement',
      'Document',
      'DocumentFragment',
      'ShadowRoot',
      'MutationObserver',
      'NodeFilter',
      'KeyboardEvent',
      'MouseEvent',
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
    for (const name of names) define(name, window[name])
    define('IS_REACT_ACT_ENVIRONMENT', true)

    try {
      const React = await import('react')
      const { createRoot } = await import('react-dom/client')
      const { AttachmentIntake } = await import('../src/components/attachments/attachment-intake')
      const dropped: string[] = []
      const { ComposerDropOwner } = await import('../src/screens/composer-drop-owner')
      const { Dialog, DialogContent, DialogTitle, DialogDescription } = await import('../src/components/ui/dialog')
      const { TooltipProvider } = await import('../src/components/ui/tooltip')

      let accepts: (() => boolean) | undefined
      let released = 0
      const listenDrag = (check: () => boolean) => {
        accepts = check
        return () => {
          released++
          accepts = undefined
        }
      }
      let switching = false
      const root = createRoot(document.getElementById('root')!)
      const render = (dialogOpen: boolean, mounted = true) =>
        React.act(async () =>
          root.render(
            <TooltipProvider>
              {mounted ? (
                <ComposerDropOwner listenDrag={listenDrag} accepts={() => !switching}>
                  <AttachmentIntake onFiles={(_, files) => dropped.push(...files.map((file) => file.name))}>
                    <textarea aria-label="Message" />
                  </AttachmentIntake>
                </ComposerDropOwner>
              ) : null}
              <Dialog open={dialogOpen}>
                <DialogContent>
                  <DialogTitle>Delete Session</DialogTitle>
                  <DialogDescription>A dialog over the composer.</DialogDescription>
                </DialogContent>
              </Dialog>
            </TooltipProvider>
          )
        )
      try {
        await render(false)
        assert.equal(accepts?.(), true)
        const pane = document.getElementById('root')!
        const drop = (types: string[], files: File[]) =>
          pane.querySelector('textarea')!.dispatchEvent(
            Object.assign(new window.Event('drop', { bubbles: true, cancelable: true }), {
              dataTransfer: { types, files }
            })
          )
        assert.ok(drop(['text/plain'], []), 'the field handles text drops natively')
        assert.equal(drop(['Files', 'text/plain'], [new window.File(['x'], 'test.txt')]), false)
        assert.deepEqual(dropped, ['test.txt'])
        pane.dataset.paneActive = 'false'
        assert.equal(accepts?.(), false, 'an unfocused split cannot also take the native file drop')
        pane.dataset.paneActive = 'true'
        assert.equal(accepts?.(), true)
        switching = true
        assert.equal(accepts?.(), false, 'a Session switch refuses the drop')
        switching = false

        await render(true)
        await React.act(async () => new Promise((resolve) => setTimeout(resolve, 20)))
        assert.equal(accepts?.(), false, 'a modal dialog over the composer refuses the drop')

        await render(false)
        await React.act(async () => new Promise((resolve) => setTimeout(resolve, 20)))
        assert.equal(accepts?.(), true)

        // Settings replaces the Session screen, so the composer and its listener go away.
        await render(false, false)
        assert.equal(released, 1)
        assert.equal(accepts, undefined)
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
)
