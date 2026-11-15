import { ClipboardList } from 'lucide-react'
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { BlockHeader } from './block-header'
import { ChatMarkdown } from './chat-markdown'
import { CopyButton } from './copy-button'
import type { PlanView } from './timeline-view'

/** A plan document from the agent, such as the result of plan mode. Long plans open on request. */
export function PlanCard({ plan, defaultExpanded = false }: { plan: PlanView; defaultExpanded?: boolean }) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  const long = plan.text.split('\n').length > 12

  return (
    <section data-slot="plan-card" aria-label="Plan" className="surface-inset flex flex-col">
      <BlockHeader icon={<ClipboardList className="size-3.5" />} actions={<CopyButton text={plan.text} label="Copy plan" />}>
        Plan
      </BlockHeader>
      <div className={long && !expanded ? 'relative max-h-60 overflow-hidden' : undefined}>
        <ChatMarkdown text={plan.text} className="px-3 py-2.5 text-sm text-chat-foreground" />
        {long && !expanded ? <div className="absolute inset-x-0 bottom-0 h-12 bg-linear-to-t from-chat-code-surface" /> : null}
      </div>
      {long ? (
        <div className="border-t border-chat-code-border p-1">
          <Button variant="ghost" size="xs" className="text-chat-foreground-faint" onClick={() => setExpanded(!expanded)}>
            {expanded ? 'Show less' : 'Show full plan'}
          </Button>
        </div>
      ) : null}
    </section>
  )
}
