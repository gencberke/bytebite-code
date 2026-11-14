import type { SessionController, SessionControllerState } from '@/app/session-controller'
import { SettingsPage } from '@/components/settings/settings-page'
import { ProviderManagement } from '@/components/settings/provider-management'
import { ApplicationSettings, ErrorLogDialog, SettingsSaveStatus } from '@/components/settings/application-settings'
import { SessionViewSettings } from '@/components/settings/settings-sections'
import type { SettingsPageId } from '@/components/settings/settings-view'
import { StatusBar } from '@/components/status-bar/status-bar'
import { WorkingSessionsCount } from '@/components/status-bar/working-sessions-count'
import { ActionErrorNotice } from '@/components/session-timeline/state-notices'
import { providerEntry } from './provider-mapping'
import { applicationSettingsView, titleChoiceId } from './settings-mapping'

export function SettingsScreen({
  controller,
  state,
  page,
  onPageChange,
  onClose
}: {
  controller: SessionController
  state: SessionControllerState
  page: SettingsPageId
  onPageChange(page: SettingsPageId): void
  onClose(): void
}) {
  const source = controller.source.providers!
  const settings = controller.source.settings
  const view = state.settings ? applicationSettingsView(state.settings, state.providers) : undefined
  const working =
    state.snapshot?.sessions.filter(
      (session) => session.latestTurnStatus === 'working' || session.latestTurnStatus === 'stopping'
    ).length ?? 0
  return (
    <SettingsPage
      className="h-dvh"
      pageId={settings ? page : 'providers'}
      pages={settings ? ['general', 'session-view', 'providers'] : ['providers']}
      onPageChange={onPageChange}
      onClose={onClose}
      focusOnMount
      responsive
      footer={<StatusBar trailing={<WorkingSessionsCount count={working} />} />}
    >
      {settings && view ? <SettingsSaveStatus view={view.save} onRetry={() => settings.retry()} /> : null}
      {settings && view && page === 'general' ? (
        <ApplicationSettings
          view={view}
          onKeepRunning={(keepRunning) => settings.update({ keepRunning })}
          onAutoContinue={(autoContinue) => settings.update({ autoContinue })}
          onEditor={(editor) => settings.update({ editor })}
          onTitleModel={(id) => {
            for (const instance of state.providers?.instances ?? []) {
              const model = instance.models.find(
                (entry) => titleChoiceId({ providerInstance: instance.id, model: entry.id }) === id
              )
              if (model)
                settings.update({
                  titleModel: { providerInstance: instance.id, model: model.id, effort: model.defaultEffort }
                })
            }
          }}
          onTitleEffort={(effort) => settings.update({ titleModel: { ...state.settings!.draft.titleModel, effort } })}
          onOpenLog={controller.source.diagnostics ? () => controller.source.diagnostics!.openLog() : undefined}
        />
      ) : null}
      {settings && state.settings && page === 'session-view' ? (
        <SessionViewSettings
          detail={state.settings.draft.detail}
          onDetailChange={(detail) => settings.update({ detail })}
        />
      ) : null}
      {page === 'providers' || !settings ? (
        <ProviderManagement
          instances={(state.providers?.instances ?? []).map((instance) =>
            providerEntry(instance, state.snapshot?.sessions ?? [])
          )}
          onSave={
            source.create && source.edit
              ? async (id, value) => {
                  const receipt = id
                    ? await source.edit!(id, value, controller.commandId())
                    : await source.create!(value, controller.commandId())
                  return receipt.accepted ? undefined : (receipt.error ?? 'Provider settings could not be saved.')
                }
              : undefined
          }
          onRemove={
            source.remove
              ? async (id) => {
                  const receipt = await source.remove!(id, controller.commandId())
                  return receipt.accepted ? undefined : (receipt.error ?? 'Provider instance could not be removed.')
                }
              : undefined
          }
          onCheck={(id) => void controller.workAction(() => source.recheck(id, controller.commandId()))}
          onAcknowledge={(id, version) =>
            void controller.workAction(() => source.acknowledge(id, version, controller.commandId()))
          }
        />
      ) : null}
      {state.error ? <ActionErrorNotice error={state.error} /> : null}
      {state.diagnostics && controller.source.diagnostics ? (
        <ErrorLogDialog
          view={state.diagnostics}
          onClose={() => controller.source.diagnostics!.closeLog()}
          onRetry={() => controller.source.diagnostics!.retryLog()}
        />
      ) : null}
    </SettingsPage>
  )
}
