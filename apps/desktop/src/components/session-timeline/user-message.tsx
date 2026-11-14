import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/class-names'
import { ChatMarkdown } from './chat-markdown'
import { CopyButton } from './copy-button'
import type { UserMessageView } from './timeline-view'

/** The user's message: a right-aligned bubble. Long messages fold to a fixed height. */
export function UserMessage({ message, attachments }: { message: UserMessageView; attachments?: ReactNode }) {
  const bodyRef = useRef<HTMLDivElement>(null)
  const [overflows, setOverflows] = useState(false)
  const [unfolded, setUnfolded] = useState(false)

  useLayoutEffect(() => {
    const body = bodyRef.current
    if (body) setOverflows(body.scrollHeight > body.clientHeight + 1)
  }, [message.text])

  const folded = overflows && !unfolded

  return (
    <div data-slot="user-message" className="group/user flex flex-col items-end gap-1">
      {attachments}
      {message.text || !attachments ? (
        <div className="max-w-[80%] rounded-xl border border-chat-user-border bg-chat-user-surface px-3.5 py-2.5 text-sm text-chat-foreground-strong">
          <div
            ref={bodyRef}
            className={cn(
              !unfolded && 'max-h-44 overflow-hidden',
              folded && '[mask-image:linear-gradient(to_bottom,black_70%,transparent)]'
            )}
          >
            <ChatMarkdown text={message.text} />
          </div>
          {overflows && (
            <Button
              variant="ghost"
              size="xs"
              onClick={() => setUnfolded((value) => !value)}
              className="mt-1 -ml-2 text-chat-foreground-faint"
            >
              {unfolded ? 'Show less' : 'Show full message'}
            </Button>
          )}
        </div>
      ) : null}
      {message.delivery === 'failed' ? (
        <span className="text-2xs text-destructive">Not delivered</span>
      ) : (
        <div
          className={cn(
            'flex items-center gap-1 text-xs text-chat-foreground-faint',
            message.delivery === 'sent' &&
              'can-hover:opacity-0 can-hover:group-focus-within/user:opacity-100 can-hover:group-hover/user:opacity-100'
          )}
        >
          {message.delivery === 'sent' && <CopyButton text={message.text} label="Copy message" />}
          <span className="tabular-nums">{message.delivery === 'sending' ? 'Sending…' : message.timeLabel}</span>
        </div>
      )}
    </div>
  )
}
