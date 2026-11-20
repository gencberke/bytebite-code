import type { ProviderInstance, ProviderSource } from '@/app-source/provider-source'
import type { SessionSummary } from '@/generated/contracts'
import type { ProviderEntryView } from '@/components/settings/provider-management-view'
import type { ProviderInstanceView } from '@/components/new-session/new-session-view'
import type { ProviderView } from '@/components/session-list/session-list-view'

export function providerMark(name: string): ProviderView {
  return { name, mark: name === 'Codex' ? 'codex' : name === 'Claude' ? 'claude' : undefined }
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
export function providerEntry(instance: ProviderInstance, sessions: SessionSummary[]): ProviderEntryView {
  return {
    ...instance,
    mark: providerMark(instance.provider),
    version: providerVersionLabel(instance.provider, instance.version),
    reason: instance.reason ?? undefined,
    catalog: instance.models.map((model) => model.label),
    identityLocked: sessions.some((session) => session.providerInstance === instance.id),
    capabilities: [
      instance.capabilities.questions ? 'Questions' : 'Questions unavailable',
      instance.capabilities.plan ? 'Plan' : 'Plan unavailable',
      instance.capabilities.steer ? 'Steering' : 'Steering unavailable'
    ].join(' · ')
  }
}
