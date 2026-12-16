import { defineFixture } from '@/fixtures/define-fixture'
import { SettingsPage } from './settings-page'
import {
  AccountSignInDialog,
  ProviderManagement,
  ProviderInstanceEditor,
  RemoveProviderInstanceDialog
} from './provider-management'
import { providerEntries } from './provider-management-samples'
import type { ProviderEntryView } from './provider-management-view'
const actions = {
  onSave: async () => undefined,
  onRemove: async () => undefined,
  onCheck() {},
  onUpdate() {}
}
const managementActions = { ...actions, onSave: async () => ({}), onSignIn: async () => undefined, onCancelSignIn() {} }
function page(
  instances: ProviderEntryView[],
  checksEnabled?: boolean,
  retryFailedCheck = false,
  accounts = false,
  onSignIn: (id: string) => Promise<string | undefined> = managementActions.onSignIn
) {
  return (
    <div className="h-150">
      <SettingsPage pageId="providers" onPageChange={() => {}} onClose={() => {}}>
        <ProviderManagement
          instances={instances}
          namedProfiles={accounts || undefined}
          {...managementActions}
          onUpdateAll={accounts ? () => undefined : undefined}
          onSignIn={accounts ? onSignIn : undefined}
          onRetryCheck={retryFailedCheck ? actions.onCheck : undefined}
          updateChecks={checksEnabled === undefined ? undefined : { enabled: checksEnabled, onChange: () => undefined }}
        />
      </SettingsPage>
    </div>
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
export const editBound = defineFixture({
  width: 1100,
  render: () => (
    <ProviderInstanceEditor
      value={providerEntries[0]!}
      editing
      identityLocked
      onSave={actions.onSave}
      onClose={() => {}}
    />
  )
})

const namedInput = {
  provider: 'Codex' as const,
  name: 'Work',
  command: '',
  configDirectory: '/Users/example/.codex-work'
}
export const addProfile = defineFixture({
  render: () => (
    <ProviderInstanceEditor
      namedProfile
      value={{ ...namedInput, name: '', configDirectory: '' }}
      onSave={actions.onSave}
      onClose={() => {}}
    />
  )
})
/** GEN-223: a Claude account with only a name and an email; paths wait under Advanced. */
export const addClaudeAccount = defineFixture({
  render: () => (
    <ProviderInstanceEditor
      namedProfile
      value={{ provider: 'Claude', name: 'Work', command: '', configDirectory: '', email: 'me@example.com' }}
      onSave={actions.onSave}
      onClose={() => {}}
    />
  )
})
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
  render: () =>
    page(
      [providerEntries[0]!, { ...workAccount, signIn: { running: true, url: null, error: null } }],
      undefined,
      false,
      true
    )
})
/** GEN-245: the engine refused the row's Sign in; press Sign in to see its reason. Pending owner review. */
export const signInRefused = defineFixture({
  width: 1100,
  render: () =>
    page(
      [providerEntries[0]!, workAccount],
      undefined,
      false,
      true,
      async () => 'Provider sign-in is unavailable while Claude Code updates.'
    )
})
export const signInFailed = defineFixture({
  width: 1100,
  render: () =>
    page(
      [
        providerEntries[0]!,
        { ...workAccount, signIn: { running: false, url: null, error: 'The sign-in timed out. Try again.' } }
      ],
      undefined,
      false,
      true
    )
})
export const accountSignIn = defineFixture({
  render: () => (
    <AccountSignInDialog
      instance={{
        ...workAccount,
        provider: 'Codex',
        mark: providerEntries[0]!.mark,
        signIn: { running: true, url: 'https://auth.example.com/oauth/authorize', error: null }
      }}
      onSignIn={async () => undefined}
      onClose={() => {}}
    />
  )
})
export const accountReady = defineFixture({
  render: () => (
    <AccountSignInDialog
      instance={{ ...workAccount, status: 'ready', version: '2.1.311', reason: undefined }}
      email="me@example.com"
      onSignIn={async () => undefined}
      onClose={() => {}}
    />
  )
})
export const editBoundProfile = defineFixture({
  render: () => (
    <ProviderInstanceEditor
      namedProfile
      editing
      identityLocked
      value={namedInput}
      onSave={actions.onSave}
      onClose={() => {}}
    />
  )
})
export const profileSaveFailed = defineFixture({
  render: () => (
    <ProviderInstanceEditor
      namedProfile
      value={{ ...namedInput, configDirectory: 'relative' }}
      initialError="Choose an absolute provider configuration directory"
      onSave={actions.onSave}
      onClose={() => {}}
    />
  )
})
export const removeProfile = defineFixture({
  render: () => <RemoveProviderInstanceDialog name="Codex · Work" onRemove={actions.onRemove} onClose={() => {}} />
})
export const emptyProfiles = defineFixture({ width: 1100, render: () => page([]) })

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
    page(
      [
        { ...codex, update: { state: 'available', latestVersion: '0.170.0' } },
        {
          ...claude,
          update: { state: 'available', latestVersion: '2.1.320', manualCommand: 'brew upgrade --cask claude-code' }
        }
      ],
      true,
      true,
      true
    )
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
    page(
      [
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
      ],
      undefined,
      true
    )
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

export const updateChecks = defineFixture({ width: 1100, render: () => page(providerEntries, true) })

export const profileCheckFailed = defineFixture({
  width: 1100,
  render: () =>
    page(
      [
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
      ],
      true,
      true
    )
})

// Current desktop capabilities, including Add account and update checks. Preserve the instance-only reference above.
export const accountsReady = defineFixture({
  width: 1100,
  render: () => page(providerEntries, true, true, true)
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
export const setup = defineFixture({ width: 1100, render: () => page(setupEntries, true, true, true) })
export const setupNarrow = defineFixture({ width: 560, render: () => page(setupEntries, true, true, true) })

/** Pending: the local CLI disappeared after a successful check. */
export const claudeMissing = defineFixture({
  width: 1100,
  render: () =>
    page(
      [
        codex,
        {
          ...claude,
          status: 'missing',
          catalogStale: true,
          reason:
            'Claude Code is not available at /usr/local/bin/claude. Install Claude Code or correct the executable path and retry setup.'
        }
      ],
      true,
      true,
      true
    )
})

/** Pending: sign-in and recheck on a named account, alongside the built-in accounts. */
export const profileSignedOut = defineFixture({
  width: 1100,
  render: () => page([codex, claude, { ...workAccount, name: 'Isolated Claude' }], true, true, true)
})
