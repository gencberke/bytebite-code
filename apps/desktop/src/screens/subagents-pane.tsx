import { useContext, useMemo } from 'react'
import type { SessionHistoryState } from '@/app/session-history-state'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { SubagentsPanel, type SubagentListEntry } from '@/components/session-timeline/child-work-panel'
import { HistoryContent } from '@/components/session-timeline/history-content'
import { childRunning, childWorkView } from './child-work-mapping'
import { HistorySubagentActivity } from './history-work'
import { providerDisplayName, providerMark } from './provider-mapping'
import { SessionBackgroundTasks } from './session-background-tasks'
import { ChildElapsed, useChildTasks } from './subagent-lines'
import { useSessionSubagents } from './use-session-subagents'

/**
 * The side panel's Subagents tab (GEN-308): the open Session's children as an `Active` /
 * `Done` list, or one child's detail with its own work read page by page, and Stop through the
 * provider task that carries it.
 */
export function SubagentsPane({
  history,
  provider,
  waiting,
  selectedId,
  onSelect,
  onBack
}: {
  history: SessionHistoryState
  /** The Session's provider, as the engine names it ("Claude"). */
  provider: string
  /** What each child waits on: a pending approval or question. */
  waiting: ReadonlyMap<string, 'approval' | 'answer'>
  selectedId?: string
  onSelect(childItemId: string): void
  onBack(): void
}) {
  const { entries, error, retry } = useSessionSubagents(history)
  const tasks = useChildTasks(history.scope.sessionId)
  const controller = useContext(SessionBackgroundTasks)
  const source = controller?.source.backgroundTasks
  const mark = useMemo(
    () => <ProviderMark provider={providerMark(provider)} className="text-chat-foreground-faint" />,
    [provider]
  )
  const providerName = providerDisplayName(provider)
  const list: SubagentListEntry[] = entries.flatMap((item) => {
    const task = tasks.get(item.id)
    const child = childWorkView(item, { waitingFor: waiting.get(item.id), task, providerName })
    if (!child) return []
    return [
      {
        child,
        providerMark: mark,
        elapsed: childRunning(item) ? <ChildElapsed startedAtMs={item.subagent!.startedAtMs} /> : undefined,
        // Only the open child reads its work.
        activity: item.id === selectedId ? <HistorySubagentActivity history={history} child={item} /> : undefined,
        onStop:
          task && controller && source
            ? () =>
                void controller.workAction(() =>
                  source.stopTask(history.scope.sessionId, task.id, controller.commandId())
                )
            : undefined
      }
    ]
  })
  if (error && !list.length) return <HistoryContent view={{ pending: false, error }} onRetry={retry} />
  return <SubagentsPanel entries={list} selectedId={selectedId} onSelect={onSelect} onBack={onBack} />
}
