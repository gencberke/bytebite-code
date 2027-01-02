import { ComposerTray } from '@/components/composer/composer-tray'
import { deferredScreen } from './deferred-screen'
import { useSyncExternalStore, type ReactNode } from 'react'
import type { AttachmentPreviewTarget } from '@/app-source/attachment-source'
import type { SelectedSessionView, SessionController } from '@/app/session-controller'
import { backgroundTasksHoldReason } from '@/components/composer/queue-wording'
import { QueueTray } from '@/components/composer/work-control-dock'
import { ApprovalCard } from '@/components/session-requests/approval-card'
import { QuestionCard } from '@/components/session-requests/question-card'
import { OpeningHistoryContent } from '@/components/session-timeline/history-content'
import { providerDisplayName } from './provider-mapping'
import type { ModelLabel } from './model-labels'
import type { SessionQuestions } from './open-session-timeline'
import { approvalView, questionCardQuestions } from './request-mapping'
import { SenderLine } from './message-sender'
import { SessionEditorNotice } from './session-editor-notice'
import { useFollowUpBehavior } from './session-composer'
import { workControlView } from './work-control-mapping'

const { Deferred: ExtensionProposal } = deferredScreen(() =>
  import('./extension-proposal').then((module) => module.SessionExtensionProposal)
)

/** The open Session's dock: history reads, work control, approvals and questions. */
export function OpenSessionDock({
  controller,
  view,
  storageError,
  modelLabel,
  questions,
  versionNotice,
  notch,
  onInspect
}: {
  controller: SessionController
  view: SelectedSessionView
  storageError: string | null | undefined
  modelLabel: ModelLabel
  questions: SessionQuestions
  versionNotice: ReactNode
  /** The subagents at work, standing on the tray and the composer. */
  notch?: ReactNode
  onInspect: (target: AttachmentPreviewTarget) => void
}) {
  const { selected, work: control } = view
  const backgroundTasks = controller.source.backgroundTasks
  const { answer } = controller
  const proposal = view.control?.extensionProposal
  const extensions = controller.source.extensions
  const turn = view.control?.latestTurn ?? undefined
  const stopRequested = useSyncExternalStore(controller.composerView.subscribe, () => {
    const composer = controller.composerView.read()
    return composer.stopRequested && composer.selected === selected && composer.turn?.id === turn?.id
  })
  const queueTurn = stopRequested && turn ? { ...turn, status: 'stopping' as const } : turn
  const native = controller.composer.native
  const followUp = useFollowUpBehavior(controller.source.settings)
  useSyncExternalStore(controller.composer.subscribeTarget, controller.composer.readTarget)
  const edit = selected ? controller.composer.editing({ kind: 'session', id: selected }) : undefined
  const workView =
    control && selected && !storageError
      ? workControlView(control, queueTurn, modelLabel, {
          followUp,
          sender: (id) => <SenderLine id={id} />,
          providerName: providerDisplayName(view.control?.summary.provider ?? ''),
          thumbnail: (queuedMessageId, attachmentId) =>
            native?.savedThumbnail?.({ kind: 'queue', sessionId: selected, queuedMessageId, attachmentId })
        })
      : undefined
  return (
    <>
      {view.historyRead ? <OpeningHistoryContent view={view.historyRead} onRetry={controller.reloadHistory} /> : null}
      {controller.source.editor && selected && !view.selectionPending ? (
        <SessionEditorNotice source={controller.source.editor} sessionId={selected} onRetry={controller.retryEditor} />
      ) : null}
      {versionNotice}
      {notch}
      <ComposerTray>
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
                    onRetryAnswer={
                      request.answerReceiptLost ? () => void controller.retryQuestionAnswer(request.id) : undefined
                    }
                    onCancel={request.canCancel ? () => void controller.cancelQuestion(request.id) : undefined}
                  />
                </div>
              ))
          : null}
        {!storageError && proposal && proposal.sessionId === selected && extensions?.resolveProposal ? (
          <div key={proposal.id} data-extension-proposal={proposal.id}>
            <ExtensionProposal
              controller={controller}
              source={extensions}
              proposal={proposal}
              workspace={view.control!.summary.workspace}
            />
          </div>
        ) : null}
        {workView && selected ? (
          <QueueTray
            key={selected}
            view={workView}
            limited={!!view.control?.summary.limit}
            held={
              backgroundTasks && view.control?.waitingForBackgroundTasks
                ? {
                    reason: backgroundTasksHoldReason(
                      backgroundTasks
                        .readSession(selected)
                        .tasks.filter((task) => task.state.kind === 'running')
                        .map((task) => ({ label: task.shortLabel ?? task.label, subagent: task.kind === 'agent' }))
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
      </ComposerTray>
    </>
  )
}
