import { useLayoutEffect, useRef, type ReactNode } from 'react'
import { CardComposer } from '@/components/composer/card-composer'
import { ComposerTray } from '@/components/composer/composer-tray'
import type { QuoteView } from '@/components/composer/quote-editor'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { PlainNotice, TonedNotice } from '@/components/session-timeline/notice-row'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { ToolRun } from '@/components/session-timeline/tool-run'
import { UserMessage } from '@/components/session-timeline/user-message'
import { Button } from '@/components/ui/button'
import { CheckLgIcon, ClockIcon, FollowupIcon } from '@/components/ui/icons'
import type { SideChatDraft, SideChatView } from './side-chat-view'

type SideChatProps = {
  view: SideChatView
  draft: SideChatDraft
  onDraftChange: (draft: SideChatDraft) => void
  /** The Session's permissions and model in their own chips, fixed: Side chat inherits both. */
  workMode: ReactNode
  model: ReactNode
  /** The shared Request card, when Side chat needs an approval of its own. */
  request?: ReactNode
  /** Changes each time the user asks for Side chat, which puts the caret in its box. 0 leaves focus alone. */
  focusRequest: number
  onSend: () => void
  onStop: () => void
  onRetry: () => void
  /** Puts the last stopped question back in the empty box. */
  onEditStopped: () => void
  /** Quotes the reply in the main draft, or returns to it when it is already there. */
  onAddToMainDraft: (text: string) => void
  isInMainDraft: (text: string) => boolean
}

/**
 * Pending (GEN-374): a second, disposable conversation in the side panel. It works in the same
 * folder with the Session's permissions and model, so it reuses the conversation's messages,
 * receipts and composer, and its foot shows what it runs with.
 */
export function SideChat({
  view,
  draft,
  onDraftChange,
  workMode,
  model,
  request,
  focusRequest,
  onSend,
  onStop,
  onRetry,
  onEditStopped,
  onAddToMainDraft,
  isInMainDraft
}: SideChatProps) {
  const { turns, copiedAtLabel } = view
  const root = useRef<HTMLElement>(null)
  const scroller = useRef<HTMLDivElement>(null)
  const last = turns.at(-1)
  const working = last?.bar.status === 'working' || last?.bar.status === 'stopping'

  useLayoutEffect(() => {
    if (!focusRequest) return
    root.current?.querySelector<HTMLTextAreaElement>('[data-slot=composer-draft] textarea')?.focus({
      preventScroll: true
    })
  }, [focusRequest])
  useLayoutEffect(() => {
    if (scroller.current) scroller.current.scrollTop = scroller.current.scrollHeight
  }, [turns.length])

  const setQuotes = (quotes: QuoteView[]) => onDraftChange({ ...draft, quotes })

  return (
    <section
      ref={root}
      data-slot="side-chat"
      aria-label="Side chat"
      className="flex min-h-0 flex-1 flex-col text-chat-foreground"
    >
      <div
        ref={scroller}
        data-slot="side-chat-scroll"
        className="flex min-h-0 flex-1 flex-col gap-6 overflow-y-auto px-3 pt-2 pb-6"
      >
        {turns.length === 0 ? (
          // Beside the box it explains, so it is read before the first Send.
          <div className="mt-auto flex flex-col gap-1 px-1 text-sm">
            <p className="font-medium text-chat-foreground-strong">Ask without interrupting this Session</p>
            <p className="text-chat-foreground-faint">
              Your first message brings in recent messages from this Session. Side chat uses the same folder, model and
              permissions for edits and commands.
            </p>
          </div>
        ) : (
          <PlainNotice icon={<ClockIcon />}>
            Recent messages copied at {copiedAtLabel}. Newer messages aren’t included.
          </PlainNotice>
        )}
        {turns.map(({ id, user, bar, run, reply, failure }) => (
          <SessionTurn
            key={id}
            user={<UserMessage message={user} />}
            bar={bar}
            work={run ? <ToolRun run={run} /> : null}
            answer={
              reply ? (
                <AssistantMessage
                  message={reply}
                  showControls
                  actions={
                    <Button variant="ghost" size="xs" onClick={() => onAddToMainDraft(reply.text)}>
                      {isInMainDraft(reply.text) ? (
                        <>
                          <CheckLgIcon /> In main draft
                        </>
                      ) : (
                        <>
                          <FollowupIcon /> Add to main draft
                        </>
                      )}
                    </Button>
                  }
                />
              ) : undefined
            }
            defaultExpanded={!!reply && !!run}
            footer={
              failure ? (
                <TonedNotice
                  notice={{ tone: 'error', title: 'No answer received', body: failure }}
                  actions={
                    id === last?.id ? (
                      <Button variant="outline" size="sm" onClick={onRetry}>
                        Try again
                      </Button>
                    ) : undefined
                  }
                />
              ) : undefined
            }
          />
        ))}
      </div>
      <div className="flex shrink-0 flex-col gap-2 px-3 pb-3">
        <ComposerTray>{request}</ComposerTray>
        <CardComposer
          draft={draft.text}
          onDraftChange={(text) => onDraftChange({ ...draft, text })}
          draftLabel="Side chat message"
          placeholder={
            draft.quotes.length ? 'Ask about this quote' : turns.length ? 'Ask a follow-up' : 'Ask a side question'
          }
          comments={draft.quotes}
          onEditQuote={(entry, comment) => {
            setQuotes(draft.quotes.map((quote) => (quote === entry ? { ...quote, comment } : quote)))
            return true
          }}
          onRemoveComment={(index) => setQuotes(draft.quotes.filter((_, at) => at !== index))}
          turn={working ? 'working' : 'idle'}
          stopTarget={last?.id}
          sendMode="send"
          // One question at a time: a follow-up stays in the box instead of joining a queue.
          modeDisabledReasons={working ? { send: 'Wait for the answer or stop it to send this.' } : undefined}
          interrupted={last?.bar.status === 'interrupted'}
          onBringBack={last?.bar.status === 'interrupted' ? onEditStopped : undefined}
          onSend={onSend}
          onStop={onStop}
          workMode={workMode}
          model={model}
        />
      </div>
    </section>
  )
}
