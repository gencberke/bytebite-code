import { ChatTripleDotsIcon, ShieldKeyIcon } from '@/components/ui/icons'

type AwaitingRequestRowProps = {
  kind: 'approval' | 'question'
  multiple?: boolean
  title: string
}

/** The timeline's one-line mark for a pending Request; the card itself sits in the composer's place. */
export function AwaitingRequestRow({ kind, title, multiple }: AwaitingRequestRowProps) {
  const Icon = kind === 'approval' ? ShieldKeyIcon : ChatTripleDotsIcon
  return (
    <div
      data-slot="awaiting-request-row"
      className="flex min-h-control-sm min-w-0 items-center gap-1 px-1 text-sm text-chat-foreground-faint"
    >
      <span className="flex size-4 shrink-0 items-center justify-center">
        <Icon aria-hidden="true" className="size-3.5 text-agent-question" />
      </span>
      <span className="flex min-w-0 flex-1 items-center gap-2">
        <span data-slot="awaiting-request-label" className="shrink-0 text-chat-foreground pulse-once">
          {kind === 'approval' ? 'Awaiting approval:' : multiple ? 'Awaiting answers:' : 'Awaiting answer:'}
        </span>
        <span className="truncate">{title}</span>
      </span>
    </div>
  )
}
