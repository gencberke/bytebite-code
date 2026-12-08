// A compaction in the conversation (GEN-73, docs/specs/idle-compaction.md, "What is visible"):
// variant A, the one the owner chose.
import { useState } from 'react'
import { Spinner } from '@/components/ui/spinner'
import { PlainNotice, TonedNotice } from './notice-row'
import type { CompactionNoticeView } from './compaction-notice-view'
import { compactionFailedTitle, compactionLine } from './compaction-notice-wording'

/** Failed takes the toned notice with the provider's reason and its output behind Details. */
function FailedNotice({ view }: { view: CompactionNoticeView }) {
  return (
    <div data-slot="compaction-notice" data-state="failed">
      <TonedNotice notice={{ tone: 'error', title: compactionFailedTitle, body: view.reason, details: view.details }} />
    </div>
  )
}

type NoticeProps = {
  view: CompactionNoticeView
  /**
   * A running manual compaction already shows "Working for …" on its Turn line, its one working
   * sign, so the line drops its spinner; an automatic one has no Turn line and keeps it.
   */
  turnLineShown?: boolean
}

/** The spinner while running and nothing once settled; the real "Context compacted" line has no icon. */
function noticeIcon(view: CompactionNoticeView, turnLineShown: boolean) {
  return view.state === 'running' && !turnLineShown ? <Spinner /> : undefined
}

/**
 * One faint line in every state but failed, the spinner while running unless the Turn line
 * already says so. Stop stays where every running Turn has it, in the
 * composer's send slot. A line that was running when it appeared stays a status region, so its
 * settling is announced; a settled line of the history read back is not one, so reading history
 * announces nothing.
 */
export function CompactionNotice({ view, turnLineShown = false }: NoticeProps) {
  const [live] = useState(view.state === 'running')
  if (view.state === 'failed') return <FailedNotice view={view} />
  return (
    <div data-slot="compaction-notice" data-state={view.state} role={live ? 'status' : undefined}>
      <PlainNotice icon={noticeIcon(view, turnLineShown)}>{compactionLine(view)}</PlainNotice>
    </div>
  )
}
