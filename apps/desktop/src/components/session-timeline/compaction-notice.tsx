// Pending (GEN-73): a compaction in the conversation, in the two variants the owner compares
// (docs/specs/idle-compaction.md, "What is visible"). Nothing here is wired yet.
import { ChevronDownUpIcon, StopIcon } from '@/components/ui/icons'
import { Button } from '@/components/ui/button'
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

/**
 * Variant A (recommended): one faint line in every state but failed; the spinner marks a running
 * compaction and Stop stays where every running Turn has it, in the composer's send slot.
 */
export function CompactionNotice({ view }: { view: CompactionNoticeView }) {
  if (view.state === 'failed') return <FailedNotice view={view} />
  return (
    <div data-slot="compaction-notice" data-state={view.state} role={view.state === 'running' ? 'status' : undefined}>
      <PlainNotice icon={view.state === 'running' ? <Spinner /> : <ChevronDownUpIcon />}>
        {compactionLine(view)}
      </PlainNotice>
    </div>
  )
}

/**
 * Variant B: the same lines, with Stop inline on the running one, after the usage-limit line's
 * inline actions (GEN-72), so the compaction can be stopped where it is read. The composer's Stop
 * does the same.
 */
export function CompactionNoticeWithStop({ view, onStop }: { view: CompactionNoticeView; onStop: () => void }) {
  if (view.state === 'failed') return <FailedNotice view={view} />
  const running = view.state === 'running'
  return (
    <div data-slot="compaction-notice" data-state={view.state} role={running ? 'status' : undefined}>
      <PlainNotice icon={running ? <Spinner /> : <ChevronDownUpIcon />}>
        <span className="mr-1">{compactionLine(view)}</span>
        {running ? (
          <Button variant="ghost" size="2xs" aria-label="Stop compacting" onClick={onStop}>
            <StopIcon />
            Stop
          </Button>
        ) : null}
      </PlainNotice>
    </div>
  )
}
