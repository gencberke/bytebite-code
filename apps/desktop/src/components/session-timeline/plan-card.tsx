import { NotepadIcon } from '@/components/ui/icons'
import { useLayoutEffect, useState } from 'react'
import { Button } from '@/components/ui/button'
import { BlockHeader } from './block-header'
import { ChatMarkdown } from './chat-markdown'
import { CopyButton } from './copy-button'
import type { PlanView } from './timeline-view'

/** A plan document from the agent, such as the result of plan mode. Long plans open on request. */
export function PlanCard({ plan, reveal, defaultExpanded = false }: { plan: PlanView; reveal?: boolean; defaultExpanded?: boolean }) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  useLayoutEffect(() => { if (reveal) setExpanded(true) }, [reveal])
  const long = plan.text.split('\n').length > 12

  return (
    <section data-slot="plan-card" aria-label="Plan" className="surface-inset flex flex-col">
      <BlockHeader icon={<NotepadIcon className="size-3.5" />} actions={<CopyButton text={plan.text} label="Copy plan" />}>
        Plan
      </BlockHeader>
      {/* A folded plan fades out at its foot; the well is translucent, so the text itself fades. */}
      <div className={long && !expanded ? 'max-h-60 overflow-hidden history-fade' : undefined}>
        <ChatMarkdown text={plan.text} className="px-3 py-2 text-reading text-chat-foreground" />
      </div>
      {long ? (
        <div className="p-1">
          <Button variant="ghost" size="xs" className="text-chat-foreground-faint" onClick={() => setExpanded(!expanded)}>
            {expanded ? 'Show less' : 'Show full plan'}
          </Button>
        </div>
      ) : null}
    </section>
  )
}
