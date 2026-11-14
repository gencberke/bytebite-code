import type { SessionController, SessionControllerState } from '@/app/session-controller'
import { SettingsPage } from '@/components/settings/settings-page'
import { ProviderManagement } from '@/components/settings/provider-management'
import { ActionErrorNotice } from '@/components/session-timeline/state-notices'
import { providerEntry } from './provider-mapping'

export function ProviderSettingsScreen({
  controller,
  state,
  onClose
}: {
  controller: SessionController
  state: SessionControllerState
  onClose(): void
}) {
  const source = controller.source.providers!
  return (
    <SettingsPage className="h-dvh" pageId="providers" pages={['providers']} onPageChange={() => {}} onClose={onClose}>
      <ProviderManagement
        instances={(state.providers?.instances ?? []).map((instance) =>
          providerEntry(instance, state.snapshot?.sessions ?? [])
        )}
        onSave={async (id, value) => {
          const receipt = id
            ? await source.edit(id, value, controller.commandId())
            : await source.create(value, controller.commandId())
          return receipt.accepted ? undefined : (receipt.error ?? 'Provider settings could not be saved.')
        }}
        onRemove={async (id) => {
          const receipt = await source.remove(id, controller.commandId())
          return receipt.accepted ? undefined : (receipt.error ?? 'Provider instance could not be removed.')
        }}
        onCheck={(id) => void controller.workAction(() => source.recheck(id, controller.commandId()))}
        onAcknowledge={(id, version) =>
          void controller.workAction(() => source.acknowledge(id, version, controller.commandId()))
        }
      />
      {state.error ? <ActionErrorNotice error={state.error} /> : null}
    </SettingsPage>
  )
}
