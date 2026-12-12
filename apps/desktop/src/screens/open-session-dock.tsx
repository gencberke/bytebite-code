import { useSyncExternalStore, type ReactNode } from 'react'
import type { AttachmentPreviewTarget } from '@/app-source/attachment-source'
import type { SelectedSessionView, SessionController } from '@/app/session-controller'
import { backgroundTasksHoldReason } from '@/components/composer/queue-wording'
import { QueueTray } from '@/components/composer/work-control-dock'
import { ApprovalCard } from '@/components/session-requests/approval-card'
import { QuestionCard } from '@/components/session-requests/question-card'
import { DockedTaskList } from '@/components/session-timeline/docked-task-list'
import { HistoryContent } from '@/components/session-timeline/history-content'
import { providerDisplayName } from './provider-mapping'
import { turnTaskList } from './conversation-mapping'
import type { ModelLabel } from './model-labels'
import type { SessionQuestions } from './open-session-timeline'
import { approvalView, questionCardQuestions } from './request-mapping'
import { SessionEditorNotice } from './session-editor-notice'
import { useFollowUpBehavior } from './session-composer'
import { workControlView } from './work-control-mapping'

/** The open Session's dock: history reads, work control, approvals, questions and its task list. */
export function OpenSessionDock({
  controller,
  view,
  storageError,
  modelLabel,
  questions,
  versionNotice,
  onInspect
}: {
  controller: SessionController
  view: SelectedSessionView
  storageError: string | null | undefined
  modelLabel: ModelLabel
  questions: SessionQuestions
  versionNotice: ReactNode
  onInspect: (target: AttachmentPreviewTarget) => void
}) {
  const { selected, conversation, work: control } = view
  const backgroundTasks = controller.source.backgroundTasks
  const { answer } = controller
  const turn = view.control?.latestTurn ?? undefined
  const stopRequested = useSyncExternalStore(controller.composerView.subscribe, () => {
    const composer = controller.composerView.read()
    return composer.stopRequested && composer.selected === selected && composer.turn?.id === turn?.id
  })
  const queueTurn = stopRequested && turn ? { ...turn, status: 'stopping' as const } : turn
  const activeProgress = turn ? conversation?.progress[turn.id] : undefined
  const activeTasks = turnTaskList(activeProgress?.tasks)
  const native = controller.composer.native
  const followUp = useFollowUpBehavior(controller.source.settings)
  useSyncExternalStore(controller.composer.subscribe, controller.composer.read)
  const edit = selected ? controller.composer.editing({ kind: 'session', id: selected }) : undefined
  const workView =
    control && selected && !storageError
      ? workControlView(control, queueTurn, modelLabel, {
          followUp,
          providerName: providerDisplayName(view.control?.summary.provider ?? ''),
          thumbnail: (queuedMessageId, attachmentId) =>
            native?.savedThumbnail?.({ kind: 'queue', sessionId: selected, queuedMessageId, attachmentId })
        })
      : undefined
  return (
    <>
      {view.historyRead ? <HistoryContent view={view.historyRead} onRetry={controller.reloadHistory} /> : null}
      {controller.source.editor && selected && !view.selectionPending ? (
        <SessionEditorNotice source={controller.source.editor} sessionId={selected} onRetry={controller.retryEditor} />
      ) : null}
      {!storageError &&
      view.control?.pendingRequests.some((request) => !request.question && request.status === 'pending')
        ? view.control.pendingRequests
            .filter((request) => !request.question && request.status === 'pending')
            .map((request) => (
              <div key={request.id} data-request-id={request.id} data-response-submitted={request.responseSubmitted}>
                <ApprovalCard
                  request={approvalView(request)}
                  submittingOptionId={request.selectedOption ?? undefined}
                  onChoose={(optionId) => void answer(request.id, optionId)}
                />
              </div>
            ))
        : undefined}
      {/* A delegated child's approval shows in its parent naming the child; it stays the child's (GEN-69). */}
      {!storageError
        ? view.childApprovals.map(({ sessionId, request }) => (
            <div
              key={request.id}
              data-request-id={request.id}
              data-request-session-id={sessionId}
              data-response-submitted={request.responseSubmitted}
            >
              <ApprovalCard
                request={approvalView(request)}
                submittingOptionId={request.selectedOption ?? undefined}
                onChoose={(optionId) => void answer(request.id, optionId, sessionId)}
              />
            </div>
          ))
        : null}
      {!storageError
        ? questions
            .filter((request) => request.status === 'pending')
            .map((request) => (
              <div key={request.id} data-question-request={request.id} data-response-submitted={request.submitting}>
                <QuestionCard
                  questions={questionCardQuestions(request)}
                  submitting={request.submitting}
                  draft={controller.questionDraft(request)}
                  onDraftChange={(draft) => controller.setQuestionDraft(request.id, draft)}
                  onSubmit={() => void controller.answerQuestion(request)}
                  onCancel={request.canCancel ? () => void controller.cancelQuestion(request.id) : undefined}
                />
              </div>
            ))
        : null}
      {versionNotice}
      {!view.workEndedUnsaved &&
      activeTasks &&
      (turn?.status === 'working' || turn?.status === 'stopping') &&
      !questions.some((q) => q.status === 'pending') ? (
        // On the composer as its tray, above the queue tray.
        <DockedTaskList key={turn.id} list={activeTasks} />
      ) : null}
      {workView && selected ? (
        // Last, so it sits on the composer, under the task tray when both show.
        <QueueTray
          key={selected}
          view={workView}
          held={
            backgroundTasks && view.control?.waitingForBackgroundTasks
              ? {
                  reason: backgroundTasksHoldReason(
                    backgroundTasks
                      .readSession(selected)
                      .tasks.filter((task) => task.state.kind === 'running')
                      .map((task) => ({ label: task.label, subagent: task.kind === 'agent' }))
                  ),
                  onStopTasksAndSend: () =>
                    controller.workAction(() => backgroundTasks.stopAllTasks(selected, controller.commandId()))
                }
              : undefined
          }
          onResume={() => controller.resumeQueue(selected)}
          collapsed={!!controller.composer.read().queueCollapsed}
          onCollapsedChange={controller.composer.setQueueCollapsed}
          onDelete={(id) => void controller.removeQueued(selected, id)}
          onInspectAttachment={
            native
              ? (queuedMessageId, attachmentId) =>
                  onInspect({
                    kind: 'queue',
                    sessionId: selected,
                    queuedMessageId,
                    attachmentId
                  })
              : undefined
          }
          onEdit={(id) => {
            const message = control?.queue.find((entry) => entry.id === id)
            if (message) controller.composer.beginEdit(selected, message)
          }}
          editing={
            edit
              ? {
                  id: edit.messageId,
                  onCancel: () => controller.composer.cancelEdit({ kind: 'session', id: selected })
                }
              : undefined
          }
          onSteer={(id) => {
            if (queueTurn?.status === 'working' && !controller.stopRequested)
              void controller.steerQueued(selected, id, queueTurn.id)
          }}
        />
      ) : null}
    </>
  )
}
