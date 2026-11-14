import { CornerDownRight, ListEnd, Trash2 } from 'lucide-react'
import { Button } from '@/components/ui/button'
import type { QueuedMessageView } from './composer-view'

type QueuedMessagesProps = {
  messages: QueuedMessageView[]
  /** Steering needs the provider's capability; without it a queued message only waits. */
  canSteer: boolean
  onSteer: (id: string) => void
  onDelete: (id: string) => void
}

/** Messages waiting for the running turn to end, docked above the composer. */
export function QueuedMessages({ messages, canSteer, onSteer, onDelete }: QueuedMessagesProps) {
  if (messages.length === 0) return null
  return (
    <section
      data-slot="queued-messages"
      aria-label="Queued messages"
      className="rounded-md border bg-card text-xs text-card-foreground"
    >
      <header className="px-3 pt-2 pb-1 text-muted-foreground">Queued · {messages.length}</header>
      <ul className="max-h-40 divide-y overflow-y-auto">
        {messages.map((message) => (
          <li key={message.id} className="flex items-center gap-2 px-3 py-1.5">
            <ListEnd className="size-3.5 shrink-0 text-muted-foreground" />
            <span className="flex min-w-0 flex-1 flex-col">
              <span className="truncate text-sm">{message.text}</span>
              {message.settingsLabel ? <span className="text-muted-foreground">{message.settingsLabel}</span> : null}
              {message.caption ? <span className="text-destructive">{message.caption}</span> : null}
            </span>
            {canSteer ? (
              <Button variant="ghost" size="xs" onClick={() => onSteer(message.id)}>
                <CornerDownRight />
                Steer
              </Button>
            ) : null}
            <Button
              variant="ghost"
              size="icon-xs"
              aria-label="Delete queued message"
              onClick={() => onDelete(message.id)}
            >
              <Trash2 />
            </Button>
          </li>
        ))}
      </ul>
    </section>
  )
}
