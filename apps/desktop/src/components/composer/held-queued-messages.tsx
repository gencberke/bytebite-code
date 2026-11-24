// Pending GEN-250 design (not approved): a queued message held because background tasks run and
// the message needs a new provider process (docs/specs/provider-runtime-lifetime.md, runtime
// replacement). Drawn beside the approved `QueuedMessages`, whose paused header and entry rows it
// repeats; adopted, it becomes a `held` state of that tray. There is no strip of its own.
import { CircleStop, Hourglass, ListEnd, Trash2 } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import type { QueuedMessageView } from './composer-view'

type HeldQueuedMessagesProps = {
  messages: QueuedMessageView[]
  /** Why the queue holds: "Claude Code needs a restart." */
  reason: string
  onStopTasksAndSend: () => void
  onDelete: (id: string) => void
}

/**
 * The queue tray with its hold, in the paused tray's words and shape: a first row says the
 * messages wait for background tasks and why, with "Stop tasks and send" at its end; the entries
 * follow as in the queue tray. The messages send by themselves when the tasks end.
 */
export function HeldQueuedMessages({ messages, reason, onStopTasksAndSend, onDelete }: HeldQueuedMessagesProps) {
  if (messages.length === 0) return null
  return (
    <section
      data-slot="queued-messages"
      aria-label={messages.length === 1 ? '1 held message' : `${messages.length} held messages`}
      className="mx-composer-tray -mb-2 rounded-t-lg rounded-b-none border-b-0 surface-glass pb-1 text-xs text-chat-foreground [[data-slot=docked-task-list]+&]:rounded-t-none"
    >
      <div role="status" className="flex h-control-sm min-w-0 items-center gap-2 pr-1 pl-3">
        <Hourglass aria-hidden="true" className="size-3.5 shrink-0 text-chat-foreground-faint" />
        <span className="shrink-0 text-chat-foreground-strong">Waiting for background tasks</span>
        <span className="min-w-0 flex-1 truncate text-chat-foreground-faint">{reason}</span>
        <Button size="xs" variant="ghost" onClick={onStopTasksAndSend}>
          <CircleStop />
          Stop tasks and send
        </Button>
      </div>
      <ul className="flex max-h-32 flex-col overflow-y-auto">
        {messages.map((message) => (
          <li key={message.id} className="flex h-control-sm min-w-0 items-center gap-2 pr-1 pl-3">
            <ListEnd aria-hidden="true" className="size-3.5 shrink-0 text-chat-foreground-faint" />
            <span className="min-w-0 flex-1 truncate text-chat-foreground-strong">{message.text}</span>
            {message.settingsLabel ? (
              <span className="max-w-2/5 shrink-0 truncate text-chat-foreground-faint">{message.settingsLabel}</span>
            ) : null}
            <IconButton size="xs" side="top" label="Delete queued message" onClick={() => onDelete(message.id)}>
              <Trash2 />
            </IconButton>
          </li>
        ))}
      </ul>
    </section>
  )
}
