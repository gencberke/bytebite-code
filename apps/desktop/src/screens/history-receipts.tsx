import { useSyncExternalStore, type ReactNode } from 'react'
import { useHistoryChild } from './use-history-child'
import { childRequestTitle } from '@/components/session-timeline/child-work-wording'
import { HistoryEntry } from '@/components/session-timeline/history-content'
import type { SessionHistoryState } from '@/app/session-history-state'
import type { HistoryQuestionAnswer, HistoryRequest, TurnOverview } from '@/generated/contracts'
import { useHistoryText } from '@/app/use-history-text'
import { HistoryContent } from '@/components/session-timeline/history-content'
import { RequestReceipt, RequestReceiptAnswer } from '@/components/session-requests/request-receipt'
import { skippedAnswer } from '@/components/session-requests/request-wording'
import { HistoryText } from './history-text'
import { HistoryCollection } from './history-collection'

function QuestionAnswer({
  history,
  turnId,
  requestId,
  answer,
  sequence
}: {
  history: SessionHistoryState
  turnId: string
  requestId: string
  answer: HistoryQuestionAnswer
  sequence: number
}) {
  const label = useHistoryText(history, answer.header ?? answer.prompt, sequence)
  const selections = useHistoryChild(
    history,
    `selections:${requestId}:${answer.id}`,
    () => history.selections(turnId, requestId, answer.id),
    (expected) => history.releaseSelections(turnId, requestId, answer.id, expected)
  )
  const text = answer.freeText?.byteLength !== '0' ? answer.freeText : null
  return (
    <RequestReceiptAnswer>
      <HistoryContent view={label} onRetry={label.retry}>
        {label.text}:{' '}
      </HistoryContent>
      {answer.skipped ? (
        skippedAnswer
      ) : (
        <>
          {answer.selectionCount ? (
            <HistoryCollection page={selections}>
              {(rows) =>
                rows.map((selection, index) => (
                  <HistoryEntry key={selection.id} id={selection.id}>
                    <HistoryText
                      history={history}
                      value={selection.label}
                      sequence={selections.sequenceFor(selection.id) ?? sequence}
                    >
                      {(value) => (
                        <>
                          {index > 0 ? ', ' : ''}
                          {value}
                        </>
                      )}
                    </HistoryText>
                  </HistoryEntry>
                ))
              }
            </HistoryCollection>
          ) : null}
          {text ? (
            <HistoryText history={history} value={text} sequence={sequence}>
              {(value) => (
                <>
                  {answer.selectionCount ? ', ' : ''}
                  {value}
                </>
              )}
            </HistoryText>
          ) : null}
        </>
      )}
    </RequestReceiptAnswer>
  )
}

function Receipt({
  history,
  turnId,
  request,
  sequence
}: {
  history: SessionHistoryState
  turnId: string
  request: HistoryRequest
  sequence: number
}) {
  const title = useHistoryText(history, request.title, sequence)
  const subject = useHistoryText(history, request.subject, sequence)
  const selected = useHistoryText(
    history,
    request.selectedOptionLabel ?? request.title,
    sequence,
    !!request.selectedOptionLabel
  )
  const questions = useHistoryChild(
    history,
    `questions:${request.id}`,
    () => history.questions(turnId, request.id),
    (expected) => history.releaseQuestions(turnId, request.id, expected)
  )
  const parts = [title, subject, ...(request.selectedOptionLabel ? [selected] : [])]
  const failed = parts.find((part) => part.error)
  const pending = parts.some((part) => part.pending)
  if (request.status === 'pending') return null
  const sentWithoutConfirmation = request.isQuestion && request.status === 'expired' && request.responseSubmitted
  return (
    <div
      data-request-id={request.isQuestion ? undefined : request.id}
      data-question-receipt={request.isQuestion ? request.id : undefined}
    >
      <HistoryContent view={{ pending, error: failed?.error }} onRetry={() => parts.forEach((part) => part.retry())}>
        <RequestReceipt
          receipt={{
            // A child's Request names the child (GEN-68).
            title:
              request.childTitle && title.text !== undefined
                ? childRequestTitle(request.childTitle, title.text)
                : (title.text ?? ''),
            detail: request.isQuestion ? undefined : subject.text || undefined,
            answers: selected.text && request.selectedOptionLabel ? [selected.text] : [],
            status: sentWithoutConfirmation ? 'sent' : request.status,
            deliveryUncertain: request.uncertain
          }}
          answers={
            request.isQuestion && (request.status === 'resolved' || request.hasAnswers) ? (
              <HistoryCollection key={`${request.status}:${request.hasAnswers}`} page={questions}>
                {(rows) =>
                  rows.map((answer) => (
                    <HistoryEntry key={answer.id} id={answer.id}>
                      <QuestionAnswer
                        history={history}
                        turnId={turnId}
                        requestId={request.id}
                        answer={answer}
                        sequence={questions.sequenceFor(answer.id) ?? sequence}
                      />
                    </HistoryEntry>
                  ))
                }
              </HistoryCollection>
            ) : undefined
          }
        />
      </HistoryContent>
    </div>
  )
}

function useRequests(history: SessionHistoryState, turn: TurnOverview) {
  return useHistoryChild(
    history,
    `requests:${turn.id}`,
    () => history.requests(turn.id),
    (expected) => history.releaseRequests(turn.id, expected)
  )
}

// HistoryReceipts owns paging and retry. The expanded work shares its resident rows.
export function useQuestionReceipts(history: SessionHistoryState, turn: TurnOverview) {
  const page = useRequests(history, turn)
  useSyncExternalStore(page.subscribe, page.version)
  const receipts = new Map<string | null, ReactNode[]>()
  for (const request of page.entries()) {
    if (!request.isQuestion || request.status === 'pending') continue
    const group = receipts.get(request.itemId) ?? []
    group.push(
      <HistoryEntry key={request.id} id={request.id}>
        <Receipt history={history} turnId={turn.id} request={request} sequence={page.sequenceFor(request.id) ?? 0} />
      </HistoryEntry>
    )
    receipts.set(request.itemId, group)
  }
  return receipts
}

export function HistoryReceipts({ history, turn }: { history: SessionHistoryState; turn: TurnOverview }) {
  const page = useRequests(history, turn)
  if (!turn.requestCount) return null
  return (
    <HistoryCollection
      page={page}
      turnWide
      first={turn.status === 'working' || turn.status === 'stopping' ? 'latest' : 'first'}
    >
      {(rows) =>
        rows
          .filter((request) => !request.isQuestion && request.status !== 'pending')
          .map((request) => (
            <HistoryEntry key={request.id} id={request.id}>
              <Receipt
                history={history}
                turnId={turn.id}
                request={request}
                sequence={page.sequenceFor(request.id) ?? 0}
              />
            </HistoryEntry>
          ))
      }
    </HistoryCollection>
  )
}
