// A compaction in the conversation (GEN-73, docs/specs/idle-compaction.md, "What is visible"):
// one quiet divider in every state but failed.
import { useState, type ReactNode } from 'react'
import { ChevronDownUpIcon } from '@/components/ui/icons'
import { usePresentationTime } from '@/lib/presentation-clock'
import { TonedNotice } from './notice-row'
import type { CompactionNoticeView } from './compaction-notice-view'
import { compactionFailedTitle, compactionLine } from './compaction-notice-wording'
import { turnDurationLabel } from './turn-wording'

/** Failed takes the toned notice with the provider's reason and its output behind Details. */
function FailedNotice({ view }: { view: CompactionNoticeView }) {
  return (
    <div data-slot="compaction-notice" data-state="failed">
      <TonedNotice notice={{ tone: 'error', title: compactionFailedTitle, body: view.reason, details: view.details }} />
    </div>
  )
}

/** Where the provider's context was replaced: the conversation goes on below the line. */
function CompactionDivider({ children }: { children: ReactNode }) {
  return (
    <div className="flex min-h-control-sm items-center gap-2 px-1 text-xs text-chat-foreground-faint">
      <span className="h-px min-w-4 flex-1 bg-border" />
      <ChevronDownUpIcon className="size-3.5 shrink-0" />
      <span className="min-w-0 text-center tabular-nums">{children}</span>
      <span className="h-px min-w-4 flex-1 bg-border" />
    </div>
  )
}

/** How long a running compaction has taken; hidden from the status region, which would read every second. */
function Elapsed({ since }: { since: number }) {
  const now = usePresentationTime('tick', true)
  return <span aria-hidden="true"> · {turnDurationLabel(Math.max(0, Math.floor((now - since) / 1000)))}</span>
}

type NoticeProps = {
  view: CompactionNoticeView
  /**
   * A running manual compaction already shows "Working for …" on its Turn line, so the divider
   * drops its own time; an automatic one has no Turn line and keeps it.
   */
  turnLineShown?: boolean
}

/**
 * Stop stays where every running Turn has it, in the composer's send slot. A divider that was
 * running when it appeared stays a status region, so its settling is announced; a settled one of
 * the history read back is not one, so reading history announces nothing.
 */
export function CompactionNotice({ view, turnLineShown = false }: NoticeProps) {
  const [live] = useState(view.state === 'running')
  if (view.state === 'failed') return <FailedNotice view={view} />
  return (
    <div data-slot="compaction-notice" data-state={view.state} role={live ? 'status' : undefined}>
      <CompactionDivider>
        {compactionLine(view)}
        {view.state === 'running' && !turnLineShown && view.startedAtMs !== undefined ? (
          <Elapsed since={view.startedAtMs} />
        ) : null}
      </CompactionDivider>
    </div>
  )
}

/** The provider's own compaction inside a Turn, whose line already shows the time. */
export function InlineCompaction({ state }: { state: CompactionNoticeView['state'] }) {
  return (
    <div data-slot="inline-compaction">
      <CompactionNotice view={{ state, trigger: 'manual' }} turnLineShown />
    </div>
  )
}
