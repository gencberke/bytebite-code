import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { SessionReferences } from '@/components/composer/session-reference'
import { cn } from '@/lib/class-names'
import { splitSessionReferences } from '@/lib/session-reference-text'
import { useRememberedFold } from './fold-memory'
import { ChatMarkdown } from './chat-markdown'
import { CopyButton } from './copy-button'
import type { UserMessageView } from './timeline-view'

/**
 * The user's message: a right-aligned bubble. Long messages fold to a fixed height. Skills it ran
 * open the bubble as a faint mono `/name` line before the text (GEN-75); Copy copies both.
 */
export function UserMessage({
  message,
  messageId,
  inherited,
  reveal,
  attachments,
  lead
}: {
  message: UserMessageView
  messageId?: string
  inherited?: boolean
  reveal?: boolean
  attachments?: ReactNode
  /** Pending (GEN-67): a faint line that opens the bubble, before its Skills, such as the fork it carried. */
  lead?: ReactNode
}) {
  const bodyRef = useRef<HTMLDivElement>(null)
  const [unfolded, setUnfolded] = useRememberedFold(messageId ? [`message:${messageId}`] : [], false)
  const [overflows, setOverflows] = useState(unfolded)

  useLayoutEffect(() => {
    const body = bodyRef.current
    if (!body || unfolded) return
    const measure = () => setOverflows(body.scrollHeight > body.clientHeight + 1)
    measure()
    if (typeof ResizeObserver === 'undefined') return
    const observer = new ResizeObserver(measure)
    observer.observe(body)
    if (body.firstElementChild) observer.observe(body.firstElementChild)
    return () => observer.disconnect()
  }, [message.text, unfolded])

  useLayoutEffect(() => {
    if (reveal && overflows) setUnfolded(true)
  }, [reveal, overflows, setUnfolded])
  const folded = overflows && !unfolded
  const skillLine = message.skills?.length ? message.skills.map((name) => `/${name}`).join(' ') : ''
  const copied = [skillLine, message.text].filter(Boolean).join('\n')
  const { ids, text } = splitSessionReferences(message.text)

  return (
    <div data-slot="user-message" className="group/user flex flex-col items-end gap-1">
      {attachments}
      {message.text || skillLine || lead || !attachments ? (
        <div className="max-w-4/5 rounded-xl bg-chat-user-surface px-3 py-2 text-reading text-chat-foreground-strong">
          {lead}
          {skillLine ? (
            <p
              data-slot="user-message-skills"
              className="font-mono text-chat-code break-words text-chat-foreground-faint"
            >
              {skillLine}
            </p>
          ) : null}
          {ids.length > 0 && <SessionReferences ids={ids} />}
          {text || (!skillLine && !ids.length) ? (
            <div ref={bodyRef} className={cn(!unfolded && 'max-h-44 overflow-hidden', folded && 'mask-b-from-70%')}>
              <ChatMarkdown text={text} />
            </div>
          ) : null}
          {overflows && (
            <Button
              variant="ghost"
              size="xs"
              aria-expanded={unfolded}
              onClick={() => setUnfolded(!unfolded)}
              className="mt-1 -ml-2 text-chat-foreground-faint"
            >
              {unfolded ? 'Show less' : 'Show full message'}
            </Button>
          )}
        </div>
      ) : null}
      {message.delivery === 'failed' || message.delivery === 'uncertain' ? (
        <span
          className={cn(
            'max-w-4/5 text-right text-xs',
            message.delivery === 'failed' ? 'text-destructive' : 'text-chat-foreground-faint'
          )}
        >
          {message.delivery === 'failed' ? 'Not delivered' : 'Delivery uncertain'}
          {message.deliveryNote ? <span className="text-chat-foreground-faint"> · {message.deliveryNote}</span> : null}
        </span>
      ) : (
        <div
          className={cn(
            'flex select-none items-center gap-1 text-xs text-chat-foreground-faint',
            message.delivery === 'sent' &&
              'can-hover:opacity-0 can-hover:group-focus-within/user:opacity-100 can-hover:group-hover/user:opacity-100'
          )}
        >
          {!inherited && message.delivery === 'sent' && <CopyButton text={copied} label="Copy message" />}
          <span className="tabular-nums">{message.delivery === 'sending' ? 'Sending…' : message.timeLabel}</span>
        </div>
      )}
    </div>
  )
}
