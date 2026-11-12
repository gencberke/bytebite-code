import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { FileChangeCard } from '@/components/session-timeline/file-change-card'
import { PlainNotice } from '@/components/session-timeline/notice-row'
import { ReasoningRow } from '@/components/session-timeline/reasoning-row'
import { ToolRun } from '@/components/session-timeline/tool-run'
import type { Item, WorkStatus } from '@/generated/contracts'
import { assistantMessage, providerFileChange } from './timeline-mapping'
const label: Record<WorkStatus | 'unknown', string> = {
  unconfirmed: 'Outcome unconfirmed',
  running: 'Running',
  succeeded: 'Completed',
  failed: 'Failed',
  declined: 'Declined',
  interrupted: 'Interrupted',
  unknown: 'Outcome unconfirmed'
}
export function TimelineItem({ item, active }: { item: Item; active: boolean }) {
  if (item.kind === 'assistantMessage')
    return (
      <AssistantMessage message={assistantMessage(item)} streaming={active && !item.completed} showControls={!active} />
    )
  if (item.kind === 'reasoning') return <ReasoningRow reasoning={{ text: item.text, label: 'Reasoning' }} />
  const work = item.work
  if (!work) return <PlainNotice>{item.text}</PlainNotice>
  if (item.kind === 'fileChange' && work.status === 'succeeded')
    return (
      <div data-work-status={work.status} className="flex flex-col gap-1">
        <PlainNotice>Provider-reported completed file changes</PlainNotice>
        {work.changes.map((change) => (
          <FileChangeCard key={change.path} file={providerFileChange(change)} />
        ))}
      </div>
    )
  const status = work.status === 'unconfirmed' || (!active && work.status === 'running') ? 'unknown' : work.status
  return (
    <div data-work-status={status}>
      <ToolRun
        run={{
          summary: `${label[status]} · ${work.title}`,
          live: status === 'running',
          calls: [
            {
              id: item.id,
              kind: item.kind === 'fileChange' ? 'edit' : item.kind === 'commandExecution' ? 'command' : 'other',
              verb: label[status],
              target: work.changes.length ? work.changes.map((c) => c.path).join(', ') : work.title,
              status,
              command: item.kind === 'commandExecution' ? work.title : undefined,
              output:
                (work.outputDroppedBytes
                  ? `[Output truncated: ${work.outputDroppedBytes === 4294967295 ? 'at least ' : ''}${work.outputDroppedBytes} bytes dropped]\n`
                  : '') + (work.output || work.changes.map((c) => `${c.path}\n${c.diff}`).join('\n'))
            }
          ]
        }}
        defaultExpanded
      />
    </div>
  )
}
