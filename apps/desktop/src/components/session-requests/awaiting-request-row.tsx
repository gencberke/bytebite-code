import { MessageSquareMore, ShieldQuestion } from 'lucide-react'

type AwaitingRequestRowProps = {
  kind: 'approval' | 'question'
  title: string
}

/** The timeline's one-line mark for a pending Request; the card itself sits in the composer's place. */
export function AwaitingRequestRow({ kind, title }: AwaitingRequestRowProps) {
  const Icon = kind === 'approval' ? ShieldQuestion : MessageSquareMore
  return (
    <div
      data-slot="awaiting-request-row"
      className="flex min-h-6.5 min-w-0 items-center gap-2 px-1 text-sm text-chat-foreground-faint"
    >
      <Icon aria-hidden="true" className="size-3.5 shrink-0 text-agent-question" />
      <span className="shrink-0 text-chat-foreground motion-safe:animate-pulse">
        {kind === 'approval' ? 'Awaiting approval:' : 'Awaiting answer:'}
      </span>
      <span className="truncate">{title}</span>
    </div>
  )
}
