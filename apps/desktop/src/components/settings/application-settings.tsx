import { CircleAlert } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { NativeSelect } from '@/components/ui/native-select'
import { Spinner } from '@/components/ui/spinner'
import { Switch } from '@/components/ui/switch'
import { modKeyLabel } from '@/lib/platform-keys'
import { SettingsChoice, SettingsGroup, SettingsNote, SettingsRow } from './settings-rows'
import type { ApplicationSettingsView } from './application-settings-view'

type Props = {
  view: ApplicationSettingsView
  onKeepRunning?(value: boolean): void
  onAutoContinue(value: boolean): void
  onFollowUpBehavior?(value: NonNullable<ApplicationSettingsView['followUpBehavior']>): void
  onTitleModel?(id: string): void
  onTitleEffort?(effort: string): void
  onEditor?(value: NonNullable<ApplicationSettingsView['editor']>): void
  onDefaultPermissions?(provider: string, runtimeMode: string): void
}

/** Pending M1 contents in the existing Settings anatomy. */
export function ApplicationSettings({
  view,
  onKeepRunning,
  onAutoContinue,
  onFollowUpBehavior,
  onTitleModel,
  onTitleEffort,
  onEditor,
  onDefaultPermissions
}: Props) {
  const { title, editor, defaultPermissions } = view
  return (
    <>
      <SettingsGroup title="Sessions">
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
          description="After a restart, eligible interrupted work continues after a 10-second countdown. You can cancel it."
        >
          <Switch
            aria-label="Continue interrupted turns automatically"
            checked={view.autoContinue}
            onCheckedChange={onAutoContinue}
          />
        </SettingsRow>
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
      {defaultPermissions?.length && onDefaultPermissions ? (
        <SettingsGroup
          title="Default permissions"
          description="New sessions start with these permissions. You can still change them in the composer."
        >
          {defaultPermissions.map((row) => (
            <SettingsRow key={row.provider} label={row.provider}>
              <SettingsChoice
                label={`Default permissions for ${row.provider}`}
                value={row.selected}
                choices={row.choices}
                onValueChange={(runtimeMode) => onDefaultPermissions(row.provider, runtimeMode)}
              />
            </SettingsRow>
          ))}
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
                  <option value={title.effort}>{title.effort} (unavailable)</option>
                ) : null}
                {title.efforts.map((effort) => (
                  <option key={effort} value={effort}>
                    {effort.charAt(0).toUpperCase() + effort.slice(1)}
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
      {editor !== undefined && onEditor ? (
        <SettingsGroup title="Editor">
          <SettingsRow
            label="Open file links in"
            description={
              editor === null
                ? 'The saved editor is unrecognized. Choose an editor.'
                : 'Used for file and line references in a conversation.'
            }
          >
            <SettingsChoice
              label="Preferred editor"
              value={editor ?? undefined}
              choices={[
                { value: 'system', label: 'System' },
                { value: 'vscode', label: 'VS Code' },
                { value: 'cursor', label: 'Cursor' }
              ]}
              onValueChange={onEditor}
            />
          </SettingsRow>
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
      className="flex min-h-control-xs flex-wrap items-center gap-2 px-1 text-xs text-muted-foreground"
    >
      {view.status === 'saving' || view.status === 'loading' ? (
        <>
          <Spinner className="size-3.5" />
          {view.status === 'loading' ? 'Reading settings…' : 'Saving…'}
        </>
      ) : view.status === 'read-error' ? (
        <>
          <CircleAlert className="size-3.5 shrink-0 text-destructive" />
          <span>{view.error ?? 'Settings could not be read.'}</span>
          <Button variant="outline" size="xs" onClick={onRetry}>
            Retry reading settings
          </Button>
        </>
      ) : view.status === 'error' ? (
        <>
          <CircleAlert className="size-3.5 shrink-0 text-destructive" />
          <span>{view.error ?? 'Settings could not be saved.'} Your last saved settings are still in use.</span>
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
