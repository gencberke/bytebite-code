import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { FileChangeCard } from '@/components/session-timeline/file-change-card'
import { PlainNotice } from '@/components/session-timeline/notice-row'
import { ReasoningRow } from '@/components/session-timeline/reasoning-row'
import { ToolRun } from '@/components/session-timeline/tool-run'
import { toolCallVerb, toolRunSummary } from '@/components/session-timeline/tool-call-wording'
import type { ToolCallView } from '@/components/session-timeline/timeline-view'
import type { Item } from '@/generated/contracts'
import { assistantMessage, providerFileChange } from './timeline-mapping'
export function workStatus(item: Item, active: boolean): ToolCallView['status'] {
  const status = item.work?.status
  return !status || status === 'unconfirmed' || (!active && status === 'running') ? 'unknown' : status
}

export function toolCall(item: Item, active: boolean): ToolCallView {
  const work = item.work!
  const status = workStatus(item, active)
  const kind = item.kind === 'fileChange' ? 'edit' : item.kind === 'commandExecution' ? 'command' : 'other'
  return {
    id: item.id,
    kind,
    verb: toolCallVerb(kind, status),
    target: work.changes.length ? work.changes.map((c) => c.path).join(', ') : work.title,
    status,
    command: item.kind === 'commandExecution' ? work.title : undefined,
    output:
      (work.outputDroppedBytes
        ? `[Output truncated: ${work.outputDroppedBytes === 4294967295 ? 'at least ' : ''}${work.outputDroppedBytes} bytes dropped]\n`
        : '') + (work.output || work.changes.map((c) => `${c.path}\n${c.diff}`).join('\n'))
  }
}

export function TimelineItem({
  item,
  active,
  showControls = false
}: {
  item: Item
  active: boolean
  showControls?: boolean
}) {
  if (item.kind === 'assistantMessage')
    return (
      <AssistantMessage
        message={assistantMessage(item)}
        streaming={active && !item.completed}
        showControls={showControls && !active && item.completed}
      />
    )
  if (item.kind === 'reasoning') return <ReasoningRow reasoning={{ text: item.text, label: 'Reasoning' }} />
  const work = item.work
  if (!work) return <PlainNotice>{item.text}</PlainNotice>
  if (item.kind === 'fileChange' && work.status === 'succeeded')
    return (
      <div data-work-status={work.status} className="flex flex-col gap-1">
        {work.changes.map((change) => (
          <FileChangeCard key={change.path} file={providerFileChange(change)} />
        ))}
      </div>
    )
  const call = toolCall(item, active)
  return (
    <div data-work-status={call.status}>
      <ToolRun
        run={{
          summary: toolRunSummary([call], call.status === 'running'),
          live: call.status === 'running',
          calls: [call]
        }}
      />
    </div>
  )
}
