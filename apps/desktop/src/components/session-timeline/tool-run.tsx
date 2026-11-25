import { PencilIcon, SearchIcon, TerminalIcon, ToolsIcon } from '@/components/ui/icons'
import type { ReactNode } from 'react'
import { cn } from '@/lib/class-names'
import { DisclosureRow } from './disclosure-row'
import { useFold, useTimelineDetail } from './timeline-detail'
import type { ToolCallKind, ToolRunView } from './timeline-view'
import { ToolLine, toolKindIcon } from './tool-line'

const callsClass = 'ml-3 flex flex-col border-l border-chat-code-border pl-3'

/**
 * The glyph over a run names its most telling work: one kind keeps its own, a run that changed
 * files is an edit, one that only explored files is a search, otherwise commands or general tools.
 */
function runIcon(kinds: Set<ToolCallKind>) {
  if (kinds.size === 1) return toolKindIcon[[...kinds][0]!]
  if (kinds.has('edit') || kinds.has('create')) return PencilIcon
  if (kinds.has('read') || kinds.has('search') || kinds.has('list')) return SearchIcon
  if ([...kinds].every((kind) => kind === 'command')) return TerminalIcon
  return ToolsIcon
}

/** Consecutive tool calls under one header sentence, folded or open as the detail setting says (X20). */
export function ToolRun({
  run,
  defaultExpanded,
  renderCalls,
  historyEntryId
}: {
  run: ToolRunView
  defaultExpanded?: boolean
  /** Renders the calls itself, given whether the run is open; the run keeps the indented column. */
  renderCalls?: (expanded: boolean) => ReactNode
  /** A paging marker belongs to the header, never the whole expanded run. */
  historyEntryId?: string
}) {
  const level = useTimelineDetail().toolCalls
  const [expanded, setExpanded] = useFold(defaultExpanded ?? level === 'open')
  const failed = run.calls.filter((call) => call.status === 'failed').length
  const interrupted = run.calls.filter((call) => call.status === 'interrupted').length
  const declined = run.calls.filter((call) => call.status === 'declined').length
  const Icon = runIcon(new Set(run.calls.map((call) => call.kind)))
  const latest = run.calls.at(-1)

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
            run.live && latest ? (
              <span className="min-w-0 max-w-md truncate text-xs">{latest.intent ?? latest.target}</span>
            ) : undefined
          }
        >
          <span
            data-slot="tool-run-summary"
            className={cn('truncate', run.live && 'text-chat-foreground motion-safe:animate-pulse')}
          >
            {run.summary}
          </span>
          {failed > 0 && <span className="shrink-0 text-xs">· {failed} failed</span>}
          {interrupted > 0 && <span className="shrink-0 text-xs">· {interrupted} interrupted</span>}
        </DisclosureRow>
      </span>
      {declined > 0 && <span className="text-xs text-chat-foreground-faint">{declined} declined</span>}
      {renderCalls ? (
        // Rendered folded too: a screen keeps per-call state subscriptions alive under the fold.
        <div className={expanded ? callsClass : undefined}>{renderCalls(expanded)}</div>
      ) : (
        expanded && (
          <div className={callsClass}>
            {run.calls.map((call) => (
              <ToolLine key={call.id} call={call} />
            ))}
          </div>
        )
      )}
    </div>
  )
}
