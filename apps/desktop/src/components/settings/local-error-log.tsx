import { ExclamationMarkCircleIcon, FileDocumentIcon } from '@/components/ui/icons'
import { Button } from '@/components/ui/button'
import { PendingIcon } from '@/components/ui/pending-icon'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger
} from '@/components/ui/dialog'
import { SettingsGroup, SettingsRow } from './settings-rows'
import type { ErrorLogView } from './application-settings-view'

export function LocalErrorLog({
  view,
  onOpen,
  onClose,
  onRetry
}: {
  view: ErrorLogView
  onOpen(): void
  onClose(): void
  onRetry(): void
}) {
  return (
    <Dialog open={view.status !== 'closed'} onOpenChange={(open) => (open ? onOpen() : onClose())}>
      <SettingsGroup title="Diagnostics">
        <SettingsRow label="Local error log" description="Inspect application errors stored on this computer.">
          <DialogTrigger asChild>
            <Button variant="outline" size="sm">
              <FileDocumentIcon />
              Open log
            </Button>
          </DialogTrigger>
        </SettingsRow>
      </SettingsGroup>
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>Local error log</DialogTitle>
          {view.path ? (
            <DialogDescription className="break-all font-mono text-xs">{view.path}</DialogDescription>
          ) : (
            <DialogDescription className="sr-only">Application errors stored on this computer.</DialogDescription>
          )}
        </DialogHeader>
        {view.status === 'loading' ? (
          <p role="status" className="flex items-center gap-2 text-row text-muted-foreground">
            <PendingIcon />
            Reading log…
          </p>
        ) : view.status === 'error' ? (
          <div role="alert" className="space-y-3">
            <p className="text-row text-destructive">{view.error}</p>
            <Button variant="outline" onClick={onRetry}>
              Retry reading log
            </Button>
          </div>
        ) : (
          <>
            {view.warning ? (
              <p role="status" className="flex items-start gap-2 text-row text-status-warning-text">
                <ExclamationMarkCircleIcon className="size-3.5 shrink-0" />
                {view.warning}
              </p>
            ) : null}
            <pre
              tabIndex={0}
              aria-label="Error log contents"
              className="surface-inset focus-ring max-h-80 overflow-auto p-3 font-mono text-xs whitespace-pre-wrap"
            >
              {view.content || (view.warning ? 'No readable errors.' : 'No errors recorded.')}
            </pre>
          </>
        )}
      </DialogContent>
    </Dialog>
  )
}
