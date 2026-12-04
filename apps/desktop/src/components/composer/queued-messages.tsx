import {
  ArrowCurvedRightIcon,
  ClockIcon,
  FollowupIcon,
  PauseSmIcon,
  PencilIcon,
  PlaySmIcon,
  StopCircleIcon,
  TrashIcon
} from '@/components/ui/icons'
import type { ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { Spinner } from '@/components/ui/spinner'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { AttachmentChips } from './attachment-chips'
import type { QueuedMessageView } from './composer-view'

export function heldQueueRestartReason(providerName: string) {
  return `${providerName} needs a restart.`
}

export type HeldQueue = { reason?: string; onStopTasksAndSend: () => void; busy?: boolean }

type QueuedMessagesProps = {
  messages: QueuedMessageView[]
  /** Steering needs the provider's capability; without it a queued message only waits. */
  canSteer: boolean
  onSteer: (id: string) => void
  onDelete: (id: string) => void
  /** Loads the message into the composer to edit it; absent where queued messages cannot be edited. */
  onEdit?: (id: string) => void
  /** The message being edited in the composer, and how to stop. */
  editing?: { id: string; onCancel: () => void }
  onInspectAttachment?: (messageId: string, attachmentId: string) => void
  /** The queue holds its messages until Resume; `reason` says why it stopped. */
  held?: HeldQueue
  paused?: { reason?: string; onResume: () => void; resumeDisabled?: boolean }
}

/**
 * Messages waiting for the running Turn to end, as a thin tray on top of the pill composer. Like
 * the task tray it shares the composer's surface, is inset by the pill's corner and sits on the
 * pill with no gap, so it is the dock's last item. Under the task tray it continues that tray.
 */
export function QueuedMessages({
  messages,
  canSteer,
  onSteer,
  onDelete,
  onEdit,
  editing,
  onInspectAttachment,
  paused,
  held
}: QueuedMessagesProps) {
  if (messages.length === 0) return null
  const queueLabel = held && !paused ? 'held' : 'queued'
  return (
    <section
      data-slot="queued-messages"
      aria-label={`${messages.length} ${queueLabel} message${messages.length === 1 ? '' : 's'}`}
      className="mx-composer-tray -mb-2 rounded-t-lg rounded-b-none border-b-0 surface-glass pb-1 text-xs text-chat-foreground [[data-slot=docked-task-list]+&]:rounded-t-none"
    >
      {paused ? (
        <div role="status" className="flex h-control-sm min-w-0 items-center gap-2 pr-1 pl-3">
          <PauseSmIcon className="size-3.5 shrink-0 text-chat-foreground-faint" />
          <span className="shrink-0 text-chat-foreground-strong">Queue paused</span>
          <span className="min-w-0 flex-1 truncate text-chat-foreground-faint">
            {paused.resumeDisabled
              ? 'Resume after current work ends.'
              : (paused.reason ?? 'Resume queued work when ready.')}
          </span>
          <Button size="xs" variant="ghost" onClick={paused.onResume} disabled={paused.resumeDisabled}>
            <PlaySmIcon />
            Resume
          </Button>
        </div>
      ) : held ? (
        <div role="status" className="flex h-control-sm min-w-0 items-center gap-2 pr-1 pl-3">
          <ClockIcon aria-hidden="true" className="size-3.5 shrink-0 text-chat-foreground-faint" />
          <span className="shrink-0 text-chat-foreground-strong">Waiting for background tasks</span>
          <span className="min-w-0 flex-1 truncate text-chat-foreground-faint">
            {held.reason ?? 'Sends when they end.'}
          </span>
          <Button size="xs" variant="ghost" onClick={held.onStopTasksAndSend} disabled={held.busy}>
            {held.busy ? <Spinner /> : <StopCircleIcon />}
            Stop tasks and send
          </Button>
        </div>
      ) : null}
      <ul className="flex max-h-32 flex-col overflow-y-auto">
        {messages.map((message) => (
          <li key={message.id} className="flex min-w-0 flex-col">
            <div className="flex h-control-sm min-w-0 items-center gap-2 pr-1 pl-3">
              <FollowupIcon className="size-3.5 shrink-0 text-chat-foreground-faint" />
              <span className="min-w-0 flex-1 truncate text-chat-foreground-strong">
                {message.text || (message.attachments?.length ? 'Attachments' : '')}
              </span>
              {message.caption ? (
                <span className="max-w-1/2 shrink-0 truncate text-destructive">{message.caption}</span>
              ) : message.settingsLabel ? (
                <span className="max-w-2/5 shrink-0 truncate text-chat-foreground-faint">{message.settingsLabel}</span>
              ) : null}
              {editing?.id === message.id ? (
                <>
                  <span className="shrink-0 text-chat-foreground-strong">Editing in the composer</span>
                  <Button
                    variant="ghost"
                    size="xs"
                    aria-label="Cancel editing the queued message"
                    onClick={editing.onCancel}
                  >
                    Cancel
                  </Button>
                </>
              ) : (
                <>
                  {canSteer && message.canSteer !== false ? (
                    <Unavailable reason={message.steerUnavailable} name="Steer">
                      <Button
                        variant="ghost"
                        size="xs"
                        disabled={!!message.steerUnavailable}
                        onClick={() => onSteer(message.id)}
                      >
                        <ArrowCurvedRightIcon />
                        Steer
                      </Button>
                    </Unavailable>
                  ) : null}
                  {onEdit && message.canEdit !== false ? (
                    <IconButton size="xs" side="top" label="Edit in the composer" onClick={() => onEdit(message.id)}>
                      <PencilIcon />
                    </IconButton>
                  ) : null}
                  {message.deleteUnavailable ? (
                    <Unavailable reason={message.deleteUnavailable} name="Delete queued message">
                      <Button variant="ghost" size="icon-xs" aria-label="Delete queued message" disabled>
                        <TrashIcon />
                      </Button>
                    </Unavailable>
                  ) : (
                    <IconButton size="xs" side="top" label="Delete queued message" onClick={() => onDelete(message.id)}>
                      <TrashIcon />
                    </IconButton>
                  )}
                </>
              )}
            </div>
            {message.note ? <p className="truncate pr-3 pb-1 pl-8 text-chat-foreground-faint">{message.note}</p> : null}
            {message.attachments?.length ? (
              <div className="pl-8">
                <AttachmentChips
                  attachments={message.attachments}
                  onInspect={onInspectAttachment ? (id) => onInspectAttachment(message.id, id) : undefined}
                />
              </div>
            ) : null}
          </li>
        ))}
      </ul>
    </section>
  )
}

/**
 * A control that cannot act says why: the reason is its tooltip, and the wrapper keeps the
 * tooltip and a keyboard stop on the disabled button. Without a reason the control shows as is.
 */
function Unavailable({ reason, name, children }: { reason?: string; name: string; children: ReactNode }) {
  if (!reason) return children
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span className="inline-flex rounded-md focus-ring" tabIndex={0} aria-label={`${name}: ${reason}`}>
          {children}
        </span>
      </TooltipTrigger>
      <TooltipContent side="top">{reason}</TooltipContent>
    </Tooltip>
  )
}
