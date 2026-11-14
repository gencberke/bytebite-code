import { CircleAlert, FileText, LoaderCircle } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Switch } from '@/components/ui/switch'
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogDescription } from '@/components/ui/dialog'
import { SettingsChoice, SettingsGroup, SettingsRow } from './settings-rows'
import type { ApplicationSettingsView, ErrorLogView } from './application-settings-view'

type Props = {
  view: ApplicationSettingsView
  onKeepRunning(value: boolean): void
  onAutoContinue(value: boolean): void
  onTitleModel(id: string): void
  onTitleEffort(effort: string): void
  onEditor(value: ApplicationSettingsView['editor']): void
  onOpenLog?: () => void
}

/** Pending M1 contents in the existing Settings anatomy. */
export function ApplicationSettings({
  view,
  onKeepRunning,
  onAutoContinue,
  onTitleModel,
  onTitleEffort,
  onEditor,
  onOpenLog
}: Props) {
  return (
    <>
      <SettingsGroup title="Sessions">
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
      </SettingsGroup>
      <SettingsGroup
        title="Session titles"
        description="One model generates titles across all Sessions. It does not change the model used for your conversation."
      >
        <div className="flex flex-col gap-3 px-4 py-3">
          <label className="flex flex-col gap-1.5 text-sm">
            Title model
            <select
              aria-label="Title model"
              className="h-8 w-full rounded-md border bg-background px-2 text-xs outline-none focus-visible:ring-2 focus-visible:ring-ring"
              value={view.title.selected}
              onChange={(event) => onTitleModel(event.target.value)}
            >
              {view.title.choices.map((choice) => (
                <option key={choice.id} value={choice.id}>
                  {choice.label}
                </option>
              ))}
            </select>
          </label>
          {view.title.efforts.length ? (
            <label className="flex flex-col gap-1.5 text-sm">
              Reasoning effort
              <select
                aria-label="Title reasoning effort"
                className="h-8 w-full rounded-md border bg-background px-2 text-xs outline-none focus-visible:ring-2 focus-visible:ring-ring"
                value={view.title.effort ?? ''}
                onChange={(event) => onTitleEffort(event.target.value)}
              >
                {view.title.efforts.map((effort) => (
                  <option key={effort} value={effort}>
                    {effort.charAt(0).toUpperCase() + effort.slice(1)}
                  </option>
                ))}
              </select>
            </label>
          ) : null}
          <p className="text-xs text-muted-foreground">
            {view.title.notice ??
              'If this model is unavailable, the first message supplies the title. Manual titles are preserved.'}
          </p>
        </div>
      </SettingsGroup>
      <SettingsGroup title="Editor">
        <SettingsRow label="Open file links in" description="Used for file and line references in a conversation.">
          <SettingsChoice
            label="Preferred editor"
            value={view.editor}
            choices={[
              { value: 'system', label: 'System' },
              { value: 'vscode', label: 'VS Code' },
              { value: 'cursor', label: 'Cursor' }
            ]}
            onValueChange={onEditor}
          />
        </SettingsRow>
      </SettingsGroup>
      {onOpenLog ? (
        <SettingsGroup title="Diagnostics">
          <SettingsRow label="Local error log" description="Inspect application errors stored on this computer.">
            <Button variant="outline" size="sm" onClick={onOpenLog}>
              <FileText />
              Open log
            </Button>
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
      className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground"
    >
      {view.status === 'saving' ? (
        <>
          <LoaderCircle className="size-3.5 motion-safe:animate-spin" />
          Saving…
        </>
      ) : view.status === 'error' ? (
        <>
          <CircleAlert className="size-3.5 text-destructive" />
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

export function ErrorLogDialog({ view, onClose, onRetry }: { view: ErrorLogView; onClose(): void; onRetry(): void }) {
  return (
    <Dialog
      open={view.status !== 'closed'}
      onOpenChange={(open) => {
        if (!open) onClose()
      }}
    >
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle>Local error log</DialogTitle>
          <DialogDescription className="break-all font-mono text-xs">{view.path}</DialogDescription>
        </DialogHeader>
        {view.status === 'loading' ? (
          <p role="status" className="flex items-center gap-2 text-sm text-muted-foreground">
            <LoaderCircle className="size-4 motion-safe:animate-spin" />
            Reading log…
          </p>
        ) : view.status === 'error' ? (
          <div role="alert" className="space-y-3">
            <p className="text-sm text-destructive">{view.error}</p>
            <Button variant="outline" size="sm" onClick={onRetry}>
              Retry reading log
            </Button>
          </div>
        ) : (
          <pre
            aria-label="Error log contents"
            className="max-h-80 overflow-auto rounded-md border bg-editor-surface p-3 font-mono text-xs whitespace-pre-wrap"
          >
            {view.content || 'No errors recorded.'}
          </pre>
        )}
      </DialogContent>
    </Dialog>
  )
}
