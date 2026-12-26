import { ActivityMark } from '@/components/ui/activity-mark'
import { CheckLgIcon, PencilIcon } from '@/components/ui/icons'
import { useEffect, useRef, useState, type KeyboardEvent } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import { RequestCardFrame, useCanRespond } from './request-card-frame'
import type { QuestionAnswer, QuestionView } from './request-view'

type QuestionCardProps = {
  questions: QuestionView[]
  submitting?: boolean
  onSubmit?: (answers: QuestionAnswer[]) => void
  onRetryAnswer?: () => void
  onCancel?: () => void
  /** Open on this question; for fixtures. */
  initialStep?: number
  initialAnswers?: QuestionAnswer[]
  /** Controlled application draft; fixture demos may keep local state. */
  draft?: { step: number; answers: QuestionAnswer[] }
  onDraftChange?: (draft: { step: number; answers: QuestionAnswer[] }) => void
}

// A single-select pick moves to the next question after this pause, so the choice is seen first.
const AUTO_ADVANCE_MS = 180

function emptyAnswer(questionId: string): QuestionAnswer {
  return { questionId, optionIds: [], text: '' }
}

function isAnswered(answer: QuestionAnswer): boolean {
  return answer.optionIds.length > 0 || answer.text.trim().length > 0
}

/**
 * A question (or several) the agent asks. Digits pick options, Enter or Space on a focused
 * option picks it, Enter on the card moves on, Esc cancels.
 */
export function QuestionCard({
  questions,
  submitting,
  onSubmit,
  onRetryAnswer,
  onCancel,
  initialStep = 0,
  initialAnswers,
  draft,
  onDraftChange
}: QuestionCardProps) {
  const canRespond = useCanRespond()
  const [localStep, setLocalStep] = useState(initialStep)
  const [localAnswers, setLocalAnswers] = useState<QuestionAnswer[]>(
    () => initialAnswers ?? questions.map((question) => emptyAnswer(question.id))
  )
  const step = draft?.step ?? localStep
  const answers = draft?.answers ?? localAnswers
  const setStep = (next: number) => {
    window.clearTimeout(advanceTimer.current)
    if (onDraftChange) onDraftChange({ step: next, answers })
    else setLocalStep(next)
  }
  const advanceTimer = useRef<number | undefined>(undefined)
  useEffect(() => () => window.clearTimeout(advanceTimer.current), [canRespond])

  const question = questions[step]
  const answer = answers[step]
  if (!question || !answer) return null

  const last = step === questions.length - 1
  const answered = isAnswered(answer)
  const canMove = answered || question.optional
  const locked = !canRespond || submitting || !!onRetryAnswer
  const actionLabel = submitting
    ? 'Sending…'
    : onRetryAnswer
      ? 'Retry original answer'
      : !answered && question.optional
        ? 'Skip'
        : last
          ? 'Submit'
          : 'Next'

  const update = (next: QuestionAnswer) => {
    window.clearTimeout(advanceTimer.current)
    const updated = answers.map((item, index) => (index === step ? next : item))
    if (onDraftChange) onDraftChange({ step, answers: updated })
    else setLocalAnswers(updated)
    return updated
  }

  const move = () => {
    if (!canRespond || submitting) return
    if (onRetryAnswer) return onRetryAnswer()
    if (!canMove) return
    if (!last) return setStep(step + 1)
    // The step chips can pass over a question; Submit first returns to a required one left unanswered.
    const missing = questions.findIndex(
      (item, index) => !item.optional && !(answers[index] && isAnswered(answers[index]))
    )
    if (missing >= 0) setStep(missing)
    else onSubmit?.(answers)
  }

  const pick = (optionId: string) => {
    if (locked) return
    if (question.multiSelect) {
      const selected = answer.optionIds.includes(optionId)
        ? answer.optionIds.filter((id) => id !== optionId)
        : [...answer.optionIds, optionId]
      update({ ...answer, optionIds: selected })
      return
    }
    const updated = update({ ...answer, optionIds: [optionId], text: '' })
    if (!last) {
      window.clearTimeout(advanceTimer.current)
      advanceTimer.current = window.setTimeout(() => {
        if (onDraftChange) onDraftChange({ step: step + 1, answers: updated })
        else setLocalStep(step + 1)
      }, AUTO_ADVANCE_MS)
    }
  }

  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (event.target instanceof HTMLInputElement) return
    if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return
    const digit = Number(event.key)
    const option = Number.isInteger(digit) && digit > 0 ? question.options[digit - 1] : undefined
    if (option) {
      event.preventDefault()
      pick(option.id)
    } else if (event.key === 'Enter') {
      // A focused option, step or action button activates itself; only Enter on the card moves on.
      if (event.target instanceof HTMLButtonElement) return
      event.preventDefault()
      move()
    }
  }

  return (
    <RequestCardFrame
      label="Question from the agent"
      icon={<ActivityMark state="needs-answer" />}
      title={question.prompt}
      onCancel={canRespond ? onCancel : undefined}
      onKeyDown={canRespond ? onKeyDown : undefined}
      busy={submitting}
      view={step}
    >
      {questions.length > 1 && (
        <div className="flex flex-wrap items-center gap-1 px-4 pt-2">
          {questions.map((item, index) => {
            const done = answers[index] ? isAnswered(answers[index]) : false
            return (
              <Button
                key={item.id}
                variant="ghost"
                size="2xs"
                aria-current={index === step ? 'step' : undefined}
                data-current={index === step ? 'true' : undefined}
                onClick={() => setStep(index)}
                // A transparent edge grows the hit area to the control-xs step; the chip keeps its look.
                className="relative max-w-full px-2 font-normal text-muted-foreground before:absolute before:inset-x-0 before:top-1/2 before:h-control-xs before:-translate-y-1/2 hover:text-foreground"
              >
                {done && <CheckLgIcon aria-hidden="true" />}
                <span className="truncate" title={item.header}>
                  {item.header ?? `Question ${index + 1}`}
                </span>
              </Button>
            )
          })}
          <span className="ml-auto text-xs text-muted-foreground tabular-nums">
            {step + 1}/{questions.length}
          </span>
        </div>
      )}
      {/* Options are rows of the card, apart by space; the card's tone holds them, no rules. */}
      <div className="mt-3 flex flex-col gap-1 px-2 pb-2">
        {question.options.length > 0 && (
          <div
            role={question.multiSelect ? 'group' : 'radiogroup'}
            aria-label={question.prompt}
            className="flex flex-col gap-1"
          >
            {question.options.map((option, index) => {
              const selected = answer.optionIds.includes(option.id)
              return (
                <div key={option.id}>
                  <RowButton
                    role={question.multiSelect ? 'checkbox' : 'radio'}
                    aria-checked={selected}
                    current={selected}
                    disabled={locked}
                    onClick={() => pick(option.id)}
                    className="items-start gap-3 px-2 py-2"
                  >
                    <span
                      aria-hidden="true"
                      className={cn(
                        // The digit that picks the option, drawn as its key; a key keeps its edge like Kbd.
                        // ui-check-ignore box: a key mark, drawn like Kbd, which keeps its edge
                        'flex size-control-xs shrink-0 items-center justify-center rounded-md border bg-muted text-xs font-medium text-muted-foreground tabular-nums transition-control',
                        selected && 'border-transparent bg-primary text-primary-foreground'
                      )}
                    >
                      {selected ? <CheckLgIcon className="size-3.5" /> : index + 1}
                    </span>
                    <span className="flex min-w-0 flex-col wrap-anywhere">
                      <span className="text-sm">{option.label}</span>
                      {option.description && (
                        <span className="text-xs text-muted-foreground">{option.description}</span>
                      )}
                    </span>
                  </RowButton>
                </div>
              )
            })}
          </div>
        )}
        <div className="group/answer flex items-center gap-3 px-2 py-1.5">
          {question.allowFreeText ? (
            <>
              <span
                aria-hidden="true"
                className={cn(
                  // The typed answer is one more option: its mark fills once it is the answer.
                  // ui-check-ignore focus-recipe, box: the mark's edge shows the focus of the plain field beside it
                  'flex size-control-xs shrink-0 items-center justify-center rounded-md border bg-muted text-muted-foreground transition-control group-focus-within/answer:border-ring group-focus-within/answer:text-foreground',
                  answer.text.trim() &&
                    'border-transparent bg-primary text-primary-foreground group-focus-within/answer:text-primary-foreground'
                )}
              >
                <PencilIcon className="size-3.5" />
              </span>
              <Input
                variant="plain"
                value={answer.text}
                disabled={locked}
                onChange={(event) =>
                  update({
                    ...answer,
                    text: event.target.value,
                    optionIds: question.multiSelect ? answer.optionIds : []
                  })
                }
                onKeyDown={(event) => {
                  if (event.key === 'Enter' && !event.nativeEvent.isComposing) {
                    event.preventDefault()
                    move()
                  }
                }}
                placeholder="Type your answer"
                aria-label="Your answer"
                className="min-w-0 flex-1"
              />
            </>
          ) : (
            <span className="flex-1" />
          )}
          <Button
            variant={answered || onRetryAnswer ? 'default' : 'ghost'}
            disabled={!canRespond || submitting || (!onRetryAnswer && !canMove)}
            onClick={move}
          >
            {actionLabel}
          </Button>
        </div>
      </div>
    </RequestCardFrame>
  )
}
