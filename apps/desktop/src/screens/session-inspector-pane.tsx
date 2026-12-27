import { sideChatLabel } from './side-chat-pane'
import type { AttachmentPreviewTarget } from '@/app-source/attachment-source'
import type { AttachmentDetailView } from '@/components/attachments/attachment-view'
import { durableAttachmentDetail } from './attachment-mapping'
import { useCallback, useMemo, useRef, useSyncExternalStore, type ReactNode } from 'react'
import type { TaskNavigation } from '@/components/session-view/session-view'
import type { SelectedSessionView, SessionController } from '@/app/session-controller'
import type { SessionHistoryState } from '@/app/session-history-state'
import { useSessionComputer } from '@/components/remote/session-computer'
import { SessionInspector } from '@/components/session-inspector/session-inspector'
import { ComposerBranchPicker } from './composer-branch-picker'
import type { ModelLabel } from './model-labels'
import { usePresentationTime } from '@/lib/presentation-clock'
import { subscribeToNothing } from './session-background-tasks'
import {
  sameSubagentSummary,
  sessionInspectorView,
  subagentSummary,
  type SubagentSummary
} from './session-inspector-mapping'
import { useSubagentList } from './use-session-subagents'

type LatestTurn = NonNullable<SelectedSessionView['control']>['latestTurn']

/** The popover's view of the Session's subagents, for a screen that may have no timeline yet. */
export function WithSubagentSummary({
  history,
  latest,
  children
}: {
  history: SessionHistoryState | undefined
  latest: LatestTurn | undefined
  children: (summary: SubagentSummary | undefined) => ReactNode
}) {
  return history ? (
    <LoadedSubagentSummary history={history} latest={latest}>
      {children}
    </LoadedSubagentSummary>
  ) : (
    children(undefined)
  )
}

/** Renders only when the summary changes, never on a child's progress (Gemini round 3, 1.5). */
function LoadedSubagentSummary({
  history,
  latest,
  children
}: {
  history: SessionHistoryState
  latest: LatestTurn | undefined
  children: (summary: SubagentSummary) => ReactNode
}) {
  const { list } = useSubagentList(history)
  const kept = useRef<SubagentSummary>(undefined)
  const summary = useSyncExternalStore(list.subscribe, () => {
    const next = subagentSummary(list.entries(), latest)
    if (kept.current && sameSubagentSummary(kept.current, next)) return kept.current
    kept.current = next
    return next
  })
  return children(summary)
}

export function SessionInspectorPane({
  controller,
  selected,
  modelLabelFor,
  open,
  onOpenChange,
  onInspect,
  onShowTask,
  sideChatOpen,
  onOpenChanges,
  onOpenSubagents
}: {
  controller: SessionController
  selected: string
  modelLabelFor: (instance?: string) => ModelLabel
  open: boolean
  onOpenChange: (open: boolean) => void
  onInspect: (target: AttachmentPreviewTarget & { detail: AttachmentDetailView }) => void
  onShowTask: (request: TaskNavigation) => void
  sideChatOpen?: boolean
  onOpenChanges?: () => void
  /** Opens the side panel's Subagents tab on its list (GEN-308). */
  onOpenSubagents?: () => void
}) {
  const side = useSyncExternalStore(controller.sideChats.subscribe, () =>
    open ? controller.sideChats.read(selected) : undefined
  )
  const computer = useSessionComputer()
  const store = controller.selectedSession
  const control = useSyncExternalStore(store.subscribe, () => store.read().control)
  const history = useSyncExternalStore(store.subscribe, () => {
    const timeline = store.read().timeline
    return timeline?.scope.sessionId === selected ? timeline : undefined
  })
  const composer = controller.composerView
  const context = useSyncExternalStore(composer.subscribe, () => {
    const view = composer.read()
    return open && view.selected === selected ? view.context : undefined
  })
  const { backgroundTasks, workspaceChanges } = controller.source
  const tasks = useSyncExternalStore(
    backgroundTasks?.subscribe ?? subscribeToNothing,
    () => backgroundTasks?.readSession(selected).tasks
  )
  const changes = useSyncExternalStore(workspaceChanges?.subscribe ?? subscribeToNothing, () =>
    open ? workspaceChanges?.read() : undefined
  )
  // An agent task is a subagent's carrier, never a row with a clock (Gemini round 3, 1.6).
  const now = usePresentationTime(
    'tick',
    open && !!tasks?.some((task) => task.kind !== 'agent' && task.state.kind !== 'ended')
  )
  const native = controller.composer.native
  const loadAttachments = useCallback(
    async (offset: number) => {
      const page = await native!.listSent(selected, offset)
      return {
        total: page.total,
        entries: page.entries.map(([itemId, attachment]) => {
          const detail = durableAttachmentDetail(attachment, 'message')
          const target = { kind: 'message' as const, sessionId: selected, itemId, attachmentId: attachment.id }
          return {
            detail,
            thumbnail: (show: (url: string) => void) => native!.messageThumbnail(target, show),
            inspect: () => {
              onOpenChange(false)
              onInspect({ ...target, detail })
            }
          }
        })
      }
    },
    [native, selected, onInspect, onOpenChange]
  )
  const refreshSession = controller.source.externalSessions?.refresh
  const refresh = useMemo(() => refreshSession && (() => refreshSession(selected)), [refreshSession, selected])
  const branches = controller.branches
  if (!control || control.sessionId !== selected) return null
  const steer = control.summary.latestSteer
  const turnStatus = control.latestTurn?.status
  return (
    <WithSubagentSummary history={history} latest={control.latestTurn}>
      {(subagents) => (
        <SessionInspector
          sideChat={
            side && (sideChatOpen || side.summary)
              ? {
                  preview: (side.draft.text.trim() || side.sent?.text.trim() || side.summary?.latestTurnPreview)?.split(
                    '\n',
                    1
                  )[0],
                  status: sideChatLabel(side, false),
                  open: () => {
                    onOpenChange(false)
                    controller.sideChats.open(selected)
                  }
                }
              : undefined
          }
          computer={computer}
          view={sessionInspectorView(control, context, changes, tasks ?? [], now, modelLabelFor, subagents)}
          localHistory={
            refresh &&
            control.summary.projectId &&
            control.summary.providerConfigHome &&
            !control.summary.archive &&
            !control.summary.limit &&
            !control.summary.worktree &&
            !control.summary.fork &&
            !control.summary.delegatedBy &&
            control.summary.latestTurnStatus === 'completed'
              ? { id: selected, refresh, attached: control.runtimePresent }
              : undefined
          }
          loadAttachments={native && !computer?.remote ? loadAttachments : undefined}
          attachmentRevision={JSON.stringify([
            selected,
            control.latestTurn?.id,
            steer?.itemId,
            steer?.commandId,
            steer?.status
          ])}
          open={open}
          onOpenChange={onOpenChange}
          branchControl={
            branches.available && control.checkout ? (
              <ComposerBranchPicker
                controller={controller}
                target={{ kind: 'session', sessionId: selected }}
                checkout={control.checkout}
                working={turnStatus === 'working' || turnStatus === 'stopping'}
              />
            ) : undefined
          }
          onOpenSubagents={
            onOpenSubagents &&
            (() => {
              onOpenChange(false)
              onOpenSubagents()
            })
          }
          onOpenChanges={
            onOpenChanges &&
            (() => {
              onOpenChange(false)
              onOpenChanges()
            })
          }
          onShowTask={(id, finish) => {
            const task = tasks?.find((candidate) => candidate.id === id)
            if (!task?.turnId || !task.itemId || !store.read().timeline) return finish()
            onShowTask({ id, turnId: task.turnId, itemId: task.itemId, finish })
          }}
          onStopTask={
            backgroundTasks &&
            ((id) => void controller.workAction(() => backgroundTasks.stopTask(selected, id, controller.commandId())))
          }
        />
      )}
    </WithSubagentSummary>
  )
}
