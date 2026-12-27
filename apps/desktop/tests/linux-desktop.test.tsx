import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { SessionController } from '../src/app/session-controller'
import type { SettingsValues } from '../src/app-source/settings-source'

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

test('Linux uses host close and clipboard commands and exposes only supported desktop settings', async (t) => {
  const dom = new JSDOM('<div id="root"></div>', { url: 'http://localhost/' })
  const { window } = dom
  Object.defineProperty(window.navigator, 'platform', { value: 'Linux x86_64' })
  for (const [key, value] of Object.entries({
    window,
    document: window.document,
    navigator: window.navigator,
    HTMLElement: window.HTMLElement,
    IS_REACT_ACT_ENVIRONMENT: true
  })) {
    const previous = Object.getOwnPropertyDescriptor(globalThis, key)
    Object.defineProperty(globalThis, key, { configurable: true, value })
    t.after(() => {
      if (previous) Object.defineProperty(globalThis, key, previous)
      else Reflect.deleteProperty(globalThis, key)
    })
  }

  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { mockWindows, mockIPC } = await import('@tauri-apps/api/mocks')
  const { realPlatform, writeClipboardText } = await import('../src/real-source/platform-source')
  const { sessionIdActions, useSessionShortcuts } = await import('../src/screens/session-commands')
  const calls: unknown[] = []
  mockWindows('main')
  mockIPC((name, args) => {
    calls.push([name, args])
  })
  const controller = { platform: realPlatform, source: {} } as SessionController
  function Shortcuts({ onCloseTab }: { onCloseTab?: () => void }) {
    useSessionShortcuts(controller, { enabled: true, selected: undefined, onToggleSidebar() {}, onCloseTab })
    return null
  }
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  try {
    const press = (ctrlKey: boolean) =>
      window.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'w', ctrlKey, cancelable: true }))
    await React.act(async () => root.render(<Shortcuts onCloseTab={() => calls.push('tab')} />))
    assert.equal(press(true), false)
    assert.deepEqual(calls, ['tab'])
    await React.act(async () => root.render(<Shortcuts />))
    assert.equal(press(false), true)
    assert.equal(press(true), false)
    assert.deepEqual(calls, ['tab', ['plugin:window|close', { label: 'main' }]])

    const ids = sessionIdActions(controller, writeClipboardText, 'session-id', 'thread-id')
    ids.onCopySessionId()
    ids.onCopyThreadId?.()
    assert.deepEqual(calls.slice(2), [
      ['copy_text', { text: 'session-id' }],
      ['copy_text', { text: 'thread-id' }]
    ])

    const { applicationSettingsView } = await import('../src/screens/settings-mapping')
    const draft: SettingsValues = {
      autoContinue: false,
      keepRunning: true,
      detail: { reasoning: 'folded', toolCalls: 'folded', commandOutput: 'folded' }
    }
    assert.equal(
      applicationSettingsView({ draft, committed: draft, status: 'saved', error: null }).keepRunning,
      undefined
    )
    const { defaultAppearance } = await import('../src/app-source/appearance-source')
    const { applyAppearance } = await import('../src/app/appearance-root')
    applyAppearance(container, { ...defaultAppearance, translucency: 'high' }, false)
    assert.equal(container.dataset.windowMaterial, 'high')

    const { renderToStaticMarkup } = await import('react-dom/server')
    const { SettingsPage } = await import('../src/components/settings/settings-page')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { AppearanceSettings } = await import('../src/components/settings/appearance-settings')
    const { appearanceSettingsValue } = await import('../src/screens/appearance-mapping')
    const appearance = renderToStaticMarkup(
      <TooltipProvider>
        <SettingsPage pageId="appearance" onClose={() => {}} onPageChange={() => {}}>
          <AppearanceSettings
            value={appearanceSettingsValue({ ...defaultAppearance, translucency: 'min' })}
            onValueChange={() => {}}
          />
        </SettingsPage>
      </TooltipProvider>
    )
    assert.match(appearance, /Code size/)
    // A saved 10% shows as 20%: Linux has the Windows levels.
    assert.match(appearance, /aria-label="Transparency, 20%"/)

    const { notificationLabels } = await import('../src/components/settings/notification-settings-wording')
    assert.match(notificationLabels.unavailable, /desktop notification service/)
    const { keepAwakeView } = await import('../src/screens/keep-awake-mapping')
    assert.equal(
      keepAwakeView({ revision: 1, mode: 'on', state: 'failed' }).failure,
      'The system could not prevent sleep.'
    )
  } finally {
    await React.act(async () => root.unmount())
    window.close()
  }
})
