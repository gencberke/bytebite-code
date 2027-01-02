import { useMemo, useSyncExternalStore } from 'react'
import type { SelectedSessionView, SessionController } from '@/app/session-controller'
import type { SessionHistoryState } from '@/app/session-history-state'
import { useFollowedSubagents } from '@/app/use-followed-subagents'
import { SubagentNotch } from '@/components/composer/subagent-notch'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { childRunning, childWaitingKey, childWaitingOf, childWorkView } from './child-work-mapping'
import { providerDisplayName, providerMark } from './provider-mapping'
import { childIndex } from './subagent-index'
import { childMark, useChildTasks } from './subagent-lines'
import { useSubagentList } from './use-session-subagents'

const markOf = (provider: string) => <ProviderMark provider={providerMark(provider)} />

/**
 * The open Session's subagents at work, on its composer. One that ends stays until the user opens
 * the Subagents tab or their next message starts a Turn, so its end is seen (owner, 2027-01-02).
 */
export function SessionSubagentNotch({
  controller,
  history,
  control,
  tabOpen,
  onOpen
}: {
  controller: SessionController
  history: SessionHistoryState
  control: SelectedSessionView['control']
  /** The Subagents tab is in front, where the user sees each end. */
  tabOpen: boolean
  onOpen: () => void
}) {
  const { sessionId } = history.scope
  const { list, error } = useSubagentList(history)
  const current = useSyncExternalStore(list.subscribe, () => childIndex(list.entries()).current)
  const tasks = useChildTasks(sessionId)
  const latest = control?.latestTurn
  const followed = useFollowedSubagents(controller, sessionId, {
    running: current.filter(childRunning).map((item) => item.id),
    seen: tabOpen,
    userTurn: latest?.origin === 'user' ? latest.id : undefined
  })
  const provider = control?.summary.provider ?? ''
  const waitingKey = childWaitingKey(control?.pendingRequests ?? [], control?.summary.childRequests)
  const waiting = useMemo(() => childWaitingOf(waitingKey), [waitingKey])
  const items = current.flatMap((item) => {
    if (!childRunning(item) && !followed.has(item.id)) return []
    const child = childWorkView(item, {
      waitingFor: waiting.get(item.id),
      task: tasks.get(item.id),
      providerName: providerDisplayName(provider)
    })
    return child ? [{ child, providerMark: childMark(item, { providerMark: markOf(provider), markOf }) }] : []
  })
  return <SubagentNotch items={items} stale={!!error} onOpen={onOpen} />
}
