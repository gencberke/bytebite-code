import type { ProviderState } from '@/app-source/provider-source'
import type { SessionController } from '@/app/session-controller'
import {
  ProviderStatusNotice,
  ProviderUpdatingNotice,
  ProviderVersionNotice
} from '@/components/session-timeline/state-notices'
import type { DraftState, SessionSummary } from '@/generated/contracts'
import type { ProviderUpdateRequests } from '@/app/provider-update-requests'

/** The provider version warnings a reader dismissed, and where their actions lead. */
export type VersionWarnings = {
  dismissed: ReadonlySet<string>
  dismiss: (key: string) => void
  updateRequests: ProviderUpdateRequests
  openProviderSettings: (returnTo: string) => void
}

/** The provider instance the composer in view targets: the selected Session's, else the draft's. */
export function providerTarget(
  controller: SessionController,
  providers: ProviderState | undefined,
  selected: string | undefined,
  session: SessionSummary | undefined,
  setup: DraftState | null | undefined
) {
  const instanceId = selected ? session?.providerInstance : providers?.selectedId
  const instance = providers?.instances.find((entry) => entry.id === instanceId)
  const providerUpdate = providers?.updates?.entries.find((entry) => entry.providerInstance === instanceId)
  const setupCompatibility = setup?.availability?.compatibility
  const compatibility = controller.source.providers
    ? instance?.status === 'incompatible'
      ? 'broken'
      : instance?.status === 'unsupported'
        ? 'unsupported'
        : undefined
    : setupCompatibility?.status
  const compatibilityMessage = controller.source.providers
    ? instance?.reason
    : setupCompatibility && 'message' in setupCompatibility
      ? setupCompatibility.message
      : undefined
  const warningKey = JSON.stringify([
    instanceId ?? setup?.providerInstance,
    instance?.version ?? setup?.availability?.version
  ])
  const provider = instance?.provider ?? session?.provider ?? setup?.provider ?? 'Codex'
  // An open Session cannot start work on an account that is signed out, missing or failing its check.
  const status = selected
    ? (['signed-out', 'missing', 'failed'] as const).find((candidate) => candidate === instance?.status)
    : undefined
  const statusKey = status ? JSON.stringify([instanceId, status, instance?.reason]) : undefined
  return {
    instanceId,
    instance,
    providerUpdate,
    compatibility,
    compatibilityMessage,
    warningKey,
    provider,
    status,
    statusKey
  }
}

export function versionNoticeOf(
  controller: SessionController,
  target: ReturnType<typeof providerTarget>,
  warnings: VersionWarnings
) {
  const { providerUpdate, compatibility, compatibilityMessage, warningKey, provider } = target
  return providerUpdate?.state === 'updating' ? (
    <ProviderUpdatingNotice provider={provider} version={providerUpdate.latestVersion} />
  ) : compatibilityMessage &&
    (compatibility === 'broken' || (compatibility === 'unsupported' && !warnings.dismissed.has(warningKey))) ? (
    <ProviderVersionNotice
      provider={provider}
      compatibility={compatibility}
      message={compatibilityMessage}
      updateVersion={
        providerUpdate?.state === 'available' && !providerUpdate.manualCommand
          ? providerUpdate.latestVersion
          : undefined
      }
      onUpdate={providerUpdate ? () => void warnings.updateRequests.update(providerUpdate.providerInstance) : undefined}
      onOpenSettings={
        controller.source.providers
          ? () => warnings.openProviderSettings('[data-slot="provider-version-notice"] button:first-child')
          : undefined
      }
      onDismiss={() => warnings.dismiss(warningKey)}
    />
  ) : target.status && target.statusKey && target.instance?.reason && !warnings.dismissed.has(target.statusKey) ? (
    <ProviderStatusNotice
      provider={provider}
      status={target.status}
      message={target.instance.reason}
      onOpenSettings={
        controller.source.providers
          ? () => warnings.openProviderSettings('[data-slot="provider-status-notice"] button:first-child')
          : undefined
      }
      onDismiss={() => warnings.dismiss(target.statusKey!)}
    />
  ) : null
}
