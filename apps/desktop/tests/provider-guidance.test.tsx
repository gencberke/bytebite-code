import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test, { type TestContext } from 'node:test'
import { JSDOM } from 'jsdom'
import type { ReactNode } from 'react'
import type { ProviderEntryView } from '../src/components/settings/provider-management-view'
import type { ProviderInstance, ProviderState } from '../src/app-source/provider-source'
import type { OnboardingAgentView, OnboardingRemovedAgentView } from '../src/components/onboarding/onboarding-view'

// Vite serves the provider marks' SVG files as URLs; here they are empty ones.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

// GEN-245: every provider dead end leads somewhere. An open Session says its account cannot start
// work, launch and first-run errors open Settings, a refused row Sign in says why, the first run
// says when finishing was not saved, and web links leave for the browser. Real components.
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

async function mount(node: ReactNode) {
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const root = createRoot(document.body.appendChild(document.createElement('div')))
  await React.act(async () => root.render(<TooltipProvider>{node}</TooltipProvider>))
  return {
    act: React.act,
    rerender: (next: ReactNode) => React.act(async () => root.render(<TooltipProvider>{next}</TooltipProvider>)),
    unmount: () => React.act(async () => root.unmount())
  }
}

const claude: ProviderInstance = {
  id: 'claude',
  provider: 'Claude',
  name: 'Default',
  command: 'claude',
  configDirectory: '',
  canCheck: true,
  status: 'signed-out',
  version: '2.1.311',
  models: [],
  catalogStale: false,
  reason: 'Claude Code is not signed in; sign in from Settings → Providers and retry',
  capabilities: { steer: false, questions: true, plan: true }
}

test('an open Session whose account is signed out says so above the composer and opens Settings', async (t) => {
  await withDom(t, async () => {
    const { providerTarget, versionNoticeOf } = await import('../src/screens/provider-target')
    type Controller = Parameters<typeof providerTarget>[0]
    type Session = NonNullable<Parameters<typeof providerTarget>[3]>
    const controller = { source: { providers: {} } } as unknown as Controller
    const session = { providerInstance: 'claude', provider: 'Claude' } as unknown as Session
    const opened: string[] = []
    const dismissed = new Set<string>()
    const warnings = {
      dismissed,
      dismiss: (key: string) => dismissed.add(key),
      updateRequests: {} as never,
      openProviderSettings: (returnTo: string) => opened.push(returnTo)
    }
    const state = (instance: ProviderInstance): ProviderState => ({ selectedId: 'default', instances: [instance] })
    const notice = (instance: ProviderInstance, selected?: string) =>
      versionNoticeOf(controller, providerTarget(controller, state(instance), selected, session, null), warnings)

    const ui = await mount(notice(claude, 's1'))
    try {
      const shown = document.querySelector('[data-slot="provider-status-notice"]')!
      assert.ok(shown, 'the notice shows for the open Session')
      assert.match(shown.textContent!, /Claude is not signed in/)
      assert.match(shown.textContent!, /sign in from Settings → Providers/)
      await ui.act(async () => button(shown, 'Open Settings')!.click())
      assert.deepEqual(opened, ['[data-slot="provider-status-notice"] button:first-child'])
      await ui.act(async () => button(shown, 'Dismiss')!.click())
      await ui.rerender(notice(claude, 's1'))
      assert.equal(document.querySelector('[data-slot="provider-status-notice"]'), null, 'dismissed')
      // The same account failing for another reason shows again.
      await ui.rerender(notice({ ...claude, status: 'missing', reason: 'Claude Code is not available in PATH.' }, 's1'))
      assert.match(document.body.textContent!, /Claude is not installed/)

      // A ready account, or the New session draft (which has its own setup notice), shows nothing.
      await ui.rerender(notice({ ...claude, status: 'ready', reason: null }, 's1'))
      assert.equal(document.querySelector('[data-slot="provider-status-notice"]'), null)
      await ui.rerender(notice({ ...claude, id: 'default' }))
      assert.equal(document.querySelector('[data-slot="provider-status-notice"]'), null)
    } finally {
      await ui.unmount()
    }
  })
})

test('the launch error opens Settings when it is given the way there', async (t) => {
  await withDom(t, async () => {
    // The tests compile JSX to React.createElement.
    const React = await import('react')
    const { LaunchConnectionNotice } = await import('../src/components/new-session/launch-connection')
    const opened: string[] = []
    const error = 'Codex is not signed in. Sign in from Settings → Providers, then retry setup.'
    const ui = await mount(
      <LaunchConnectionNotice
        provider="Codex"
        checking={false}
        error={error}
        onRefresh={() => undefined}
        onOpenSettings={() => opened.push('settings')}
      />
    )
    try {
      await ui.act(async () => button(document, 'Open Settings')!.click())
      assert.deepEqual(opened, ['settings'])
      await ui.rerender(
        <LaunchConnectionNotice provider="Codex" checking={false} error={error} onRefresh={() => undefined} />
      )
      assert.equal(button(document, 'Open Settings'), undefined)
    } finally {
      await ui.unmount()
    }
  })
})

test('missing providers open their own guides and check only the chosen tool until Check all', async (t) => {
  await withDom(t, async () => {
    const React = await import('react')
    const { ProviderManagement } = await import('../src/components/settings/provider-management')
    const { providerEntries } = await import('../src/components/settings/provider-management-samples')
    const { openWebLinksInBrowser } = await import('../src/real-source/external-links')
    const opened: string[] = []
    const checked: string[] = []
    const copied: string[] = []
    const stop = openWebLinksInBrowser(document, async (url) => opened.push(url))
    Object.defineProperty(navigator, 'clipboard', { value: { writeText: async (text: string) => copied.push(text) } })
    const missing: ProviderEntryView[] = providerEntries.map((entry) => ({
      ...entry,
      status: 'missing',
      version: undefined,
      reason: 'Searched: /bin, /Users/example/.local/bin.'
    }))
    const render = (instances: ProviderEntryView[]) => (
      <ProviderManagement
        instances={instances}
        onCheck={(id) => checked.push(id)}
        onRetryCheck={(id) => checked.push(id)}
      />
    )
    const ui = await mount(render(missing))
    try {
      const rows = [...document.querySelectorAll('[data-provider-instance]')]
      for (const row of rows) {
        const details = row.querySelector('details')!
        assert.equal(details.open, false)
        assert.match(details.textContent!, /Searched: \/bin/)
        row.querySelector<HTMLAnchorElement>('a')!.click()
      }
      assert.deepEqual(opened, [
        'https://developers.openai.com/codex/cli/',
        'https://code.claude.com/docs/en/setup#install-claude-code',
        'https://antigravity.google/docs/cli/getting-started',
        'https://opencode.ai/docs/'
      ])
      const codex = rows[0]!
      codex.querySelector('summary')!.click()
      await ui.act(async () =>
        codex.querySelector<HTMLButtonElement>('[aria-label="Copy the Codex install command"]')!.click()
      )
      assert.deepEqual(copied, ['npm install -g @openai/codex'])
      assert.deepEqual(checked, [], 'reading and copying instructions starts no provider check')
      await ui.act(async () => button(codex, 'Check again')!.click())
      assert.deepEqual(checked, ['default'])
      await ui.rerender(render([providerEntries[0]!, ...missing.slice(1)]))
      assert.equal(codex.querySelector('a'), null)
      assert.equal(codex.querySelector('details'), null)
      checked.length = 0
      await ui.act(async () => button(document, 'Check all')!.click())
      assert.deepEqual(
        checked,
        missing.map((instance) => instance.id)
      )
    } finally {
      stop()
      await ui.unmount()
    }
  })
})

test('a row Sign in the engine refuses says why on that row', async (t) => {
  await withDom(t, async () => {
    // The tests compile JSX to React.createElement.
    const React = await import('react')
    const { ProviderManagement } = await import('../src/components/settings/provider-management')
    const refusal = 'Provider sign-in is unavailable while Claude Code updates.'
    let answer: string | undefined = refusal
    const account: ProviderEntryView = {
      id: 'work',
      provider: 'Claude',
      name: 'Work',
      command: 'claude',
      configDirectory: '/data/providers/p1',
      mark: { name: 'Claude', mark: 'claude' },
      profile: { id: 'p1', revision: '1', executablePath: null },
      status: 'signed-out',
      catalog: [],
      catalogStale: false,
      identityLocked: false
    }
    const ui = await mount(
      <ProviderManagement instances={[account]} onCheck={() => undefined} onSignIn={async () => answer} />
    )
    try {
      const row = () => document.querySelector('[data-provider-instance="work"]')!
      assert.match(document.body.textContent!, /command-line tools on this computer/)
      await ui.act(async () => button(row(), 'Sign in')!.click())
      await ui.act(frame)
      assert.equal(row().querySelector('[role="alert"]')?.textContent, refusal)
      // Signed in from a terminal meanwhile: a Ready row keeps no refusal (Gemini review, 2026-12-05).
      await ui.rerender(
        <ProviderManagement
          instances={[{ ...account, status: 'ready' }]}
          onCheck={() => undefined}
          onSignIn={async () => answer}
        />
      )
      assert.equal(row().querySelector('[role="alert"]'), null, 'a Ready row shows no refusal')
      const rejected = {
        ...account,
        status: 'failed' as const,
        authenticationRejected: true,
        reason:
          'Claude Code rejected authentication for this request. Check the account in Settings → Providers or sign in again.'
      }
      await ui.rerender(
        <ProviderManagement
          instances={[rejected]}
          onCheck={() => undefined}
          onRetryCheck={() => undefined}
          onSignIn={async () => answer}
        />
      )
      assert.match(row().textContent!, /Authentication failed/)
      assert.equal(row().querySelector('[role="alert"]'), null, 'an older refusal cannot return after a good check')
      assert.ok(button(row(), 'Check again'))
      assert.ok(button(row(), 'Sign in'))
      assert.doesNotMatch(row().textContent!, /Not signed in/)
      // A refusal after a failed sign-in replaces its error instead of stacking under it.
      const failed = { ...account, signIn: { running: false, error: 'The sign-in page closed.' } } as ProviderEntryView
      await ui.rerender(
        <ProviderManagement instances={[failed]} onCheck={() => undefined} onSignIn={async () => answer} />
      )
      await ui.act(async () => button(row(), 'Sign in')!.click())
      await ui.act(frame)
      assert.deepEqual(
        [...row().querySelectorAll('[role="alert"]')].map((alert) => alert.textContent),
        [refusal]
      )
      // Trying again clears the old reason; an accepted sign-in leaves none.
      answer = undefined
      await ui.rerender(
        <ProviderManagement instances={[account]} onCheck={() => undefined} onSignIn={async () => answer} />
      )
      await ui.act(async () => button(row(), 'Sign in')!.click())
      await ui.act(frame)
      assert.equal(row().querySelector('[role="alert"]'), null)
    } finally {
      await ui.unmount()
    }
  })
})

const noAgentActions = {
  onInstall: async () => undefined,
  onCancelInstall: () => undefined,
  onSignIn: async () => undefined,
  onCancelSignIn: () => undefined,
  onRemove: async () => undefined,
  onAdd: async () => undefined
}

test('first-run install commands report a failed copy and can be copied again', async (t) => {
  await withDom(t, async () => {
    const React = await import('react')
    const { Onboarding } = await import('../src/components/onboarding/onboarding')
    const { ClipboardWriter } = await import('../src/components/session-timeline/copy-button')
    const command = 'npm install -g @openai/codex'
    const writes: string[] = []
    const write = (text: string) => {
      writes.push(text)
      if (writes.length === 1) throw new Error('Clipboard unavailable')
      return Promise.resolve()
    }
    const ui = await mount(
      <ClipboardWriter.Provider value={write}>
        <Onboarding
          initialStep="agents"
          agents={[{ id: 'default', provider: { name: 'Codex', mark: 'codex' }, status: 'missing', command }]}
          agentActions={noAgentActions}
          basics={{ theme: 'system', palette: 'neutral', editor: 'system' }}
          onCheckAgain={() => undefined}
          onBasicsChange={() => undefined}
          onFinish={() => undefined}
        />
      </ClipboardWriter.Provider>
    )
    try {
      const copy = document.querySelector<HTMLButtonElement>('[aria-label="Copy the Codex command"]')!
      await ui.act(async () => copy.click())
      assert.equal(copy.getAttribute('aria-label'), 'Copy failed')
      assert.equal(document.querySelector('code')?.textContent, command)
      await ui.act(async () => copy.click())
      assert.equal(copy.getAttribute('aria-label'), 'Copied')
      assert.deepEqual(writes, [command, command])
    } finally {
      await ui.unmount()
    }
  })
})

test('the first run signs in, removes and adds an agent in place, and a refusal stays on its row (GEN-352)', async (t) => {
  await withDom(t, async () => {
    const React = await import('react')
    const { Onboarding } = await import('../src/components/onboarding/onboarding')
    const codex = { id: 'default', provider: { name: 'Codex', mark: 'codex' as const } }
    const calls: string[] = []
    let refusal: string | undefined = 'Wait for the provider update to finish before removing this provider.'
    const render = (agents: OnboardingAgentView[], removed: OnboardingRemovedAgentView[] = []) => (
      <Onboarding
        initialStep="agents"
        agents={agents}
        removedAgents={removed}
        agentActions={{
          onInstall: async (id) => {
            calls.push(`install ${id}`)
            return refusal
          },
          onCancelInstall: (id) => void calls.push(`cancel install ${id}`),
          onSignIn: async (id) => void calls.push(`sign in ${id}`),
          onCancelSignIn: (id) => void calls.push(`cancel ${id}`),
          onRemove: async (id) => {
            calls.push(`remove ${id}`)
            return refusal
          },
          onAdd: async (id) => void calls.push(`add ${id}`)
        }}
        basics={{ theme: 'system', palette: 'neutral', editor: 'system' }}
        onCheckAgain={() => undefined}
        onBasicsChange={() => undefined}
        onFinish={async () => undefined}
      />
    )
    const signedOut: OnboardingAgentView = { ...codex, status: 'signed-out', reason: 'Codex is not signed in.' }
    const ui = await mount(render([signedOut]))
    const list = () => document.querySelector('section[aria-label="Agents"]')!
    const remove = () => list().querySelector<HTMLButtonElement>('button[aria-label="Remove Codex"]')!
    try {
      await ui.act(async () => button(list(), 'Sign in')!.click())
      await ui.rerender(render([{ ...signedOut, signIn: { running: true, url: null, error: null } }]))
      assert.match(list().textContent!, /Finish in your browser/)
      assert.equal(remove(), null, 'a running sign-in is cancelled first')
      await ui.act(async () => button(list(), 'Cancel')!.click())

      // The provider refused the saved account: the way on is the same Sign in, not only another check.
      await ui.rerender(render([{ ...signedOut, status: 'failed', signInRejected: true }]))
      assert.ok(button(list(), 'Sign in'))

      await ui.rerender(render([signedOut]))
      await ui.act(async () => remove().click())
      assert.match(list().querySelector('[role="alert"]')!.textContent!, /provider update to finish/)
      refusal = undefined
      await ui.act(async () => remove().click())
      await ui.rerender(render([], [{ ...codex, maker: 'OpenAI’s coding agent' }]))
      assert.ok(
        [...document.querySelectorAll('[role="status"]')].some(
          (entry) => entry.textContent === 'Codex removed from your list'
        )
      )
      assert.ok(button(document, 'Continue without an agent'), 'an empty list does not hold the first run')
      const removed = document.querySelector('section[aria-label="Removed agents"]')!
      await ui.act(async () => removed.querySelector<HTMLButtonElement>('button[aria-label="Add Codex"]')!.click())
      assert.deepEqual(calls, ['sign in default', 'cancel default', 'remove default', 'remove default', 'add default'])
    } finally {
      await ui.unmount()
    }
  })
})

test('the first run installs a missing agent on its row and offers the guide only after a failure', async (t) => {
  await withDom(t, async () => {
    const React = await import('react')
    const { Onboarding } = await import('../src/components/onboarding/onboarding')
    const calls: string[] = []
    const command = 'npm install -g @openai/codex'
    const missing: OnboardingAgentView = {
      id: 'default',
      provider: { name: 'Codex', mark: 'codex' },
      status: 'missing',
      installable: true,
      installGuide: 'https://example.com/guide',
      command
    }
    const render = (agent: OnboardingAgentView) => (
      <Onboarding
        initialStep="agents"
        agents={[agent]}
        agentActions={{
          ...noAgentActions,
          onInstall: async (id) => void calls.push(`install ${id}`),
          onCancelInstall: (id) => void calls.push(`cancel ${id}`)
        }}
        basics={{ theme: 'system', palette: 'neutral', editor: 'system' }}
        onCheckAgain={() => undefined}
        onBasicsChange={() => undefined}
        onFinish={() => undefined}
      />
    )
    const ui = await mount(render(missing))
    const list = () => document.querySelector('section[aria-label="Agents"]')!
    try {
      assert.equal(list().querySelector('a'), null, 'nothing to do by hand')
      assert.ok(!list().textContent!.includes(command))
      await ui.act(async () => button(list(), 'Install')!.click())
      await ui.rerender(render({ ...missing, install: { running: true, error: null } }))
      assert.match(list().textContent!, /Installing…/)
      await ui.act(async () => button(list(), 'Cancel')!.click())
      assert.deepEqual(calls, ['install default', 'cancel default'])

      await ui.rerender(render({ ...missing, install: { running: false, error: 'No connection.' } }))
      assert.match(list().querySelector('[role="alert"]')!.textContent!, /No connection/)
      assert.ok(button(list(), 'Try again'))
      assert.equal(list().querySelector('a')!.getAttribute('href'), 'https://example.com/guide')
      assert.ok(list().textContent!.includes(command))
    } finally {
      await ui.unmount()
    }
  })
})

test('the account step can be skipped, but not past an unsaved recovery code', async (t) => {
  await withDom(t, async () => {
    const React = await import('react')
    const { Onboarding } = await import('../src/components/onboarding/onboarding')
    const { AccountStep } = await import('../src/components/onboarding/account-step')
    const { sampleRemote } = await import('../src/components/remote/remote-samples')
    const render = (view: typeof sampleRemote) => (
      <Onboarding
        initialStep="account"
        agents={[]}
        renderAccount={(step) => <AccountStep view={view} {...step} />}
        agentActions={noAgentActions}
        basics={{ theme: 'system', palette: 'neutral', editor: 'system' }}
        onCheckAgain={() => undefined}
        onBasicsChange={() => undefined}
        onFinish={() => undefined}
      />
    )
    const signIn = { ...sampleRemote, stage: 'signIn' as const, username: undefined }
    const ui = await mount(render(signIn))
    try {
      assert.ok(button(document, 'Create account'), 'a new user starts with creating one')
      await ui.rerender(render({ ...sampleRemote, stage: 'name', recovery: 'AAAA-BBBB' }))
      assert.match(document.body.textContent!, /AAAA-BBBB/)
      assert.equal(button(document, 'Skip for now')!.disabled, true)
      assert.equal(button(document, 'Back')!.disabled, true)
      await ui.rerender(
        render({ ...sampleRemote, stage: 'add', computer: { ...sampleRemote.computer, allowed: false } })
      )
      assert.match(document.body.textContent!, /Remote access is off/)
      assert.doesNotMatch(document.body.textContent!, /Scan with/)
      await ui.rerender(render(signIn))
      await ui.act(async () => button(document, 'Skip for now')!.click())
      assert.equal(document.querySelector('h1')!.textContent, 'Make it yours')
    } finally {
      await ui.unmount()
    }
  })
})

test('the first run continues once an agent is ready and says when finishing was not saved', async (t) => {
  await withDom(t, async () => {
    // The tests compile JSX to React.createElement.
    const React = await import('react')
    const { Onboarding } = await import('../src/components/onboarding/onboarding')
    const codex = { id: 'codex', provider: { name: 'Codex', mark: 'codex' as const } }
    const agents: OnboardingAgentView[] = [
      { ...codex, status: 'ready', version: '0.167.0' },
      { id: 'claude', provider: { name: 'Claude Code', mark: 'claude' as const }, status: 'checking' }
    ]
    let finishes = 0
    let result: string | undefined = 'History write failed: disk I/O error'
    const onboarding = (list: OnboardingAgentView[], step: 'agents' | 'basics') => (
      <Onboarding
        key={step}
        initialStep={step}
        agents={list}
        basics={{ theme: 'system', palette: 'neutral', editor: 'system' }}
        onCheckAgain={() => undefined}
        onBasicsChange={() => undefined}
        agentActions={noAgentActions}
        onFinish={async () => {
          finishes += 1
          return result
        }}
      />
    )
    const ui = await mount(onboarding(agents, 'agents'))
    try {
      // Another agent's check still runs; the ready one is enough to continue.
      assert.equal(button(document, 'Continue')!.disabled, false)

      await ui.rerender(
        onboarding(
          [
            { id: 'opencode', provider: { name: 'Work', mark: 'opencode' }, status: 'ready', version: '2.4.5' },
            { ...codex, status: 'unsupported', reason: 'Install a newer Codex release.' }
          ],
          'agents'
        )
      )
      const summary = document.querySelector('section[aria-label="Agents"]')!.textContent!
      assert.doesNotMatch(summary, /Ready/)
      assert.match(summary, /Models listed/)
      assert.match(summary, /checks access to the selected model when you send/)
      assert.match(summary, /Unsupported version/)
      assert.equal(button(document, 'Continue')!.disabled, false)

      await ui.rerender(onboarding(agents, 'basics'))
      await ui.act(async () => button(document, 'Start using ByteBite Code')!.click())
      await ui.act(frame)
      assert.match(document.querySelector('[role="alert"]')!.textContent!, /disk I\/O error/)
      assert.ok(document.querySelector('[data-slot="onboarding"]'), 'the first run stays')
      // Another step starts without the error of the step that tried (Gemini review, 2026-12-05).
      await ui.act(async () => button(document, 'Back')!.click())
      assert.equal(document.querySelector('[role="alert"]'), null)
      // The button that was pressed left with its step; focus moves to the new step's heading.
      assert.equal(document.activeElement?.textContent, 'Set up your agents')
      await ui.act(async () => button(document, 'Continue')!.click())
      assert.equal(document.activeElement?.textContent, 'Make it yours')
      result = undefined
      await ui.act(async () => button(document, 'Start using ByteBite Code')!.click())
      await ui.act(frame)
      assert.equal(finishes, 2)
      assert.equal(document.querySelector('[role="alert"]'), null)
    } finally {
      await ui.unmount()
    }
  })
})

test('finishing the first run waits for its save and keeps a refusal', async () => {
  const { RealFirstRun } = await import('../src/real-source/first-run-source')
  let accepted = false
  const run = new RealFirstRun(
    async () => ({
      commandId: 'c',
      accepted,
      sessionId: null,
      turnId: null,
      projectId: null,
      error: accepted ? null : 'Settings storage is read-only.'
    }),
    () => 'c'
  )
  run.snapshot({ sequence: 1, settings: [] } as never)
  assert.equal(await run.complete(), 'Settings storage is read-only.')
  assert.equal(run.read(), false, 'the first run stays')
  accepted = true
  assert.equal(await run.complete(), undefined)
  assert.equal(run.read(), true)
})

test('Settings distinguishes OpenCode model listing from account access', async (t) => {
  await withDom(t, async () => {
    const React = await import('react')
    const { ProviderManagement } = await import('../src/components/settings/provider-management')
    const { providerEntries } = await import('../src/components/settings/provider-management-samples')
    const ui = await mount(<ProviderManagement instances={providerEntries} onCheck={() => undefined} />)
    try {
      const row = (id: string) => document.querySelector(`[data-provider-instance="${id}"]`)!.textContent!
      assert.match(row('opencode'), /Models listed/)
      assert.match(row('opencode'), /access.*when you send/i)
      assert.doesNotMatch(row('opencode'), /Ready/)
      assert.match(row('default'), /Ready/)
    } finally {
      await ui.unmount()
    }
  })
})

test('the first run names OpenCode with its mark and suggests no command for it (GEN-302)', async () => {
  const { onboardingAgents } = await import('../src/screens/onboarding-mapping')
  const opencode: ProviderInstance = {
    ...claude,
    id: 'opencode',
    provider: 'OpenCode',
    command: 'opencode',
    status: 'missing',
    version: null,
    reason:
      'OpenCode is not available in PATH or supported install locations. Install OpenCode and retry setup. Searched: /usr/local/bin, /Users/you/.opencode/bin.'
  }
  const state: ProviderState = { selectedId: 'claude', instances: [opencode, { ...opencode, status: 'unchecked' }] }
  // The app neither installs OpenCode nor signs it in, so its row has the check's reason and no command.
  assert.deepEqual(onboardingAgents(state), [
    {
      id: 'opencode',
      provider: { name: 'OpenCode', mark: 'opencode' },
      status: 'missing',
      version: undefined,
      reason: opencode.reason,
      command: undefined,
      installGuide: 'https://opencode.ai/docs/',
      installable: false,
      install: undefined,
      signIn: undefined
    },
    {
      id: 'opencode',
      provider: { name: 'OpenCode', mark: 'opencode' },
      status: 'checking',
      version: undefined,
      reason: opencode.reason,
      command: undefined,
      installGuide: undefined,
      installable: false,
      install: undefined,
      signIn: undefined
    }
  ])
})

test('a deferred screen keeps its state when its code arrives after it opened', async (t) => {
  await withDom(t, async () => {
    // The tests compile JSX to React.createElement.
    const React = await import('react')
    const { deferredScreen } = await import('../src/screens/deferred-screen')
    let arrive: (component: React.ComponentType<{ label: string }>) => void = () => undefined
    function Counter({ label }: { label: string }) {
      const [count, setCount] = React.useState(0)
      return (
        <button type="button" onClick={() => setCount(count + 1)}>
          {label} {count}
        </button>
      )
    }
    const { Deferred } = deferredScreen(
      () => new Promise<React.ComponentType<{ label: string }>>((resolve) => (arrive = resolve))
    )
    const ui = await mount(<Deferred label="Clicks" />)
    try {
      await ui.act(async () => arrive(Counter))
      await ui.act(frame)
      await ui.act(async () => document.querySelector('button')!.click())
      assert.equal(document.querySelector('button')!.textContent, 'Clicks 1')
      // A parent render after the code arrived must not swap the screen for a fresh copy.
      await ui.rerender(<Deferred label="Clicks" />)
      assert.equal(document.querySelector('button')!.textContent, 'Clicks 1')
    } finally {
      await ui.unmount()
    }
  })
})

test('web links that ask for a new window open in the system browser', async (t) => {
  await withDom(t, async (window) => {
    const { openWebLinksInBrowser } = await import('../src/real-source/external-links')
    const opened: string[] = []
    const stop = openWebLinksInBrowser(document, async (url) => opened.push(url))
    document.body.innerHTML = `
      <a id="sign-in" href="https://auth.example.com/oauth?state=1" target="_blank"><span>Open sign-in page</span></a>
      <a id="same" href="https://example.com/">same window</a>
      <a id="file" href="file:///etc/hosts" target="_blank">file</a>`
    const click = (id: string) => {
      const event = new window.MouseEvent('click', { bubbles: true, cancelable: true, button: 0 })
      document.querySelector(`#${id}`)!.firstChild!.dispatchEvent(event)
      return event.defaultPrevented
    }
    assert.equal(click('sign-in'), true)
    assert.deepEqual(opened, ['https://auth.example.com/oauth?state=1'])
    assert.equal(click('same'), false)
    assert.equal(click('file'), false)
    assert.equal(opened.length, 1)
    stop()
    click('sign-in')
    assert.equal(opened.length, 1, 'stopped')
  })
})
