import { WhatsNew } from '../status-bar/whats-new'
import { useId } from 'react'
import type { SettingsPageId } from './settings-view'
import { FileLinkSettings, type FileLinkTarget } from './file-link-settings'
import { effortLabel } from '@/components/composer/effort-wording'
import { ExclamationMarkCircleIcon } from '@/components/ui/icons'
import { Button } from '@/components/ui/button'
import { NativeSelect } from '@/components/ui/native-select'
import { PendingIcon } from '@/components/ui/pending-icon'
import { Switch } from '@/components/ui/switch'
import { modKeyLabel } from '@/lib/platform-keys'
import { SettingsChoice, SettingsGroup, SettingsNote, SettingsRow } from './settings-rows'
import { sessionArchiveLabels } from './session-archive-wording'
import { fullAccessCaution, settingsSaveFailure } from './application-settings-wording'
import { SidebarSettingsGroup, type SidebarSettingsValue } from './settings-sections'
import { CompactIdleSessionsRow, type IdleCompactionView } from './compaction-setting'
import type { ApplicationSettingsView, DefaultPermissionView } from './application-settings-view'

const permissionChoices: { value: DefaultPermissionView; label: string }[] = [
  { value: 'provider', label: "Each provider's default" },
  { value: 'approval-required', label: 'Supervised' },
  { value: 'auto-accept-edits', label: 'Accept edits' },
  { value: 'full-access', label: 'Full access' }
]

type ChannelSetting = Pick<
  import('../status-bar/status-bar-view').AppUpdateView,
  'channel' | 'select' | 'phase' | 'saveError' | 'history' | 'version' | 'notes' | 'latest'
>

export function AppUpdateSettings({ appUpdate }: { appUpdate: ChannelSetting }) {
  return (
    <SettingsGroup title="App updates">
      <SettingsRow
        label="Update channel"
        description="Stable includes regular releases. Beta also includes early versions for testing."
      >
        <SettingsChoice
          label="Update channel"
          value={appUpdate.channel}
          choices={[
            { value: 'stable', label: 'Stable' },
            { value: 'beta', label: 'Beta' }
          ]}
          disabled={appUpdate.phase === 'installing' || appUpdate.phase === 'checking'}
          onValueChange={appUpdate.select}
        />
      </SettingsRow>
      <SettingsRow label="Release notes" description={`Installed version ${appUpdate.version}`}>
        <WhatsNew app={appUpdate} label="View changelog" />
      </SettingsRow>
      {appUpdate.saveError && <SettingsNote>Could not save the update channel. Try again.</SettingsNote>}
    </SettingsGroup>
  )
}

type GeneralProps = {
  appUpdate?: ChannelSetting
  view: ApplicationSettingsView
  onSidebar?(value: SidebarSettingsValue): void
  onFileLinkTarget(value: FileLinkTarget): void
  onEditor?(value: NonNullable<ApplicationSettingsView['editor']>): void
}

export function GeneralSettings({ appUpdate, view, onSidebar, onFileLinkTarget, onEditor }: GeneralProps) {
  return (
    <>
      {view.sidebar && onSidebar ? <SidebarSettingsGroup value={view.sidebar} onValueChange={onSidebar} /> : null}
      {view.editor !== undefined && onEditor ? (
        <FileLinkSettings
          editor={view.editor}
          openIn={view.fileLinkTarget ?? 'side-panel'}
          onOpenIn={onFileLinkTarget}
          onEditor={onEditor}
        />
      ) : null}
      {appUpdate && <AppUpdateSettings appUpdate={appUpdate} />}
    </>
  )
}

type Props = {
  view: ApplicationSettingsView
  onKeepRunning?(value: boolean): void
  onAutoContinue(value: boolean): void
  onAutoResumeLimited?(value: boolean): void
  onIdleCompaction?(value: IdleCompactionView): void
  onFollowUpBehavior?(value: NonNullable<ApplicationSettingsView['followUpBehavior']>): void
  onTitleModel?(id: string): void
  onTitleEffort?(effort: string): void
  onDefaultPermission?(value: DefaultPermissionView): void
}

export function settingsSections(
  page: SettingsPageId,
  view?: ApplicationSettingsView,
  extras: {
    dashboard?: boolean
    updates?: boolean
    automatic?: boolean
    archived?: boolean
    diagnostics?: boolean
  } = {}
) {
  const sections: string[] = []
  if (page === 'general') {
    if (view?.sidebar) sections.push('Sidebar')
    if (view?.editor !== undefined) sections.push('Editor')
    if (extras.updates) sections.push('App updates')
    if (extras.dashboard) sections.push('Dashboard')
    if (extras.diagnostics) sections.push('Diagnostics')
  } else if (page === 'sessions' && view) {
    sections.push('Sessions')
    if (view.defaultPermission !== undefined) sections.push('Permissions')
    if (view.title) sections.push('Session titles')
  } else if (page === 'archive') {
    if (extras.automatic) sections.push(sessionArchiveLabels.group)
    if (extras.archived) sections.push(sessionArchiveLabels.list)
  } else return undefined
  return sections
}

export function ApplicationSettings({
  view,
  onKeepRunning,
  onAutoContinue,
  onAutoResumeLimited,
  onIdleCompaction,
  onFollowUpBehavior,
  onTitleModel,
  onTitleEffort,
  onDefaultPermission
}: Props) {
  const { title, defaultPermission } = view
  const continueDescription = useId()
  const limitDescription = useId()
  return (
    <>
      <SettingsGroup title="Sessions" showTitle={false}>
        {view.keepRunning !== undefined && onKeepRunning ? (
          <SettingsRow
            label="Keep sessions running when the window closes"
            description="Work continues in the background. Quitting the application still stops it."
          >
            <Switch
              aria-label="Keep sessions running when the window closes"
              checked={view.keepRunning}
              onCheckedChange={onKeepRunning}
            />
          </SettingsRow>
        ) : null}
        <SettingsRow
          label="Continue interrupted turns automatically"
          description={
            <span id={continueDescription}>
              Turning this on starts a 10-second countdown for eligible turns already waiting. After each restart, the
              countdown starts even in unopened sessions. Open a session to cancel.
            </span>
          }
        >
          <Switch
            aria-label="Continue interrupted turns automatically"
            aria-describedby={continueDescription}
            checked={view.autoContinue}
            onCheckedChange={onAutoContinue}
          />
        </SettingsRow>
        {view.autoResumeLimited !== undefined && onAutoResumeLimited ? (
          <SettingsRow
            label="Resume after usage limits"
            description={
              <span id={limitDescription}>
                For new limits, allow one automatic retry per reset. Turning this off keeps scheduled retries. Cancel
                them in each session.
              </span>
            }
          >
            <Switch
              aria-label="Resume after usage limits"
              aria-describedby={limitDescription}
              checked={view.autoResumeLimited}
              onCheckedChange={onAutoResumeLimited}
            />
          </SettingsRow>
        ) : null}
        {view.idleCompaction !== undefined && onIdleCompaction ? (
          <CompactIdleSessionsRow value={view.idleCompaction} onValueChange={onIdleCompaction} />
        ) : null}
        {view.followUpBehavior !== undefined && onFollowUpBehavior ? (
          <SettingsRow
            label="Messages sent while the agent works"
            description={`Queue them for the next turn or steer the current one. Press ${modKeyLabel}Enter to do the other for one message.`}
          >
            <SettingsChoice
              label="Messages sent while the agent works"
              value={view.followUpBehavior}
              choices={[
                { value: 'queue', label: 'Queue' },
                { value: 'steer', label: 'Steer' }
              ]}
              onValueChange={onFollowUpBehavior}
            />
          </SettingsRow>
        ) : null}
      </SettingsGroup>
      {defaultPermission !== undefined && onDefaultPermission ? (
        <SettingsGroup title="Permissions">
          <SettingsRow
            label="Default permissions"
            description={
              <>
                <span className="block">
                  New sessions start with these permissions, in each provider's matching mode. You can still change them
                  in the composer.
                </span>
                {view.permissionModes?.[defaultPermission] ? (
                  <span data-slot="permission-modes" className="mt-1 block">
                    {view.permissionModes[defaultPermission]}
                  </span>
                ) : null}
                {defaultPermission === 'full-access' ? (
                  <span className="mt-1 block text-status-warning-text">{fullAccessCaution}</span>
                ) : null}
              </>
            }
          >
            <NativeSelect
              aria-label="Default permissions"
              className="w-64 shrink-0"
              value={defaultPermission}
              onChange={(event) => {
                const choice = permissionChoices.find((entry) => entry.value === event.target.value)
                if (choice) onDefaultPermission(choice.value)
              }}
            >
              {permissionChoices.map((choice) => (
                <option key={choice.value} value={choice.value}>
                  {choice.label}
                </option>
              ))}
            </NativeSelect>
          </SettingsRow>
        </SettingsGroup>
      ) : null}
      {title && onTitleModel ? (
        <SettingsGroup
          title="Session titles"
          description="One model generates titles across all Sessions. It does not change the model used for your conversation."
        >
          <SettingsRow label="Title model">
            <NativeSelect
              aria-label="Title model"
              className="w-64 shrink-0"
              value={title.selected}
              onChange={(event) => onTitleModel(event.target.value)}
            >
              <option value="">No title model</option>
              {title.choices.map((choice) => (
                <option key={choice.id} value={choice.id}>
                  {choice.label}
                </option>
              ))}
            </NativeSelect>
          </SettingsRow>
          {onTitleEffort && title.efforts.length ? (
            <SettingsRow label="Reasoning effort">
              <NativeSelect
                aria-label="Title reasoning effort"
                className="w-64 shrink-0"
                value={title.effort ?? ''}
                onChange={(event) => onTitleEffort(event.target.value)}
              >
                {title.effort && !title.efforts.includes(title.effort) ? (
                  <option value={title.effort}>{effortLabel(title.effort)} (unavailable)</option>
                ) : null}
                {title.efforts.map((effort) => (
                  <option key={effort} value={effort}>
                    {effortLabel(effort)}
                  </option>
                ))}
              </NativeSelect>
            </SettingsRow>
          ) : null}
          <SettingsNote>
            {title.notice ??
              'If this model is unavailable, the first message supplies the title. Manual titles are preserved.'}
          </SettingsNote>
        </SettingsGroup>
      ) : null}
    </>
  )
}

export function SettingsSaveStatus({ view, onRetry }: { view: ApplicationSettingsView['save']; onRetry(): void }) {
  return (
    <div
      data-slot="settings-save-status"
      data-save-status={view.status}
      role="status"
      // The height of its one action, so a failed save does not push the page down.
      className="flex min-h-control-xs items-center gap-2 text-xs text-muted-foreground wrap-anywhere"
    >
      {view.status === 'saving' || view.status === 'loading' ? (
        <>
          <PendingIcon className="size-3.5" />
          {view.status === 'loading' ? 'Reading settings…' : 'Saving…'}
        </>
      ) : view.status === 'read-error' ? (
        <>
          <ExclamationMarkCircleIcon className="size-3.5 shrink-0 text-destructive" />
          <span>{view.error ?? 'Settings could not be read.'}</span>
          <Button variant="outline" size="xs" onClick={onRetry}>
            Retry reading settings
          </Button>
        </>
      ) : view.status === 'error' ? (
        <>
          <ExclamationMarkCircleIcon className="size-3.5 shrink-0 text-destructive" />
          <span>{settingsSaveFailure(view.error)}</span>
          <Button variant="outline" size="xs" onClick={onRetry}>
            Retry save
          </Button>
        </>
      ) : (
        'All changes saved'
      )}
    </div>
  )
}
