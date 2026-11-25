import { BrainIcon } from '@/components/ui/icons'
import { ChatMarkdown } from './chat-markdown'
import { DisclosureRow } from './disclosure-row'
import { useFold, useTimelineDetail } from './timeline-detail'
import type { ReasoningView } from './timeline-view'

/** The agent's reasoning: hidden, folded to one line, or open, as the detail setting says (X20). */
export function ReasoningRow({ reasoning, defaultExpanded }: { reasoning: ReasoningView; defaultExpanded?: boolean }) {
  const level = useTimelineDetail().reasoning
  const [expanded, setExpanded] = useFold(defaultExpanded ?? level === 'open')
  if (level === 'hidden' || !reasoning.text.trim()) return null
  return (
    <div data-slot="reasoning-row" className="flex flex-col">
      <DisclosureRow
        expanded={expanded}
        onToggle={() => setExpanded(!expanded)}
        icon={<BrainIcon aria-hidden="true" className="size-3.5" />}
      >
        <span className="truncate">{reasoning.label}</span>
      </DisclosureRow>
      {expanded && (
        <ChatMarkdown
          text={reasoning.text}
          className="max-h-80 overflow-y-auto pt-1 pl-6 text-sm text-chat-foreground-faint"
        />
      )}
    </div>
  )
}
