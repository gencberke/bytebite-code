import { BrainIcon, PencilIcon, SearchIcon, TerminalIcon, ToolsIcon } from '@/components/ui/icons'
import type { ReactNode } from 'react'
import { cn } from '@/lib/class-names'
import { DisclosureRow } from './disclosure-row'
import { useFold, useTimelineDetail } from './timeline-detail'
import type { ToolCallKind, ToolRunView } from './timeline-view'
import { reasoningLabel } from './turn-wording'
import { ToolLine, toolKindIcon } from './tool-line'

const callsClass = 'ml-3 flex flex-col border-l border-chat-code-border pl-3'

/**
 * The glyph over a run names its most telling work: one kind keeps its own, a run that changed
 * files is an edit, one that only explored files is a search, otherwise commands or general tools.
 */
function runIcon(kinds: Set<ToolCallKind>) {
  if (!kinds.size) return BrainIcon
  if (kinds.size === 1) return toolKindIcon[[...kinds][0]!]
  if (kinds.has('edit') || kinds.has('create')) return PencilIcon
  if (kinds.has('read') || kinds.has('search') || kinds.has('list')) return SearchIcon
  if ([...kinds].every((kind) => kind === 'command')) return TerminalIcon
  return ToolsIcon
}

/** Tools and interleaved thoughts under one header sentence, folded or open as the detail setting says (X20). */
export function ToolRun({
  run,
  defaultExpanded,
  renderCalls,
  thinking,
  historyEntryId
}: {
  run: ToolRunView
  defaultExpanded?: boolean
  /** Renders the calls itself, given whether the run is open; the run keeps the indented column. */
  renderCalls?: (expanded: boolean) => ReactNode
  thinking?: boolean
  /** A paging marker belongs to the header, never the whole expanded run. */
  historyEntryId?: string
}) {
  const level = useTimelineDetail().toolCalls
  const [expanded, setExpanded] = useFold(defaultExpanded ?? level === 'open')
  const { calls } = run
  const running = run.live && calls.findLast((call) => call.status === 'running')
  const summary = calls.length ? run.summary : reasoningLabel
  const activity = running
    ? [running.target, running.intent !== running.target && running.intent].filter(Boolean).join(' · ')
    : thinking && calls.length
      ? reasoningLabel
      : undefined
  const failed = calls.filter((call) => call.status === 'failed').length
  const interrupted = calls.filter((call) => call.status === 'interrupted').length
  const declined = calls.filter((call) => call.status === 'declined').length
  const Icon = runIcon(new Set(calls.map((call) => call.kind)))

  return (
    <div data-slot="tool-run" className="flex flex-col">
      <span data-history-entry={historyEntryId} className="contents">
        {/* A heading line: the chevron stays beside the sentence. A settled clean run says nothing more. */}
        <DisclosureRow
          inline
          expanded={expanded}
          onToggle={() => setExpanded(!expanded)}
          icon={<Icon aria-hidden="true" className="size-3.5" />}
          trailing={
            activity ? (
              <span className="min-w-0 max-w-md truncate text-xs" title={activity}>
                {activity}
              </span>
            ) : undefined
          }
        >
          <span
            data-slot="tool-run-summary"
            className={cn('truncate', (running || thinking) && 'text-chat-foreground')}
          >
            {summary}
          </span>
          {failed > 0 && <span className="shrink-0 text-xs">· {failed} failed</span>}
          {interrupted > 0 && <span className="shrink-0 text-xs">· {interrupted} interrupted</span>}
          {/* A run that was declined whole already says so in its sentence. */}
          {declined > 0 && declined < calls.length && <span className="shrink-0 text-xs">· {declined} declined</span>}
        </DisclosureRow>
      </span>
      {renderCalls ? (
        // Rendered folded too: a screen keeps per-call state subscriptions alive under the fold.
        <div className={expanded ? callsClass : undefined}>{renderCalls(expanded)}</div>
      ) : (
        expanded && (
          <div className={callsClass}>
            {calls.map((call) => (
              <ToolLine key={call.id} call={call} />
            ))}
          </div>
        )
      )}
    </div>
  )
}
