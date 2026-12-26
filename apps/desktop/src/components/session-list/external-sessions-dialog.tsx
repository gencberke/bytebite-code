import { useEffect, useId, useRef, type ReactElement } from 'react'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger
} from '@/components/ui/dialog'
import { ChatIcon, FolderIcon, InfoIcon, WarningIcon } from '@/components/ui/icons'
import type { ExternalConversation, ExternalSessionsPreviewStep, ExternalSessionsView } from './external-sessions-view'
import { ProviderMark } from './provider-mark'

/** The gallery supplies sample selections. The connected dialog imports one reviewed source at a time. */
export function ExternalSessionsDialog({
  view,
  open,
  trigger,
  step,
  selection,
  onOpenChange,
  onSelectionChange,
  onStepChange,
  live
}: {
  view: ExternalSessionsView
  live?: { busy: boolean; scanning: boolean; sources: string; refresh(): void; notice?: string; error?: string }
  open: boolean
  trigger: ReactElement
  step: ExternalSessionsPreviewStep
  selection: readonly string[]
  onOpenChange(open: boolean): void
  onSelectionChange(selection: string[]): void
  onStepChange(step: ExternalSessionsPreviewStep): void
}) {
  const dialog = useRef<HTMLDivElement>(null)
  const listHeadingId = useId()
  const history = view.history
  const conversations = history.kind === 'recent' ? history.conversations : []
  const selected = conversations.filter((item) => item.availability === 'available' && selection.includes(item.id))
  const available = conversations.some((item) => item.availability === 'available')
  const reviewing = step === 'review'
  const confirming = step === 'confirm'
  const skippedCount = history.kind === 'recent' ? (history.skippedCount ?? 0) : 0
  const updateSelection = (id: string, checked: boolean) => {
    const remainingIds = selected.filter((item) => item.id !== id).map((item) => item.id)
    if (live) return onSelectionChange(checked ? [id] : [])
    onSelectionChange(checked ? [...remainingIds, id] : remainingIds)
  }

  useEffect(() => {
    if (open) dialog.current?.focus()
  }, [open, step])

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogTrigger asChild>{trigger}</DialogTrigger>
      <DialogContent
        ref={dialog}
        showCloseButton={false}
        className="flex max-h-[calc(100dvh-2rem)] flex-col overflow-y-auto"
        onOpenAutoFocus={(event) => {
          event.preventDefault()
          dialog.current?.focus()
        }}
      >
        <DialogHeader className="shrink-0">
          <DialogTitle>
            {reviewing
              ? 'Import external sessions'
              : confirming
                ? live
                  ? 'Review import'
                  : 'Review sample selection'
                : 'Sample selection confirmed'}
          </DialogTitle>
          <DialogDescription>
            {reviewing
              ? live
                ? 'Choose one conversation from the last 30 days in this project.'
                : 'Choose conversations from local history to add to this project.'
              : confirming
                ? live
                  ? 'Check the conversation and destination before importing.'
                  : 'Confirm which conversations this sample would import.'
                : 'This preview recorded your selection. Your project and local history were untouched.'}
          </DialogDescription>
          {reviewing && live?.notice && (
            <p role="status" className="max-h-24 overflow-y-auto text-xs wrap-anywhere text-muted-foreground">
              {live.notice}
            </p>
          )}
          {confirming && live?.error && (
            <p role="alert" className="text-xs text-chat-warning">
              {live.error}
            </p>
          )}
          {!live && reviewing && <p className="text-xs text-muted-foreground">Design preview · Sample data only</p>}
        </DialogHeader>

        <div className="grid min-h-0 grid-cols-1 gap-4 overflow-y-auto">
          <dl className="surface-inset grid min-w-0 grid-cols-1 gap-3 p-3 text-row sm:grid-cols-2">
            <div className="min-w-0 space-y-1">
              <dt className="text-xs text-muted-foreground">Destination project</dt>
              <dd className="flex items-start gap-2 font-medium">
                <FolderIcon aria-hidden="true" className="size-4 shrink-0 text-muted-foreground" />
                <span className="min-w-0 wrap-anywhere">{view.project}</span>
              </dd>
            </div>
            <div className="min-w-0 space-y-1">
              <dt className="text-xs text-muted-foreground">
                {live && reviewing ? 'Local profiles' : 'Source profile'}
              </dt>
              <dd className="flex items-start gap-2 font-medium">
                {live ? (
                  <span className="min-w-0 wrap-anywhere">{reviewing ? live.sources : selected[0]?.source}</span>
                ) : (
                  <>
                    <span aria-hidden="true" className="mt-0.5 text-muted-foreground">
                      <ProviderMark provider={view.provider} />
                    </span>
                    <span className="min-w-0 wrap-anywhere">
                      {view.provider.name} · {view.profile}
                    </span>
                  </>
                )}
              </dd>
            </div>
          </dl>

          {reviewing && history.kind === 'loading' ? (
            <p role="status" className="text-row">
              Reading local history…
            </p>
          ) : reviewing && (history.kind === 'empty' || history.kind === 'unavailable') ? (
            <div className="surface-inset flex items-start gap-3 p-3">
              {history.kind === 'empty' ? (
                <ChatIcon aria-hidden="true" className="size-4 shrink-0 text-muted-foreground" />
              ) : (
                <WarningIcon aria-hidden="true" className="size-4 shrink-0 text-chat-warning" />
              )}
              <div className="min-w-0 space-y-1">
                <p className="text-row font-medium">
                  {history.kind === 'empty'
                    ? live
                      ? 'No conversations available to import'
                      : 'No recent conversations'
                    : 'Local history unavailable'}
                </p>
                <p className="text-xs text-muted-foreground">
                  {history.kind === 'empty'
                    ? live
                      ? 'Check that you selected the project folder where the conversation started. You can add profiles in Settings.'
                      : 'This profile has no matching conversations for this project in the last 30 days.'
                    : history.reason}
                </p>
              </div>
            </div>
          ) : (
            <section aria-labelledby={listHeadingId} className="min-w-0 space-y-2">
              <div className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
                <h2 id={listHeadingId} className="text-label">
                  {reviewing ? 'Recent conversations' : 'Selected conversations'}
                </h2>
                {reviewing && <span className="text-xs text-muted-foreground">Last 30 days</span>}
              </div>
              <ul className="surface-inset flex flex-col gap-1 p-1">
                {(reviewing ? conversations : selected).map((conversation) => (
                  <ConversationRow
                    key={conversation.id}
                    conversation={conversation}
                    onCheckedChange={
                      reviewing && conversation.availability === 'available'
                        ? (checked) => updateSelection(conversation.id, checked)
                        : undefined
                    }
                    checked={selection.includes(conversation.id)}
                  />
                ))}
              </ul>
              {reviewing && skippedCount > 0 && (
                <p className="px-1 text-xs text-muted-foreground">
                  {skippedCount} more {skippedCount === 1 ? 'conversation was' : 'conversations were'} skipped because
                  the history couldn’t be read or used.
                </p>
              )}
            </section>
          )}

          {step !== 'confirmed' && (available || confirming) && (
            <div className="flex items-start gap-2 text-xs text-muted-foreground">
              <InfoIcon aria-hidden="true" className="size-4 shrink-0" />
              <div className="space-y-1">
                {(reviewing ? conversations : selected).some((item) => item.omittedCount) && (
                  <p>Long conversations keep the first request and the latest 199 messages.</p>
                )}
                <p>Import reads local history without changing it or running the provider.</p>
                {live ? (
                  !selected.length ? null : selected.some((item) => item.readOnly) ? (
                    <p>This copy is read-only. Continue in the original client.</p>
                  ) : (
                    <p>
                      Close the original client before continuing a session here. Both clients use the same history.
                    </p>
                  )
                ) : (
                  <p>
                    A later Send continues the original conversation. Leave it idle in its original client before
                    sending.
                  </p>
                )}
              </div>
            </div>
          )}
        </div>
        <div className="flex shrink-0 flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
          {available && reviewing ? (
            <p role="status" className="text-xs text-muted-foreground">
              {selected.length ? `${selected.length} selected` : 'Select a conversation to continue.'}
            </p>
          ) : (
            <span />
          )}
          <DialogFooter className="flex-row flex-wrap justify-end">
            {reviewing ? (
              <>
                {live && (
                  <Button variant="ghost" disabled={live.scanning} onClick={live.refresh}>
                    Refresh
                  </Button>
                )}
                <Button variant="ghost" onClick={() => onOpenChange(false)}>
                  {available ? 'Cancel' : 'Close'}
                </Button>
                {available && (
                  <Button disabled={!selected.length} onClick={() => onStepChange('confirm')}>
                    Preview import
                  </Button>
                )}
              </>
            ) : confirming ? (
              <>
                <Button
                  variant="ghost"
                  disabled={live?.busy}
                  onClick={() => (live?.error ? live.refresh() : onStepChange('review'))}
                >
                  {live?.error ? 'Refresh history' : 'Back'}
                </Button>
                <Button
                  disabled={live?.busy || !!live?.error || !selected.length || selected.length !== selection.length}
                  onClick={() => onStepChange('confirmed')}
                >
                  {live ? (live.busy ? 'Importing…' : 'Import session') : 'Confirm sample'}
                </Button>
              </>
            ) : (
              <Button onClick={() => onOpenChange(false)}>Done</Button>
            )}
          </DialogFooter>
        </div>
      </DialogContent>
    </Dialog>
  )
}

function ConversationRow({
  conversation,
  checked,
  onCheckedChange
}: {
  conversation: ExternalConversation
  checked: boolean
  onCheckedChange?: (checked: boolean) => void
}) {
  const titleId = useId()
  const detailsId = useId()
  const details = (
    <span className="flex min-w-0 flex-col gap-1">
      <span id={titleId} className="font-medium wrap-anywhere">
        {conversation.title}
      </span>
      <span id={detailsId} className="flex flex-wrap gap-x-2 gap-y-1 text-xs text-muted-foreground">
        <span>
          {conversation.source && <>{conversation.source} · </>}
          {conversation.readOnly ? 'Read-only · ' : null}
          {conversation.age} ·{' '}
          {conversation.omittedCount ? `${conversation.messageCount - conversation.omittedCount} of ` : ''}
          {conversation.messageCount} {conversation.messageCount === 1 ? 'message' : 'messages'}
        </span>
      </span>
      {conversation.availability === 'duplicate' && (
        <span className="text-xs text-muted-foreground">Already imported</span>
      )}
      {conversation.availability === 'changed' && (
        <span className="text-xs text-chat-warning">Skipped · History changed</span>
      )}
    </span>
  )

  return (
    <li className="text-row">
      {onCheckedChange ? (
        <label className="flex cursor-pointer items-start gap-3 rounded-md px-3 py-2 hover:bg-accent has-data-[state=checked]:bg-accent">
          <Checkbox
            className="mt-0.5 border-muted-foreground"
            checked={checked}
            aria-labelledby={titleId}
            aria-describedby={detailsId}
            onCheckedChange={(value) => onCheckedChange(value === true)}
          />
          {details}
        </label>
      ) : (
        <div className="flex items-start gap-3 px-3 py-2">
          <ChatIcon aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
          {details}
        </div>
      )}
    </li>
  )
}
