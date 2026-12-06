import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/class-names'
import { SkillPills } from '@/components/composer/skill-pills'
import { ChatMarkdown } from './chat-markdown'
import { CopyButton } from './copy-button'
import type { UserMessageView } from './timeline-view'

/**
 * The user's message: a right-aligned bubble. Long messages fold to a fixed height. Skills it ran
 * sit above it as the composer showed them; a message that is only Skills shows just its pills.
 */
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
      {message.skills?.length && !message.skillsDesign ? (
        <SkillPills
          skills={message.skills.map((name) => ({ id: name, label: name }))}
          className="max-w-4/5 justify-end px-0 pt-0"
        />
      ) : null}
      {attachments}
      {message.text || (!attachments && (!message.skills?.length || message.skillsDesign === 'b')) ? (
        <div className="max-w-4/5 rounded-xl bg-chat-user-surface px-3 py-2 text-reading text-chat-foreground-strong">
          <div ref={bodyRef} className={cn(!unfolded && 'max-h-44 overflow-hidden', folded && 'mask-b-from-70%')}>
            {message.skillsDesign === 'b' && message.skills?.length ? (
              <p className="font-mono text-chat-code text-chat-foreground-faint">
                {message.skills.map((name) => `/${name}`).join(' ')}
              </p>
            ) : null}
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
      {message.skillsDesign === 'c' && message.skills?.length ? (
        <span className="max-w-4/5 text-right text-xs text-chat-foreground-faint">
          Skills: {message.skills.join(', ')}
        </span>
      ) : null}
      {message.delivery === 'failed' || message.delivery === 'uncertain' ? (
        <span
          className={cn(
            'max-w-4/5 text-right text-xs',
            message.delivery === 'failed' ? 'text-destructive' : 'text-chat-foreground-faint'
          )}
        >
          {message.delivery === 'failed' ? 'Not delivered' : 'Delivery uncertain'}
          {message.deliveryNote ? (
            <span className="text-chat-foreground-faint"> · {message.deliveryNote}</span>
          ) : null}
        </span>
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
