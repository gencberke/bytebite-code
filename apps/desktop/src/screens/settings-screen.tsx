import { RemoteSettings } from '@/components/remote/remote-settings'
import { useRemoteView } from './remote-access'
import type { RemoteDevices } from '@/app-source/remote-source'
import { useCallback, useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { SettingsPage } from '@/components/settings/settings-page'
import { settingsPages } from './settings-pages'
import { ProviderManagement } from '@/components/settings/provider-management'
import {
  providerAddFailed,
  providerRemoveFailed,
  providerSaveFailed,
  providerInstallFailed,
  providerSignInFailed
} from '@/components/settings/provider-management-wording'
import { ApplicationSettings, GeneralSettings, SettingsSaveStatus } from '@/components/settings/application-settings'
import { LocalErrorLog } from '@/components/settings/local-error-log'
import type { DiagnosticsSource } from '@/app-source/diagnostics-source'
import { AppearanceSettings } from '@/components/settings/appearance-settings'
import { SessionViewSettings } from '@/components/settings/settings-sections'
import { SceneSettings } from '@/components/settings/scene-settings'
import type { SettingsPageId } from '@/components/settings/settings-view'
import { ActionErrorNotice } from '@/components/session-timeline/state-notices'
import { providerEntry, removedProviders } from './provider-mapping'
import { applicationSettingsView, notificationSettingsView, titleChoiceId } from './settings-mapping'
import { SidebarSettings } from '@/components/settings/sidebar-settings'
import { appearanceSettingsValue, appearanceFromSettings } from './appearance-mapping'
import { useCustomScenes } from '@/app/use-custom-scenes'
import { ownScenesView } from './custom-scenes'
import { useAppearance } from './use-appearance'
import { useProviders } from './use-providers'
import type { ProviderUpdateRequests } from '@/app/provider-update-requests'
import type { UsageHistorySource } from '@/app-source/usage-history-source'
import type { UsageView } from '@/components/usage/usage-limits-view'
import { UsagePage } from '@/components/usage/usage-page'
import { usageHistoryPanelView } from './usage-history-mapping'
import { usageView } from './usage-limits-mapping'
import { chooseSidebar, useSidebarPreferences } from './sidebar-preferences'
import type { InactivityArchiveSource, SessionArchiveSource } from '@/app-source/session-archive-source'
import { ArchivedSessionsGroup, AutomaticArchiveGroup } from '@/components/settings/session-archive-settings'
import { automaticArchiveFailed } from '@/components/settings/session-archive-wording'
import { useArchivedSessions } from './use-archived-sessions'
import type { NotificationSettingsSource } from '@/app-source/notifications-source'
import { NotificationSettings } from '@/components/settings/notification-settings'
import { notificationSaveFailed } from '@/components/settings/notification-settings-wording'

function useSettingsPart<State>(
  source: { read(): State; subscribe(listener: () => void): () => void } | undefined
): State | undefined {
  const subscribe = useCallback((listener: () => void) => source?.subscribe(listener) ?? (() => {}), [source])
  const read = useCallback(() => source?.read(), [source])
  return useSyncExternalStore(subscribe, read)
}

/** Automatic archive: a refused save shows the last saved period again and says why where the user is. */
function SettingsAutomaticArchive({
  controller,
  source
}: {
  controller: SessionController
  source: InactivityArchiveSource
}) {
  const retention = controller.source.archiveRetention
  const days = useSettingsPart(source)
  const deleteDays = useSettingsPart(retention)
  const { outputRetention, previewOutputDeletion } = controller.source
  const outputDays = useSettingsPart(outputRetention)
  if (days === undefined || deleteDays === undefined || !retention) return null
  const save = (period: InactivityArchiveSource, next: number | null) =>
    void controller.workAction(async () => {
      const receipt = await period.choose(next)
      return receipt.accepted
        ? receipt
        : { ...receipt, error: automaticArchiveFailed(receipt.error, period === retention) }
    })
  return (
    <AutomaticArchiveGroup
      view={{ days, deleteDays }}
      output={
        outputRetention && previewOutputDeletion && outputDays !== undefined
          ? {
              days: outputDays,
              preview: previewOutputDeletion,
              save: (next) => outputRetention.choose(next)
            }
          : undefined
      }
      onDaysChange={(next) => save(source, next)}
      onDeleteDaysChange={(next) => save(retention, next)}
    />
  )
}

/** Notifications: a refused save shows the saved preferences again and says why where the user is. */
function SettingsNotifications({
  controller,
  source
}: {
  controller: SessionController
  source: NotificationSettingsSource
}) {
  const state = useSettingsPart(source)
  if (!state) return null
  return (
    <NotificationSettings
      view={notificationSettingsView(state)}
      onOpen={source.refreshPermission}
      onValueChange={(next) =>
        void controller.workAction(async () => {
          const receipt =
            next.enabled !== state.preferences.enabled
              ? await source.setEnabled(next.enabled)
              : await source.setCategories({ workCompletes: next.workCompletes, inputNeeded: next.inputNeeded })
          return receipt.accepted ? receipt : { ...receipt, error: notificationSaveFailed(receipt.error) }
        })
      }
    />
  )
}

/** The archived list reads while Archive shows and follows the engine's membership changes. */
function SettingsArchivedSessions({
  source,
  onOpenSession
}: {
  source: SessionArchiveSource
  onOpenSession?: (id: string) => void
}) {
  const { view, watch } = useArchivedSessions(source)
  return (
    <ArchivedSessionsGroup
      view={view}
      onOpen={onOpenSession}
      onRestore={(id) => void source.restore(id)}
      onRetry={source.retryArchived}
      onShowMore={source.loadMoreArchived}
      watch={watch}
    />
  )
}

function SettingsDiagnostics({ source }: { source: DiagnosticsSource }) {
  const view = useSettingsPart(source)
  if (!view) return null
  return (
    <LocalErrorLog
      onOpenProviderLogs={source.openProviderLogs}
      view={view}
      onOpen={() => source.openLog()}
      onClose={() => source.closeLog()}
      onRetry={() => source.retryLog()}
    />
  )
}

function SettingsUsage({
  source,
  configured,
  limits,
  onRefreshLimits,
  watchLimits
}: {
  source: UsageHistorySource
  configured: string[]
  limits: (nowMs: number) => UsageView
  onRefreshLimits?: (reason: 'open' | 'manual') => void
  watchLimits?: () => () => void
}) {
  const state = useSettingsPart(source)
  if (!state) return null
  return (
    <UsagePage
      history={usageHistoryPanelView(state, configured)}
      limits={limits}
      onOpen={source.open}
      onPeriodChange={source.choosePeriod}
      onRefreshHistory={source.refresh}
      onRefreshLimits={onRefreshLimits}
      watchLimits={watchLimits}
    />
  )
}

function SettingsProviders({
  controller,
  providers,
  updateRequests,
  onCheck
}: {
  controller: SessionController
  providers: ReturnType<typeof useProviders>
  updateRequests: ProviderUpdateRequests
  onCheck: (id: string) => void
}) {
  const source = controller.source.providers!
  const { sessions } = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  const updates = providers?.updates
  return (
    <ProviderManagement
      instances={(providers?.instances ?? []).map((instance) =>
        providerEntry(instance, sessions, updates, updateRequests.updatePending(instance.id))
      )}
      removed={removedProviders(providers)}
      onRestore={
        source.restore
          ? async (id) => {
              const receipt = await source.restore!(id, controller.commandId())
              return receipt.accepted ? undefined : (receipt.error ?? providerAddFailed)
            }
          : undefined
      }
      onSave={
        source.create && source.edit
          ? async (instance, value) => {
              const receipt = instance
                ? await source.edit!(instance.id, value, controller.commandId(), instance.profile)
                : await source.create!(value, controller.commandId())
              return receipt.accepted
                ? { profileId: receipt.providerProfileId }
                : { error: receipt.error ?? providerSaveFailed }
            }
          : undefined
      }
      onSignIn={
        source.signIn
          ? async (id, email) => {
              const receipt = await source.signIn!(id, email?.trim() || null, controller.commandId())
              return receipt.accepted ? undefined : (receipt.error ?? providerSignInFailed)
            }
          : undefined
      }
      onInstall={
        source.install
          ? async (id) => {
              const receipt = await source.install!(id, controller.commandId())
              return receipt.accepted ? undefined : (receipt.error ?? providerInstallFailed)
            }
          : undefined
      }
      onCancelInstall={
        source.cancelInstall ? (id) => void source.cancelInstall!(id, controller.commandId()) : undefined
      }
      onCancelSignIn={source.cancelSignIn ? (id) => void source.cancelSignIn!(id, controller.commandId()) : undefined}
      onRemove={
        source.remove
          ? async (instance) => {
              const receipt = await source.remove!(instance.id, controller.commandId(), instance.profile)
              return receipt.accepted ? undefined : (receipt.error ?? providerRemoveFailed)
            }
          : undefined
      }
      onCheck={onCheck}
      onRetryCheck={onCheck}
      onUpdate={updates ? (id) => void updateRequests.update(id) : undefined}
      onUpdateAll={updates ? () => void updateRequests.update(null) : undefined}
      updateChecks={
        updates
          ? {
              enabled: updates.checksEnabled,
              checking: updateRequests.refreshPending(),
              onChange: (enabled) =>
                void controller.action({
                  kind: 'setProviderUpdateChecks',
                  commandId: controller.commandId(),
                  enabled
                })
            }
          : undefined
      }
    />
  )
}

function RemoteAccessSettings({ remote }: { remote: RemoteDevices }) {
  return <RemoteSettings view={useRemoteView(remote)} />
}

export function SettingsScreen({
  appUpdate,
  controller,
  page,
  onPageChange,
  onClose,
  updateRequests,
  onOpenArchived
}: {
  controller: SessionController
  appUpdate?: import('@/components/status-bar/status-bar-view').AppUpdateView
  page: SettingsPageId
  onPageChange(page: SettingsPageId): void
  onClose(): void
  /** Leaves Settings and opens an archived Session to read. */
  onOpenArchived?: (id: string) => void
  /** The session screen's update requests, so a pending one stays pending across Settings and the status bar. */
  updateRequests: ProviderUpdateRequests
}) {
  const source = controller.source.providers!
  const providers = useProviders(source)
  useSyncExternalStore(updateRequests.subscribe, updateRequests.read)
  // The controller owns action errors; a refusal arriving while Settings is open renders here.
  const actionError = useSyncExternalStore(controller.subscribe, () => controller.actionError)
  const checkProvider = (id: string) => void controller.workAction(() => source.recheck(id, controller.commandId()))
  const settings = controller.source.settings
  const settingsState = useSettingsPart(settings)
  const selectedTitle = settingsState?.draft.titleModel
  const diagnostics = controller.source.diagnostics
  const sidebar = useSidebarPreferences(controller)
  const appearanceSource = controller.source.appearance
  const appearance = useAppearance(appearanceSource)
  const pages = settingsPages(controller)
  const shown = pages.includes(page) ? page : 'providers'
  const scenesSource = shown === 'scene' || shown === 'appearance' ? controller.source.customScenes : undefined
  const scenes = useCustomScenes(scenesSource, 'settings')
  const general = shown === 'general'
  const sessions = shown === 'sessions'
  const archive = shown === 'archive'
  const view =
    settingsState && (general || sessions || archive || shown === 'session-view')
      ? applicationSettingsView(settingsState, sessions ? providers : undefined)
      : undefined
  const automatic = archive && settingsState && !settingsState.load ? controller.source.inactivityArchive : undefined
  const archived = archive ? controller.source.sessionArchive : undefined
  const save =
    settings && view && (!archive || settingsState?.load)
      ? { view: view.save, retry: () => settings.retry() }
      : appearanceSource && appearance && (shown === 'appearance' || shown === 'scene')
        ? {
            view: { status: appearance.status, error: appearance.error ?? undefined },
            retry: () => appearanceSource.retry()
          }
        : undefined
  return (
    <SettingsPage
      pageId={shown}
      pages={pages}
      onPageChange={onPageChange}
      onClose={onClose}
      focusOnMount
      saveStatus={
        save && !(actionError && save.view.status === 'saved') ? (
          <SettingsSaveStatus view={save.view} onRetry={save.retry} />
        ) : undefined
      }
      notice={
        actionError ? <ActionErrorNotice error={actionError} onDismiss={controller.dismissActionError} /> : undefined
      }
    >
      {shown === 'remote' && controller.platform.remote && <RemoteAccessSettings remote={controller.platform.remote} />}
      {appearanceSource && appearance && shown === 'appearance' ? (
        <AppearanceSettings
          value={appearanceSettingsValue(appearance.draft)}
          ownScenes={scenesSource && scenes ? ownScenesView(scenesSource, scenes) : undefined}
          onValueChange={(value) => appearanceSource.update(appearanceFromSettings(value))}
        />
      ) : null}
      {sidebar && shown === 'sidebar' ? (
        <SidebarSettings value={sidebar} onChange={(patch) => chooseSidebar(controller, patch)} />
      ) : null}
      {appearanceSource && appearance && shown === 'scene' ? (
        <SceneSettings
          value={appearanceSettingsValue(appearance.draft)}
          ownScenes={scenesSource && scenes ? ownScenesView(scenesSource, scenes) : undefined}
          onValueChange={(value) => appearanceSource.update(appearanceFromSettings(value))}
        />
      ) : null}
      {settings && settingsState && !settingsState.load && view && general ? (
        <GeneralSettings
          appUpdate={appUpdate}
          view={view}
          onFileLinkTarget={(fileLinkTarget) => settings.update({ fileLinkTarget })}
          onEditor={(editor) => settings.update({ editor })}
        />
      ) : null}
      {settings && settingsState && !settingsState.load && view && sessions ? (
        <ApplicationSettings
          view={view}
          onKeepRunning={(keepRunning) => settings.update({ keepRunning })}
          onAutoContinue={(autoContinue) => settings.update({ autoContinue })}
          onAutoResumeLimited={(autoResumeLimited) => settings.update({ autoResumeLimited })}
          onIdleCompaction={(idleCompaction) => settings.update({ idleCompaction })}
          onFollowUpBehavior={(followUpBehavior) => settings.update({ followUpBehavior })}
          onDefaultPermission={(value) => settings.update({ defaultPermission: value === 'provider' ? null : value })}
          onTitleModel={(id) => {
            if (!id) {
              settings.update({ titleModel: null })
              return
            }
            for (const instance of providers?.instances ?? []) {
              const model = instance.models.find(
                (entry) => titleChoiceId({ providerInstance: instance.id, model: entry.id }) === id
              )
              if (model)
                settings.update({
                  titleModel: { providerInstance: instance.id, model: model.id, effort: model.defaultEffort }
                })
            }
          }}
          onTitleEffort={
            selectedTitle ? (effort) => settings.update({ titleModel: { ...selectedTitle, effort } }) : undefined
          }
        />
      ) : null}
      {automatic ? <SettingsAutomaticArchive controller={controller} source={automatic} /> : null}
      {archived ? <SettingsArchivedSessions source={archived} onOpenSession={onOpenArchived} /> : null}
      {general && diagnostics ? <SettingsDiagnostics source={diagnostics} /> : null}
      {settings && settingsState && !settingsState.load && shown === 'session-view' ? (
        <SessionViewSettings
          detail={settingsState.draft.detail}
          onDetailChange={(detail) => settings.update({ detail })}
        />
      ) : null}
      {shown === 'notifications' && controller.source.notifications ? (
        <SettingsNotifications controller={controller} source={controller.source.notifications} />
      ) : null}
      {shown === 'providers' ? (
        <SettingsProviders
          controller={controller}
          providers={providers}
          updateRequests={updateRequests}
          onCheck={checkProvider}
        />
      ) : null}
      {shown === 'usage' && controller.source.usageHistory ? (
        <SettingsUsage
          source={controller.source.usageHistory}
          configured={providers?.instances.map((instance) => instance.provider) ?? []}
          limits={(now) => usageView(providers?.usageLimits ?? [], providers?.instances ?? [], now)}
          onRefreshLimits={
            source.refreshUsageLimits ? (reason) => void controller.refreshUsageLimits(reason) : undefined
          }
          watchLimits={source.watchUsageLimits ? controller.watchUsageLimits : undefined}
        />
      ) : null}
    </SettingsPage>
  )
}
