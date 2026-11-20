import { CornerDownRight, ListEnd, Trash2 } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { AttachmentChips } from './attachment-chips'
import type { QueuedMessageView } from './composer-view'

type QueuedMessagesProps = {
  messages: QueuedMessageView[]
  /** Steering needs the provider's capability; without it a queued message only waits. */
  canSteer: boolean
  onSteer: (id: string) => void
  onDelete: (id: string) => void
  onInspectAttachment?: (messageId: string, attachmentId: string) => void
}

/** Messages waiting for the running turn to end, docked above the composer. */
export function QueuedMessages({ messages, canSteer, onSteer, onDelete, onInspectAttachment }: QueuedMessagesProps) {
  if (messages.length === 0) return null
  return (
    <section data-slot="queued-messages" aria-label="Queued messages" className="surface-card text-xs">
      <header className="px-3 pt-2 pb-1 text-muted-foreground">Queued · {messages.length}</header>
      <ul className="flex max-h-40 flex-col overflow-y-auto pb-1">
        {messages.map((message) => (
          <li key={message.id} className="flex items-center gap-2 px-3 py-1.5">
            <ListEnd className="size-3.5 shrink-0 text-muted-foreground" />
            <div className="flex min-w-0 flex-1 flex-col">
              {message.text ? <span className="truncate text-sm">{message.text}</span> : null}
              {message.attachments?.length ? (
                <AttachmentChips
                  attachments={message.attachments}
                  onInspect={onInspectAttachment ? (id) => onInspectAttachment(message.id, id) : undefined}
                />
              ) : null}
              {message.settingsLabel ? <span className="text-muted-foreground">{message.settingsLabel}</span> : null}
              {message.caption ? <span className="text-destructive">{message.caption}</span> : null}
            </div>
            {canSteer && !message.attachments?.length ? (
              <Button variant="ghost" size="xs" onClick={() => onSteer(message.id)}>
                <CornerDownRight />
                Steer
              </Button>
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
