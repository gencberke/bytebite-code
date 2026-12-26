import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test, { type TestContext } from 'node:test'
import { JSDOM } from 'jsdom'
import type { ProviderInstance } from '../src/app-source/provider-source'
import type { ProviderUpdates } from '../src/generated/contracts'
import type { ProviderUpdatesView } from '../src/components/status-bar/status-bar-view'

// Vite serves the provider marks' SVG files as URLs; here they are empty ones.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

// GEN-146: the status bar's update indicator and the Settings provider card offer only what is
// true. Rendered with the real components; the screen's request guard is covered by
// tests/app/provider-update-requests.test.mjs.
async function withDom(t: TestContext, run: (window: JSDOM['window']) => Promise<void>) {
  const dom = new JSDOM('<!doctype html><html><body></body></html>', {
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

const frame = () => new Promise((resolve) => setTimeout(resolve, 30))
const button = (root: ParentNode, text: string) =>
  [...root.querySelectorAll<HTMLButtonElement>('button')].find((item) => item.textContent?.trim() === text)

test('provider updates stays open across release checks, marking only available releases', async (t) => {
  await withDom(t, async () => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { ProviderUpdateIndicator } = await import('../src/components/status-bar/provider-update-indicator')
    const { updateFailedWithAvailable, updateFinished, updateRunning } =
      await import('../src/components/status-bar/status-bar-samples')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')

    const root = createRoot(document.body.appendChild(document.createElement('div')))
    const calls: string[] = []
    const render = (updates: ProviderUpdatesView) =>
      React.act(async () =>
        root.render(
          <TooltipProvider>
            <ProviderUpdateIndicator
              updates={updates}
              onRefresh={() => calls.push('refresh')}
              onUpdate={() => calls.push('install')}
              onOpenSettings={() => calls.push('settings')}
              onDismiss={() => calls.push('dismiss')}
            />
          </TooltipProvider>
        )
      )
    try {
      await render({ entries: [] })
      const trigger = document.querySelector<HTMLButtonElement>('button[aria-label^="Provider updates,"]')!
      const dot = () => trigger.querySelector('[data-slot="provider-update-dot"]')
      assert.equal(dot(), null)
      await React.act(async () => trigger.click())
      const popup = document.querySelector('[role="dialog"][aria-label="Provider updates"]')!
      const refresh = () => popup.querySelector<HTMLButtonElement>('button[aria-label="Refresh provider updates"]')!
      assert.match(popup.textContent!, /Refresh to check/)
      assert.deepEqual(calls, [], 'opening never starts a check or an install')
      await render({ entries: [], checksEnabled: false })
      assert.match(popup.textContent!, /Automatic checks are off/)
      await React.act(async () => refresh().click())
      await render({ entries: [], checkState: 'checking' })
      assert.match(popup.textContent!, /Checking for updates/)
      assert.equal(refresh().disabled, true)
      await React.act(async () => refresh().click())
      assert.deepEqual(calls, ['refresh'])
      await render({ entries: [], checkState: 'unavailable' })
      assert.match(popup.textContent!, /Could not check all providers/)
      assert.equal(refresh().disabled, false)
      assert.equal(dot(), null)
      await React.act(async () => button(popup, 'Provider settings')!.click())
      assert.deepEqual(calls, ['refresh', 'settings'])
      await render({ ...updateFailedWithAvailable, checkState: 'checking' })
      assert.equal(button(popup, 'Update all')?.disabled, true)
      await render({ entries: [], checkState: 'unavailable' })
      await React.act(async () => refresh().click())
      await render(updateFailedWithAvailable)
      assert.ok(dot(), 'a failure cannot hide another provider’s release')
      assert.match(trigger.getAttribute('aria-label')!, /update failed.*Update available/)
      assert.ok(button(popup, 'Update all'))
      await render(updateRunning)
      assert.equal(refresh().disabled, true)
      await render(updateFinished)
      assert.equal(dot(), null)
      await render({ entries: [], checkState: 'current' })
      assert.match(popup.textContent!, /No updates found/)
      assert.equal(dot(), null)
      assert.equal(popup.isConnected, true)
      assert.equal(trigger.isConnected, true)
      assert.deepEqual(calls, ['refresh', 'settings', 'refresh'])
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})

test('a failed version check shows an unverified install result in both provider views', async (t) => {
  await withDom(t, async () => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { ProviderUpdateIndicator } = await import('../src/components/status-bar/provider-update-indicator')
    const { ProviderManagement } = await import('../src/components/settings/provider-management')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { providerEntry, providerUpdatesView } = await import('../src/screens/provider-mapping')
    const note = 'The installer finished, but the installed version could not be verified.'
    const instance: ProviderInstance = {
      id: 'default',
      name: 'Default',
      provider: 'Codex',
      command: 'codex',
      configDirectory: '',
      status: 'failed',
      reason: 'Version check failed',
      version: null,
      models: [],
      catalogStale: true,
      capabilities: { plan: true, steer: true, questions: true }
    }
    const updates: ProviderUpdates = {
      checksEnabled: true,
      manualCommands: [],
      entries: [
        {
          providerInstance: instance.id,
          state: 'outdated',
          currentVersion: null,
          latestVersion: '0.170.0',
          output: note
        }
      ]
    }
    const root = createRoot(document.body.appendChild(document.createElement('div')))
    try {
      await React.act(async () =>
        root.render(
          <TooltipProvider>
            <ProviderUpdateIndicator
              onRefresh={() => undefined}
              updates={providerUpdatesView({ selectedId: instance.id, instances: [instance], updates })}
              onUpdate={() => undefined}
              onRetry={() => undefined}
              onDismiss={() => undefined}
              defaultOpen
            />
            <ProviderManagement instances={[providerEntry(instance, [], updates)]} onCheck={() => undefined} />
          </TooltipProvider>
        )
      )
      const popup = document.querySelector('[role="dialog"][aria-label="Provider updates"]')!
      const card = document.querySelector('[data-provider-instance="default"]')!
      const trigger = document.querySelector('button[aria-label^="Provider updates,"]')!
      assert.match(trigger.getAttribute('aria-label')!, /version unverified/i)
      for (const surface of [popup, card]) {
        assert.match(surface.textContent!, /version unverified/i)
        assert.ok(surface.textContent!.includes(note))
        assert.doesNotMatch(surface.textContent!, /still reports|still needs an update|Still 0\./)
      }
      assert.ok(button(popup, 'Try again'))
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})

test('Updated passes after three seconds in view, counting only while the window is focused', async (t) => {
  await withDom(t, async (window) => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { ProviderUpdateIndicator } = await import('../src/components/status-bar/provider-update-indicator')
    const { StatusBar } = await import('../src/components/status-bar/status-bar')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { updateFinished } = await import('../src/components/status-bar/status-bar-samples')

    let focused = true
    document.hasFocus = () => focused
    let seen = 0
    t.mock.timers.enable({ apis: ['setTimeout', 'Date'], now: 1_000 })
    const container = document.body.appendChild(document.createElement('div'))
    const root = createRoot(container)
    await React.act(async () =>
      root.render(
        <TooltipProvider>
          <StatusBar
            leading={
              <ProviderUpdateIndicator
                onRefresh={() => undefined}
                updates={updateFinished}
                onUpdate={() => undefined}
                onDismiss={() => undefined}
                onUpdatedSeen={() => seen++}
              />
            }
          />
        </TooltipProvider>
      )
    )
    try {
      await React.act(async () => t.mock.timers.tick(2_000))
      assert.equal(seen, 0)
      // Away from the window the time does not count.
      focused = false
      await React.act(async () => window.dispatchEvent(new window.FocusEvent('blur')))
      await React.act(async () => t.mock.timers.tick(10_000))
      assert.equal(seen, 0, 'time away from the window does not count')
      focused = true
      await React.act(async () => window.dispatchEvent(new window.FocusEvent('focus')))
      await React.act(async () => t.mock.timers.tick(999))
      assert.equal(seen, 0)
      await React.act(async () => t.mock.timers.tick(1))
      assert.equal(seen, 1, 'dismissed once it has shown for three seconds')
      await React.act(async () => t.mock.timers.tick(10_000))
      assert.equal(seen, 1)
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})

test('the status bar offers Try again on a still-outdated update it can run, and holds actions while pending', async (t) => {
  await withDom(t, async () => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { ProviderUpdateIndicator } = await import('../src/components/status-bar/provider-update-indicator')
    const { StatusBar } = await import('../src/components/status-bar/status-bar')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')

    const outdated = {
      entries: [
        {
          provider: { name: 'Codex', mark: 'codex' as const },
          instanceId: 'default',
          state: 'outdated' as const,
          currentVersion: '0.167.0',
          latestVersion: '0.170.0',
          fallbackCommand: 'brew upgrade --cask codex'
        }
      ]
    }
    const calls: string[] = []
    const container = document.body.appendChild(document.createElement('div'))
    const root = createRoot(container)
    const render = (updates: typeof outdated, pending = false) =>
      React.act(async () =>
        root.render(
          <TooltipProvider>
            <StatusBar
              onOpenSettings={() => undefined}
              leading={
                <ProviderUpdateIndicator
                  onRefresh={() => undefined}
                  updates={updates}
                  onUpdate={() => calls.push('update')}
                  onRetry={() => calls.push('retry')}
                  onDismiss={() => calls.push('dismiss')}
                  updatePending={pending}
                  dismissPending={pending}
                  defaultOpen
                />
              }
            />
          </TooltipProvider>
        )
      )
    try {
      await render(outdated)
      const popover = () => document.querySelector('[aria-label="Provider updates"][role="dialog"]')!
      assert.ok(popover(), 'popover open')
      assert.match(popover().textContent ?? '', /Update it with its installer:/)
      assert.match(popover().textContent ?? '', /brew upgrade --cask codex/)
      await React.act(async () => button(popover(), 'Try again')!.click())
      assert.deepEqual(calls, ['retry'])

      await render(outdated, true)
      assert.equal(button(popover(), 'Try again')!.disabled, true)
      assert.equal(button(popover(), 'Dismiss')!.disabled, true)
      await React.act(async () => button(popover(), 'Try again')!.click())
      assert.deepEqual(calls, ['retry'], 'a pending request takes no second click')

      // A manual install still offers its command and no Try again.
      await render({
        entries: [
          { ...outdated.entries[0]!, fallbackCommand: undefined, manualCommand: 'brew upgrade --cask codex' } as never
        ]
      })
      assert.equal(button(popover(), 'Try again'), undefined)

      // Removing the final notice leaves the check action and focus in the open popover.
      await render(outdated)
      button(popover(), 'Dismiss')!.focus()
      await render({ entries: [] })
      await React.act(frame)
      assert.equal(document.activeElement, popover())
      assert.ok(popover().querySelector('button[aria-label="Refresh provider updates"]'))
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})

test('the Settings card tries a still-outdated update again and disables it while pending', async (t) => {
  await withDom(t, async () => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { ProviderManagement } = await import('../src/components/settings/provider-management')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { providerEntries } = await import('../src/components/settings/provider-management-samples')

    const codex = providerEntries[0]!
    const updated: string[] = []
    const container = document.body.appendChild(document.createElement('div'))
    const root = createRoot(container)
    const render = (pending: boolean) =>
      React.act(async () =>
        root.render(
          <TooltipProvider>
            <ProviderManagement
              instances={[
                {
                  ...codex,
                  update: {
                    state: 'outdated',
                    latestVersion: '0.170.0',
                    fallbackCommand: 'brew upgrade --cask codex',
                    pending
                  }
                }
              ]}
              onCheck={() => undefined}
              onUpdate={(id) => updated.push(id)}
            />
          </TooltipProvider>
        )
      )
    try {
      await render(false)
      const row = container.querySelector('[data-provider-instance="default"]')!
      assert.match(row.textContent ?? '', /Codex still needs an update/)
      assert.match(row.textContent ?? '', /Update it with its installer:/)
      await React.act(async () => button(row, 'Try again')!.click())
      assert.deepEqual(updated, ['default'])
      await render(true)
      assert.equal(button(row, 'Try again')!.disabled, true)
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})

// GEN-149: a failed cleanup of a successful installer is added to its result and never replaces
// it, so the note shows with Updated and Outdated, not only with Failed.
test('a note added to a finished install shows with Updated and Outdated on both surfaces', async (t) => {
  await withDom(t, async () => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { ProviderUpdateIndicator } = await import('../src/components/status-bar/provider-update-indicator')
    const { ProviderManagement } = await import('../src/components/settings/provider-management')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { providerEntries } = await import('../src/components/settings/provider-management-samples')

    const note = 'Some installer processes could not be cleaned up.'
    const entry = (state: 'updated' | 'outdated') => ({
      provider: { name: 'Codex', mark: 'codex' as const },
      instanceId: 'default',
      state,
      currentVersion: state === 'updated' ? '0.170.0' : '0.167.0',
      latestVersion: '0.170.0',
      output: note
    })
    const container = document.body.appendChild(document.createElement('div'))
    const root = createRoot(container)
    try {
      for (const state of ['updated', 'outdated'] as const) {
        await React.act(async () =>
          root.render(
            <TooltipProvider>
              <ProviderUpdateIndicator
                onRefresh={() => undefined}
                updates={{ entries: [entry(state)] }}
                onUpdate={() => undefined}
                onRetry={() => undefined}
                onDismiss={() => undefined}
                defaultOpen
              />
            </TooltipProvider>
          )
        )
        const popover = document.querySelector('[aria-label="Provider updates"][role="dialog"]')
        assert.match(popover?.textContent ?? '', new RegExp(note), `status bar ${state} shows the note`)
      }

      await React.act(async () =>
        root.render(
          <TooltipProvider>
            <ProviderManagement
              instances={[
                {
                  ...providerEntries[0]!,
                  update: { state: 'outdated', latestVersion: '0.170.0', output: note }
                }
              ]}
              onCheck={() => undefined}
              onUpdate={() => undefined}
            />
          </TooltipProvider>
        )
      )
      const row = container.querySelector('[data-provider-instance="default"]')
      assert.match(row?.textContent ?? '', new RegExp(note), 'Settings shows the note with Outdated')
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})

test('app checks follow the saved channel, mark the trigger and never run a provider installer', async (t) => {
  await withDom(t, async () => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { ProviderUpdateIndicator } = await import('../src/components/status-bar/provider-update-indicator')
    const { AppUpdateSettings } = await import('../src/components/settings/application-settings')
    const { useAppUpdates } = await import('../src/app/use-app-updates')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const root = createRoot(document.body.appendChild(document.createElement('div')))
    const calls: string[] = []
    const source = {
      version: '1.0.0',
      history: [{ version: '1.0.0', notes: 'Offline release' }],
      recordUpgrade: () => false,
      channel: 'stable' as const,
      automatic: false,
      save(value: string) {
        calls.push('save ' + value)
      },
      async check(value: string) {
        calls.push('check ' + value)
        return value === 'beta'
          ? { version: '1.1.0', notes: '### New features\n- Preview changes ![pixel](https://example.org/image)' }
          : null
      },
      async install(value: string, version: string) {
        calls.push(value + ' ' + version)
        throw 'Finish active work.'
      }
    }
    function Menu() {
      const appUpdate = useAppUpdates(source)!
      return (
        <TooltipProvider>
          <ProviderUpdateIndicator
            updates={{ entries: [] }}
            appUpdate={appUpdate}
            onRefresh={() => calls.push('cli check')}
            onUpdate={() => calls.push('cli install')}
            onDismiss={() => {}}
            defaultOpen
          />
          <AppUpdateSettings appUpdate={appUpdate} />
        </TooltipProvider>
      )
    }
    const chooseChannel = async (label: string) => {
      const trigger = document.querySelector<HTMLButtonElement>('button[aria-label^="Update channel, "]')!
      await React.act(async () => {
        trigger.focus()
        trigger.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
      })
      const option = [...document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')].find(
        (item) => item.textContent === label
      )!
      await React.act(async () => option.click())
    }
    try {
      await React.act(async () => root.render(<Menu />))
      assert.equal(button(document.querySelector('[role="dialog"]')!, 'Beta'), undefined)
      const check = document.querySelector<HTMLButtonElement>('[aria-label="Check for app updates"]')!
      await React.act(async () => check.click())
      assert.match(document.body.textContent!, /No newer app version/)
      await chooseChannel('Beta')
      assert.ok(document.querySelector('[data-slot="provider-update-dot"]'))
      await React.act(async () => button(document, "What's New?")!.click())
      const dialog = document.querySelector('[data-slot="dialog-content"]')!
      assert.match(dialog.querySelector('details[open]')!.textContent!, /1.1.0Available.*Preview changes/s)
      assert.equal(dialog.querySelector('img'), null)
      await React.act(async () => dialog.querySelector<HTMLButtonElement>('[aria-label="Close"]')!.click())
      const install = button(document, 'Update & restart')!
      await React.act(async () => {
        install.click()
        install.click()
      })
      assert.match(document.body.textContent!, /Finish active work/)
      await chooseChannel('Stable')
      assert.equal(document.querySelector('[data-slot="provider-update-dot"]'), null)
      await React.act(async () => button(document, 'View changelog')!.click())
      assert.match(document.querySelector('details[open]')!.textContent!, /1.0.0Installed.*Offline release/s)
      assert.doesNotMatch(document.body.textContent!, /Preview changes/)
      assert.deepEqual(calls, [
        'check stable',
        'save beta',
        'check beta',
        'save beta',
        'beta 1.1.0',
        'save stable',
        'check stable'
      ])
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})

test('upgrade notices skip first launch, repeated launches and rollback, including beta promotion', async () => {
  const { recordUpgrade, installedHistory } = await import('../src/lib/release-notes')
  const dom = new JSDOM('', { url: 'http://localhost/' })
  try {
    const seen = (version: string) => recordUpgrade(dom.window.localStorage, version)
    assert.deepEqual(['1.0.0-beta.2', '1.0.0-beta.10', '1.0.0', '1.0.0', '0.9.0', '1.0.0'].map(seen), [
      false,
      true,
      true,
      false,
      false,
      false
    ])
    assert.deepEqual(
      installedHistory(
        { '/1.0.0-beta.2.md': 'beta', '/1.0.0.md': 'stable', '/1.1.0.md': 'future', '/0.9.0.md': 'older' },
        '1.0.0'
      ).map((r) => r.notes),
      ['stable', 'older']
    )
  } finally {
    dom.window.close()
  }
})

test('the post-update notice opens installed notes once, even with a newer offer', async (t) => {
  await withDom(t, async (window) => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { useAppUpdates } = await import('../src/app/use-app-updates')
    const { recordUpgrade } = await import('../src/lib/release-notes')
    const { UpgradeNotice } = await import('../src/components/status-bar/whats-new')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const source = {
      version: '1.0.0',
      history: [{ version: '1.0.0', notes: 'Already installed' }],
      channel: 'stable' as const,
      automatic: true,
      recordUpgrade: () => recordUpgrade(window.localStorage, '1.0.0', true),
      save() {},
      async check() {
        return { version: '1.1.0', notes: 'Available later' }
      },
      async install() {}
    }
    function Notice() {
      const app = useAppUpdates(source)!
      return app.upgraded ? (
        <TooltipProvider>
          <UpgradeNotice app={app} />
        </TooltipProvider>
      ) : null
    }
    const root = createRoot(document.body.appendChild(document.createElement('div')))
    try {
      await React.act(async () => root.render(<Notice />))
      await React.act(frame)
      assert.match(document.body.textContent!, /Updated to 1.0.0/)
      await React.act(async () => button(document, "What's New?")!.click())
      assert.match(document.querySelector('details[open]')!.textContent!, /Already installed/)
      assert.match(document.body.textContent!, /Available later/)
      await React.act(async () => document.querySelector<HTMLButtonElement>('[aria-label="Close"]')!.click())
      assert.doesNotMatch(document.body.textContent!, /Updated to/)
      await React.act(async () => root.render(<Notice key="relaunch" />))
      assert.doesNotMatch(document.body.textContent!, /Updated to/)
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})
