import type { ProviderInstance, ProviderSource, ProviderState } from '@/app-source/provider-source'
import type { ProviderUpdate, ProviderUpdates, SessionSummary } from '@/generated/contracts'
import type { ProviderEntryView, RemovedProviderView } from '@/components/settings/provider-management-view'
import type { ProviderInstanceView } from '@/components/new-session/new-session-view'
import type { ProviderUpdatesView } from '@/components/status-bar/status-bar-view'
import type { ProviderMarkId, ProviderView } from '@/components/session-list/session-list-view'
import { providerInstanceName } from '../components/status-bar/provider-update-wording.ts'

export function providerDisplayName(provider: string) {
  return provider === 'Claude' ? 'Claude Code' : provider
}

const marks = new Map<string, ProviderMarkId>([
  ['Codex', 'codex'],
  ['Claude', 'claude'],
  ['Antigravity', 'antigravity'],
  ['OpenCode', 'opencode']
])

export function providerMark(name: string): ProviderView {
  return { name, mark: marks.get(name) }
}
/** Keep the reported version in provider state; strip Codex's CLI label for display only. */
export function providerVersionLabel(provider: string, version: string | null | undefined) {
  if (provider !== 'Codex' || !version) return version ?? undefined
  return /^codex-cli (v?\d+\.\d+\.\d+)$/.exec(version)?.[1] ?? version
}

export function providerChoice(instance: ProviderInstance, source: ProviderSource): ProviderInstanceView {
  return {
    id: instance.id,
    provider: providerMark(instance.provider),
    name: instance.name,
    unavailableReason: source.unavailableReason(instance.id)
  }
}
export function providerEntry(
  instance: ProviderInstance,
  sessions: SessionSummary[],
  updates?: ProviderUpdates,
  /** Whether an update of this instance's provider waits for its receipt. */
  updatePending = false
): ProviderEntryView {
  const update = updates?.entries.find((entry) => entry.providerInstance === instance.id)
  const sessionCount = sessions.filter((session) => session.providerInstance === instance.id).length
  return {
    ...instance,
    mark: providerMark(instance.provider),
    version: providerVersionLabel(instance.provider, instance.version),
    reason: instance.reason ?? undefined,
    catalog: instance.models.map((model) => model.label),
    identityLocked: sessionCount > 0,
    sessionCount,
    // Updated is the status bar's passing notice; the card shows what still needs the user.
    update:
      update && update.state !== 'updated'
        ? {
            ...updateDetails(update),
            state: update.state,
            versionUnverified: update.currentVersion === null,
            pending: updatePending
          }
        : undefined,
    manualUpdateCommand: updates?.manualCommands.find((entry) => entry.providerInstance === instance.id)?.command
  }
}

export function removedProviders(state: ProviderState | undefined): RemovedProviderView[] {
  return (state?.removed ?? []).map(({ id, provider }) => ({ id, provider, mark: providerMark(provider) }))
}

/** The status bar identifies each real instance, even when two belong to the same provider. */
export function providerUpdatesView(state: ProviderState | undefined, refreshPending = false): ProviderUpdatesView {
  return {
    checksEnabled: state?.updates?.checksEnabled,
    checkState: refreshPending ? 'checking' : state?.updates?.checkState,
    entries: (state?.updates?.entries ?? []).flatMap((update) => {
      const instance = state?.instances.find((entry) => entry.id === update.providerInstance)
      if (!instance) return []
      const provider = providerMark(instance.provider)
      provider.name = providerDisplayName(instance.provider)
      if (state?.instances.some((entry) => entry.id !== instance.id && entry.provider === instance.provider))
        provider.name = providerInstanceName(provider.name, instance.name)
      return [
        {
          ...updateDetails(update),
          state: update.state,
          currentVersion: update.currentVersion,
          provider,
          instanceId: instance.id
        }
      ]
    })
  }
}

function updateDetails(update: ProviderUpdate) {
  return {
    latestVersion: update.latestVersion,
    output: update.output,
    manualCommand: update.manualCommand,
    fallbackCommand: update.fallbackCommand
  }
}
