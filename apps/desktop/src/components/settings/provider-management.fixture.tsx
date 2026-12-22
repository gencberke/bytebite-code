import { defineFixture } from '@/fixtures/define-fixture'
import { SettingsPage } from './settings-page'
import { AddProviderDialog, type AddProviderStep } from './add-provider-dialog'
import { AccountEditor, ProviderManagement, RemoveProviderDialog } from './provider-management'
import { providerEntries, removedEntries } from './provider-management-samples'
import type { ProviderEntryView, RemovedProviderView } from './provider-management-view'
const actions = {
  onSave: async () => ({}),
  onRestore: async () => undefined,
  onSignIn: async () => undefined,
  onRemove: async () => undefined,
  onCancelSignIn() {},
  onCheck() {},
  onUpdate() {}
}
function page(
  instances: ProviderEntryView[],
  {
    checksEnabled = true,
    removed = [],
    onSignIn = actions.onSignIn
  }: {
    checksEnabled?: boolean
    removed?: RemovedProviderView[]
    onSignIn?: (id: string) => Promise<string | undefined>
  } = {}
) {
  return (
    <div className="h-150">
      <SettingsPage pageId="providers" onPageChange={() => {}} onClose={() => {}}>
        <ProviderManagement
          instances={instances}
          removed={removed}
          {...actions}
          onUpdateAll={() => undefined}
          onSignIn={onSignIn}
          onRetryCheck={actions.onCheck}
          updateChecks={{ enabled: checksEnabled, onChange: () => undefined }}
        />
      </SettingsPage>
    </div>
  )
}
function adding(step: AddProviderStep, instances = providerEntries, removed: RemovedProviderView[] = []) {
  return (
    <AddProviderDialog {...actions} initialStep={step} instances={instances} removed={removed} onClose={() => {}} />
  )
}
export const ready = defineFixture({ width: 1100, render: () => page(providerEntries) })
export const checking = defineFixture({
  width: 1100,
  render: () => page(providerEntries.map((instance) => ({ ...instance, status: 'checking' })))
})
export const stale = defineFixture({
  width: 1100,
  render: () =>
    page(
      providerEntries.map((instance) => ({
        ...instance,
        status: 'failed',
        catalogStale: true,
        reason: 'Provider check failed. Retry the check before starting work.'
      }))
    )
})
export const unsupported = defineFixture({
  width: 1100,
  render: () =>
    page([
      {
        ...providerEntries[0]!,
        status: 'unsupported',
        version: '0.166.0',
        reason: 'Codex 0.166.0 is outside the supported range. Install Codex 0.167.0 or newer.'
      },
      providerEntries[1]!
    ])
})
export const signedOut = defineFixture({
  width: 1100,
  render: () =>
    page([
      {
        ...providerEntries[0]!,
        status: 'signed-out',
        version: undefined,
        catalog: [],
        reason: 'Provider is signed out. Sign in with the provider, then retry the check.'
      },
      providerEntries[1]!
    ])
})

const namedInput = {
  provider: 'Codex' as const,
  name: 'Work',
  command: '',
  configDirectory: '/Users/example/.codex-work'
}
/** GEN-352: with two providers taken out, they lead the choice and say who makes them. Owner accepted 2026-12-22. */
export const addProvider = defineFixture({
  render: () => adding({ kind: 'choose' }, providerEntries.slice(0, 2), removedEntries)
})
/** GEN-352: every provider is in the list; Codex and Claude Code can still gain an account. Owner accepted 2026-12-22. */
export const addProviderAllListed = defineFixture({ render: () => adding({ kind: 'choose' }) })
export const addAccount = defineFixture({ render: () => adding({ kind: 'account', provider: 'Codex' }) })
/** GEN-223: a Claude account can name its email; paths wait under Advanced. */
export const addClaudeAccount = defineFixture({ render: () => adding({ kind: 'account', provider: 'Claude' }) })
const workAccount: ProviderEntryView = {
  ...providerEntries[1]!,
  id: 'claude-work',
  name: 'Work',
  command: 'claude',
  configDirectory: '/Users/example/Library/Application Support/dev.bytebite.code/providers/7f1c',
  profile: { id: 'work-profile', revision: '1', executablePath: null },
  status: 'signed-out',
  version: undefined,
  catalog: [],
  reason: 'Claude Code is not signed in; sign in from Settings → Providers and retry'
}
export const signingIn = defineFixture({
  width: 1100,
  render: () => page([providerEntries[0]!, { ...workAccount, signIn: { running: true, url: null, error: null } }])
})
/** GEN-245: the engine refused the row's Sign in; press Sign in to see its reason. Pending owner review. */
export const signInRefused = defineFixture({
  width: 1100,
  render: () =>
    page([providerEntries[0]!, workAccount], {
      onSignIn: async () => 'Provider sign-in is unavailable while Claude Code updates.'
    })
})
export const signInFailed = defineFixture({
  width: 1100,
  render: () =>
    page([
      providerEntries[0]!,
      { ...workAccount, signIn: { running: false, url: null, error: 'The sign-in timed out. Try again.' } }
    ])
})

/** GEN-352: the last step of Add provider, in each state it can stand in. Owner accepted 2026-12-22. */
const setup = (instance: ProviderEntryView, email?: string) =>
  adding({ kind: 'setup', find: () => true, email }, [instance])
const codexUnready = { ...providerEntries[0]!, version: undefined, catalog: [] }
export const setupChecking = defineFixture({ render: () => setup({ ...codexUnready, status: 'checking' }) })
export const setupMissing = defineFixture({ render: () => setup({ ...codexUnready, status: 'missing' }) })
export const setupMissingGuideOnly = defineFixture({
  render: () => setup({ ...providerEntries[2]!, status: 'missing', version: undefined, catalog: [] })
})
export const setupSignedOut = defineFixture({ render: () => setup({ ...codexUnready, status: 'signed-out' }) })
export const setupSigningIn = defineFixture({
  render: () =>
    setup(
      {
        ...workAccount,
        signIn: { running: true, url: 'https://auth.example.com/oauth/authorize', error: null }
      },
      'me@example.com'
    )
})
export const setupSignInFailed = defineFixture({
  render: () =>
    setup({ ...workAccount, signIn: { running: false, url: null, error: 'The sign-in timed out. Try again.' } })
})
/** The provider refused the account it has, so the way on is signing in again. */
export const setupRejected = defineFixture({
  render: () =>
    setup({
      ...providerEntries[1]!,
      status: 'failed',
      authenticationRejected: true,
      catalog: [],
      reason: 'Claude Code rejected its saved sign-in. Sign in again.'
    })
})
export const setupCheckFailed = defineFixture({
  render: () => setup({ ...codexUnready, status: 'failed', reason: 'Codex did not answer its check in time.' })
})
const codexBroken: ProviderEntryView = {
  ...codexUnready,
  status: 'incompatible',
  version: '0.160.1',
  reason: 'Codex 0.160.1 is incompatible with ByteBite Code. Install Codex 0.167.0 or newer.'
}
export const setupNeedsUpdate = defineFixture({
  render: () => setup({ ...codexBroken, update: { state: 'available', latestVersion: '0.170.0' } })
})
export const setupNeedsManualUpdate = defineFixture({
  render: () => setup({ ...codexBroken, manualUpdateCommand: 'brew upgrade --cask codex' })
})
export const setupUnsupported = defineFixture({
  render: () =>
    setup({
      ...providerEntries[0]!,
      status: 'unsupported',
      version: '0.150.0',
      reason: 'Codex 0.150.0 is outside the supported range. Install Codex 0.167.0 or newer.'
    })
})
export const setupReady = defineFixture({ render: () => setup(providerEntries[0]!) })
export const editBoundProfile = defineFixture({
  render: () => <AccountEditor identityLocked value={namedInput} onSave={async () => undefined} onClose={() => {}} />
})
export const profileSaveFailed = defineFixture({
  render: () => (
    <AccountEditor
      value={{ ...namedInput, configDirectory: 'relative' }}
      initialError="Choose an absolute provider configuration directory"
      onSave={async () => undefined}
      onClose={() => {}}
    />
  )
})
/** GEN-352: what stays and what stops, for a provider that can come back and an account that cannot. Owner accepted 2026-12-22. */
export const removeProvider = defineFixture({
  render: () => (
    <RemoveProviderDialog
      name="Codex"
      account={false}
      sessionCount={3}
      onRemove={actions.onRemove}
      onClose={() => {}}
    />
  )
})
export const removeAccount = defineFixture({
  render: () => (
    <RemoveProviderDialog name="Codex · Work" account sessionCount={1} onRemove={actions.onRemove} onClose={() => {}} />
  )
})
/** The account's visible list is empty, but archived sessions can still use it. */
export const removeAccountUnused = defineFixture({
  render: () => <RemoveProviderDialog name="Codex · Work" account onRemove={actions.onRemove} onClose={() => {}} />
})
export const noProviders = defineFixture({ width: 1100, render: () => page([], { removed: removedEntries }) })

// Provider updates and versions (GEN-137, approved by the owner on 2026-11-20). Messages are the engine's
// words from GEN-136; the update states follow T3 Code (D-54).
const codex = providerEntries[0]!
const claude = providerEntries[1]!

/** A newer Codex is available; one click updates it. */
export const updateAvailable = defineFixture({
  width: 1100,
  render: () => page([{ ...codex, update: { state: 'available', latestVersion: '0.170.0' } }, claude])
})

/** Pending: the shared action names the CLI it can update and leaves a manual install separate. */
export const updateAll = defineFixture({
  width: 1100,
  render: () =>
    page([
      { ...codex, update: { state: 'available', latestVersion: '0.170.0' } },
      {
        ...claude,
        update: { state: 'available', latestVersion: '2.1.320', manualCommand: 'brew upgrade --cask claude-code' }
      }
    ])
})

/** The installer runs; its latest line is the progress, and Check again waits for it. */
export const updating = defineFixture({
  width: 1100,
  render: () =>
    page([
      {
        ...codex,
        update: { state: 'updating', latestVersion: '0.170.0', output: '==> Upgrading codex 0.167.0 -> 0.170.0' }
      },
      claude
    ])
})

/** The update failed; its last output stays readable, with the installer's command as the way out. */
export const updateFailed = defineFixture({
  width: 1100,
  render: () =>
    page([
      {
        ...codex,
        update: {
          state: 'failed',
          latestVersion: '0.170.0',
          output: [
            '==> Upgrading codex 0.167.0 -> 0.170.0',
            '==> Downloading https://github.com/openai/codex/releases/download/rust-v0.170.0/codex-aarch64-apple-darwin.tar.gz',
            'curl: (6) Could not resolve host: github.com',
            'Error: codex: Failed to download resource "codex"'
          ].join('\n'),
          manualCommand: 'brew upgrade --cask codex'
        }
      },
      claude
    ])
})

/** ByteBite Code cannot update this install, so the card offers the command to copy. */
export const manualUpdate = defineFixture({
  width: 1100,
  render: () =>
    page([
      codex,
      {
        ...claude,
        update: {
          state: 'available',
          latestVersion: '2.1.320',
          manualCommand: 'npm install -g @anthropic-ai/claude-code@latest'
        }
      }
    ])
})

/** Older than the supported range. Work continues with a warning; updating clears it. */
export const oldVersion = defineFixture({
  width: 1100,
  render: () =>
    page([
      {
        ...codex,
        status: 'unsupported',
        version: '0.150.0',
        reason: 'Codex 0.150.0 is outside the supported range. Install Codex 0.167.0 or newer.',
        update: { state: 'available', latestVersion: '0.170.0' }
      },
      claude
    ])
})

/** A version known to be broken. Work is refused until another version is installed. */
export const brokenVersion = defineFixture({
  width: 1100,
  render: () =>
    page([
      {
        ...codex,
        status: 'incompatible',
        version: '0.160.1',
        reason: 'Codex 0.160.1 is incompatible with ByteBite Code. Install Codex 0.167.0 or newer.',
        update: { state: 'available', latestVersion: '0.170.0' }
      },
      claude
    ])
})

const opencode = providerEntries[3]!

/** Pending (GEN-302): OpenCode not found, naming the folders its search looked in. */
export const openCodeMissing = defineFixture({
  width: 1100,
  render: () =>
    page([
      ...providerEntries.slice(0, 3),
      {
        ...opencode,
        status: 'missing',
        version: undefined,
        catalog: [],
        reason:
          'OpenCode is not available in PATH or supported install locations. Install OpenCode and retry setup. ' +
          'Searched: /opt/homebrew/bin, /usr/local/bin, /usr/bin, /bin, /Users/you/.opencode/bin.'
      }
    ])
})

/** Pending (GEN-302): an OpenCode older than 2.4.2 works with the version's warning. */
export const openCodeOldVersion = defineFixture({
  width: 1100,
  render: () =>
    page([
      ...providerEntries.slice(0, 3),
      {
        ...opencode,
        status: 'unsupported',
        version: '2.4.1',
        reason: 'OpenCode 2.4.1 is outside the supported range. Install OpenCode 2.4.2 or newer.'
      }
    ])
})

export const updateChecksOff = defineFixture({
  width: 1100,
  render: () => page(providerEntries, { checksEnabled: false })
})

export const profileCheckFailed = defineFixture({
  width: 1100,
  render: () =>
    page([
      codex,
      claude,
      {
        ...claude,
        id: 'isolated-claude',
        name: 'Isolated Claude',
        configDirectory: '/Users/example/.claude-work',
        status: 'signed-out',
        version: undefined,
        catalog: [],
        reason: 'Claude Code is not signed in; sign in from Settings → Providers and retry'
      }
    ])
})

/** Pending: two missing tools, an account to sign in and one ready provider. */
const setupEntries: ProviderEntryView[] = [
  {
    ...codex,
    status: 'missing',
    version: undefined,
    catalog: [],
    reason:
      'Codex is not available in PATH or supported install locations. Install Codex and retry setup. Searched: /opt/homebrew/bin, /usr/local/bin, /Users/you/.local/bin.'
  },
  {
    ...claude,
    status: 'signed-out',
    version: undefined,
    catalog: [],
    reason: workAccount.reason
  },
  {
    ...providerEntries[2]!,
    status: 'missing',
    version: undefined,
    catalog: [],
    reason:
      'Antigravity is not available in PATH or supported install locations. Install Antigravity and retry setup. Searched: /opt/homebrew/bin, /usr/local/bin, /Users/you/.local/bin.'
  },
  opencode
]
export const setupRows = defineFixture({ width: 1100, render: () => page(setupEntries) })
export const setupRowsNarrow = defineFixture({ width: 560, render: () => page(setupEntries) })

/** Pending: the local CLI disappeared after a successful check. */
export const claudeMissing = defineFixture({
  width: 1100,
  render: () =>
    page([
      codex,
      {
        ...claude,
        status: 'missing',
        catalogStale: true,
        reason:
          'Claude Code is not available at /usr/local/bin/claude. Install Claude Code or correct the executable path and retry setup.'
      }
    ])
})

/** Pending: sign-in and recheck on a named account, alongside the built-in accounts. */
export const profileSignedOut = defineFixture({
  width: 1100,
  render: () => page([codex, claude, { ...workAccount, name: 'Isolated Claude' }])
})
