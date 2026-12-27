import { canManageSessions } from '@/remote-source/peer'
import { RemoteSessionContext } from '@/components/remote/session-context'
import { useContext, useId, useState, type ReactNode } from 'react'
import {
  ArrowCurvedRightIcon,
  ChevronDownMdIcon,
  ClockIcon,
  FileDocumentIcon,
  FollowupIcon,
  ImageSquareIcon,
  PencilIcon,
  PlaySmIcon,
  StopCircleIcon,
  TrashIcon
} from '@/components/ui/icons'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { ActivityMark } from '@/components/ui/activity-mark'
import { PendingIcon } from '@/components/ui/pending-icon'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { cn } from '@/lib/class-names'
import { SkillPills } from './skill-pills'
import { SessionReferences } from './session-reference'
import { splitSessionReferences } from '@/lib/session-reference-text'
import type { AttachmentView, QueuedMessageView } from './composer-view'

export type HeldQueue = { reason?: string; onStopTasksAndSend: () => void; busy?: boolean }

export type PausedQueue = {
  limited?: boolean
  reason?: string
  onResume: () => void
  resumeDisabled?: boolean
  /** Resume was accepted and the queue has not moved yet. */
  resuming?: boolean
  /** Resume was tried just now and the queue paused again: the reason is the new pause's. */
  pausedAgain?: boolean
}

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
  paused?: PausedQueue
  /**
   * Collapsed, the frame shows the count and the next message only. Given with
   * `onCollapsedChange`, the choice is the caller's (it outlives the tray); otherwise the tray keeps it.
   */
  collapsed?: boolean
  onCollapsedChange?: (collapsed: boolean) => void
}

function messageText(message: QueuedMessageView) {
  const { text, ids } = splitSessionReferences(message.text)
  if (ids.length) return text || 'Session reference'
  if (text) return text
  if (message.skills?.length) return message.skills.map((skill) => `/${skill.label}`).join(' ')
  return message.attachments?.length ? 'Attachments' : ''
}

/**
 * Messages waiting for the running Turn to end, as a tray on top of the composer (GEN-294). It
 * shares the composer's glass, is inset by its corner and sits on it with no gap, so it is the
 * dock's last item; under the task tray it continues that tray. A header names the queue with its
 * count and folds it; each message is its own well, with up to two lines of text, its images as
 * thumbnails and its captured choices on a quiet line.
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
  held,
  collapsed: controlledCollapsed,
  onCollapsedChange
}: QueuedMessagesProps) {
  const remote = useContext(RemoteSessionContext)
  const hostOnly = remote && !canManageSessions(remote.peer)
  const resumeOnHost = hostOnly || (remote && messages.some((item) => item.deleteUnavailable))
  const listId = useId()
  const [ownCollapsed, setOwnCollapsed] = useState(false)
  const collapsed = onCollapsedChange ? !!controlledCollapsed : ownCollapsed
  const setCollapsed = onCollapsedChange ?? setOwnCollapsed
  if (messages.length === 0) return null
  const queueLabel = held && !paused ? 'held' : 'queued'
  const next = messages[0]!
  return (
    <section
      data-slot="queued-messages"
      data-collapsed={collapsed || undefined}
      aria-label={`${messages.length} ${queueLabel} message${messages.length === 1 ? '' : 's'}`}
      className="bg-inset pb-2 text-xs text-chat-foreground data-collapsed:pb-0"
    >
      {paused ? (
        <div role="status" className="flex h-control-sm min-w-0 items-center gap-2 pr-1 pl-3">
          <ActivityMark state="paused" />
          <span className="shrink-0 text-chat-foreground-strong">Queue paused</span>
          <span className="min-w-0 flex-1 truncate text-chat-foreground-faint">
            {resumeOnHost
              ? (paused.reason ?? 'Resume the queue on the host computer.')
              : paused.resumeDisabled
                ? 'Resume after current work ends.'
                : paused.pausedAgain
                  ? `Tried to resume just now. ${paused.reason ?? 'It paused again.'}`
                  : paused.limited
                    ? 'Resume queue starts with the first queued message.'
                    : (paused.reason ?? 'Resume queued work when ready.')}
          </span>
          {!resumeOnHost && (
            <Button
              size="xs"
              variant="ghost"
              onClick={paused.onResume}
              disabled={paused.resumeDisabled || paused.resuming}
              aria-busy={paused.resuming || undefined}
            >
              {paused.resuming ? <PendingIcon /> : <PlaySmIcon />}
              {paused.limited ? 'Resume queue' : 'Resume'}
            </Button>
          )}
        </div>
      ) : held ? (
        <div role="status" className="flex h-control-sm min-w-0 items-center gap-2 pr-1 pl-3">
          <ClockIcon aria-hidden="true" className="size-3.5 shrink-0 text-chat-foreground-faint" />
          <span className="shrink-0 text-chat-foreground-strong">Waiting for background tasks</span>
          <span className="min-w-0 flex-1 truncate text-chat-foreground-faint">
            {held.reason ?? 'Sends when they end.'}
          </span>
          {!remote && (
            <Button size="xs" variant="ghost" onClick={held.onStopTasksAndSend} disabled={held.busy}>
              {held.busy ? <PendingIcon /> : <StopCircleIcon />}
              Stop tasks and send
            </Button>
          )}
        </div>
      ) : null}
      <div data-slot="queue-header" className="flex h-control-md min-w-0 items-center gap-2 pr-2 pl-4">
        <FollowupIcon aria-hidden="true" className="size-3.5 shrink-0 text-chat-foreground-faint" />
        <span className="shrink-0 text-chat-foreground-strong">Queued</span>
        <span className="shrink-0 text-chat-foreground-faint tabular-nums">{messages.length}</span>
        <span className="min-w-0 flex-1 truncate text-chat-foreground">
          {collapsed ? `Next: ${messageText(next)}` : null}
        </span>
        <IconButton
          size="xs"
          side="top"
          label={collapsed ? 'Show queued messages' : 'Hide queued messages'}
          aria-expanded={!collapsed}
          aria-controls={listId}
          onClick={() => setCollapsed(!collapsed)}
        >
          <ChevronDownMdIcon
            className={cn('transition-transform motion-reduce:transition-none', !collapsed && 'rotate-180')}
          />
        </IconButton>
      </div>
      <ul id={listId} hidden={collapsed} className="flex max-h-72 flex-col gap-1 overflow-y-auto px-2">
        {messages.map((message, index) => {
          const isEditing = !hostOnly && editing?.id === message.id
          // A message that is only Skills shows its pills in the text's place, naming each once.
          const onlySkills = !message.text && !!message.skills?.length
          return (
            <li
              key={message.id}
              aria-label={`Queued message ${index + 1} of ${messages.length}`}
              aria-current={isEditing || undefined}
              data-editing={isEditing || undefined}
              className="flex min-w-0 flex-col gap-1 rounded-md bg-card py-1.5 pr-1 pl-3"
            >
              {message.sender}
              <SessionReferences ids={splitSessionReferences(message.text).ids} />
              <div className="flex min-w-0 items-start gap-2">
                {onlySkills ? (
                  <SkillPills skills={message.skills!} className="min-w-0 flex-1 px-0 pt-0.5" />
                ) : (
                  <p className="line-clamp-2 min-w-0 flex-1 py-0.5 text-sm break-words text-chat-foreground-strong">
                    {messageText(message)}
                  </p>
                )}
                {!hostOnly && (
                  <div className="flex shrink-0 items-center gap-0.5">
                    {isEditing ? (
                      <>
                        <span className="px-1 text-chat-foreground-strong">Editing in the composer</span>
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
                          <IconButton
                            size="xs"
                            side="top"
                            label="Edit in the composer"
                            onClick={() => onEdit(message.id)}
                          >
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
                          <IconButton
                            size="xs"
                            side="top"
                            label="Delete queued message"
                            onClick={() => onDelete(message.id)}
                          >
                            <TrashIcon />
                          </IconButton>
                        )}
                      </>
                    )}
                  </div>
                )}
              </div>
              {message.skills?.length && !onlySkills ? (
                <SkillPills skills={message.skills} className="px-0 pt-0" />
              ) : null}
              {message.attachments?.length ? (
                <QueuedAttachments
                  attachments={message.attachments}
                  onInspect={onInspectAttachment ? (id) => onInspectAttachment(message.id, id) : undefined}
                />
              ) : null}
              {message.settingsLabel || message.caption || message.note ? (
                <p className="flex min-w-0 gap-2 pr-2 text-chat-foreground-faint">
                  {message.settingsLabel ? (
                    <span className="max-w-full shrink-0 truncate">{message.settingsLabel}</span>
                  ) : null}
                  {message.caption ? (
                    <span className="min-w-0 truncate text-destructive">{message.caption}</span>
                  ) : message.note ? (
                    <span className="min-w-0 truncate" title={message.note}>
                      {message.note}
                    </span>
                  ) : null}
                </p>
              ) : null}
            </li>
          )
        })}
      </ul>
    </section>
  )
}

/** A queued message's attachments: images as small thumbnails, other files by name. */
function QueuedAttachments({
  attachments,
  onInspect
}: {
  attachments: AttachmentView[]
  onInspect?: (id: string) => void
}) {
  return (
    <ul className="flex flex-wrap items-center gap-1" aria-label="Attachments">
      {attachments.map((attachment) => {
        const mark =
          attachment.kind === 'image' ? (
            <span className="flex size-8 items-center justify-center overflow-hidden rounded-xs bg-accent text-chat-foreground-faint relative after:pointer-events-none after:absolute after:inset-0 after:bg-accent after:opacity-0 after:transition-opacity group-hover/attachment:after:opacity-100">
              {attachment.previewUrl ? (
                <img src={attachment.previewUrl} alt={attachment.name} className="size-full object-cover" />
              ) : (
                <ImageSquareIcon aria-label={attachment.name} className="size-4" />
              )}
            </span>
          ) : (
            <span className="flex h-control-2xs max-w-48 items-center gap-1 rounded-xs bg-accent px-1.5 text-chat-foreground relative after:pointer-events-none after:absolute after:inset-0 after:bg-accent after:opacity-0 after:transition-opacity group-hover/attachment:after:opacity-100">
              <FileDocumentIcon aria-hidden="true" className="size-3.5 shrink-0" />
              <span className="truncate">{attachment.name}</span>
            </span>
          )
        return (
          <li key={attachment.id} title={attachment.name} className="flex">
            {onInspect ? (
              // ui-check-ignore raw-button: the thumbnail itself is the control; no control height fits a tile
              <button
                type="button"
                aria-label={`Inspect ${attachment.name}`}
                onClick={() => onInspect(attachment.id)}
                className="group/attachment rounded-xs focus-ring"
              >
                {mark}
              </button>
            ) : (
              mark
            )}
          </li>
        )
      })}
    </ul>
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
