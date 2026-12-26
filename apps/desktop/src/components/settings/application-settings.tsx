import { WhatsNew } from '../status-bar/whats-new'
import { FileLinkRows, type FileLinkTarget } from './file-link-settings'
import { effortLabel } from '@/components/composer/effort-wording'
import { ExclamationMarkCircleIcon } from '@/components/ui/icons'
import { Button } from '@/components/ui/button'
import { PendingIcon } from '@/components/ui/pending-icon'
import { modKeyLabel } from '@/lib/platform-keys'
import { shortcutLabel } from '@/lib/shortcuts'
import { ChoiceRow, SettingsGroup, SettingsNote, SettingsRow, SwitchRow } from './settings-rows'
import { fullAccessCaution, settingsSaveFailure } from './application-settings-wording'
import type { SidebarSettingsValue } from './settings-sections'
import { CompactIdleSessionsRow, type IdleCompactionView } from './compaction-setting'
import type { ApplicationSettingsView, DefaultPermissionView } from './application-settings-view'

const permissionOptions: Record<DefaultPermissionView, string> = {
  provider: "Each provider's default",
  'read-only': 'Read only',
  'approval-required': 'Ask',
  auto: 'Auto',
  'full-access': 'Full access'
}

type ChannelSetting = Pick<
  import('../status-bar/status-bar-view').AppUpdateView,
  'channel' | 'select' | 'phase' | 'saveError' | 'history' | 'version' | 'notes' | 'latest'
>

export function AppUpdateSettings({ appUpdate }: { appUpdate: ChannelSetting }) {
  return (
    <SettingsGroup title="App updates">
      <ChoiceRow
        label="Update channel"
        description="Beta also includes early versions for testing."
        value={appUpdate.channel}
        options={{ stable: 'Stable', beta: 'Beta' }}
        disabled={appUpdate.phase === 'installing' || appUpdate.phase === 'checking'}
        onChange={appUpdate.select}
      />
      <SettingsRow label="Release notes" description={`Installed version ${appUpdate.version}`}>
        <WhatsNew app={appUpdate} label="View changelog" />
      </SettingsRow>
      {appUpdate.saveError && (
        <SettingsNote>
          <span role="alert">Could not save the update channel. Try again.</span>
        </SettingsNote>
      )}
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
  const sidebar = onSidebar ? view.sidebar : undefined
  const editor = onEditor ? view.editor : undefined
  return (
    <>
      {sidebar || editor !== undefined ? (
        <SettingsGroup title="Workspace">
          {sidebar && onSidebar ? (
            <ChoiceRow
              label="Sidebar view"
              description={`Switch with ${shortcutLabel('projects-view')} and ${shortcutLabel('activity-view')}. Right-click the sidebar’s view button to group Activity by attention or day, or both.`}
              value={sidebar.sidebarView}
              options={{ projects: 'Projects', activity: 'Activity' }}
              onChange={(sidebarView) => onSidebar({ sidebarView })}
            />
          ) : null}
          {editor !== undefined && onEditor ? (
            <FileLinkRows
              editor={editor}
              openIn={view.fileLinkTarget ?? 'side-panel'}
              onOpenIn={onFileLinkTarget}
              onEditor={onEditor}
            />
          ) : null}
        </SettingsGroup>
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

/** The Sessions page: what new Sessions start with, how a conversation runs, and what goes on alone. */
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
  const { title, defaultPermission, followUpBehavior, idleCompaction } = view
  const permissions = defaultPermission !== undefined && onDefaultPermission
  const followUps = followUpBehavior !== undefined && onFollowUpBehavior
  const compaction = idleCompaction !== undefined && onIdleCompaction
  return (
    <>
      {permissions ? (
        <SettingsGroup title="New sessions">
          <ChoiceRow
            label="Default permissions"
            description={
              <>
                <span className="block">You can still change them in the composer.</span>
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
            value={defaultPermission}
            options={permissionOptions}
            onChange={onDefaultPermission}
          />
        </SettingsGroup>
      ) : null}
      {followUps || compaction ? (
        <SettingsGroup title="Conversation">
          {followUps ? (
            <ChoiceRow
              label="Messages sent while the agent works"
              description={`Queue for the next turn or steer the current one. ${modKeyLabel}Enter does the other for one message.`}
              value={followUpBehavior}
              options={{ queue: 'Queue', steer: 'Steer' }}
              onChange={onFollowUpBehavior}
            />
          ) : null}
          {compaction ? <CompactIdleSessionsRow value={idleCompaction} onValueChange={onIdleCompaction} /> : null}
        </SettingsGroup>
      ) : null}
      <SettingsGroup title="Unattended work">
        {view.keepRunning !== undefined && onKeepRunning ? (
          <SwitchRow
            label="Keep sessions running when the window closes"
            description="Quitting the application still stops them."
            checked={view.keepRunning}
            onChange={onKeepRunning}
          />
        ) : null}
        <SwitchRow
          label="Continue interrupted turns automatically"
          description="Turning this on starts a 10-second countdown for eligible turns already waiting. After each restart, the countdown starts even in unopened sessions. Open a session to cancel."
          checked={view.autoContinue}
          onChange={onAutoContinue}
        />
        {view.autoResumeLimited !== undefined && onAutoResumeLimited ? (
          <SwitchRow
            label="Resume after usage limits"
            description="For new limits, allow one automatic retry per reset. Turning this off keeps scheduled retries. Cancel them in each session."
            checked={view.autoResumeLimited}
            onChange={onAutoResumeLimited}
          />
        ) : null}
      </SettingsGroup>
      {title && onTitleModel ? (
        <SettingsGroup title="Session titles">
          <ChoiceRow
            label="Title model"
            description="Names sessions. Your conversations keep their own model."
            value={title.selected}
            options={{
              '': 'No title model',
              ...Object.fromEntries(title.choices.map((choice) => [choice.id, choice.label]))
            }}
            unavailable={title.choices.filter((choice) => choice.disabled).map((choice) => choice.id)}
            onChange={onTitleModel}
          />
          {onTitleEffort && title.efforts.length ? (
            <ChoiceRow
              label="Title reasoning effort"
              value={title.effort ?? null}
              options={titleEffortOptions(title.effort, title.efforts)}
              onChange={onTitleEffort}
            />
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

/** The model's efforts, after a saved one it no longer offers. */
function titleEffortOptions(saved: string | null, efforts: string[]): Record<string, string> {
  const listed = Object.fromEntries(efforts.map((effort) => [effort, effortLabel(effort)]))
  return saved && !efforts.includes(saved) ? { [saved]: `${effortLabel(saved)} (unavailable)`, ...listed } : listed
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
