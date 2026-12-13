import { Button } from '@/components/ui/button'

/** Separate from message content so Copy, editing and delivery keep the literal input. */
export function MessageSender({ title, onOpen }: { title?: string; onOpen?: () => void }) {
  return (
    <div data-slot="message-sender" className="flex min-w-0 items-center gap-1 text-xs text-chat-foreground-faint">
      From
      {onOpen ? (
        <Button variant="link" size="2xs" className="min-w-0 shrink px-0 text-chat-foreground" onClick={onOpen}>
          <span className="truncate">{title || 'Untitled session'}</span>
        </Button>
      ) : (
        <span>Unavailable session</span>
      )}
    </div>
  )
}
