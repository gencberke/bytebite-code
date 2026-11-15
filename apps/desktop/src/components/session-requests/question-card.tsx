import { Check, MessageCircleQuestion, Pencil } from 'lucide-react'
import { useEffect, useRef, useState, type KeyboardEvent } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/class-names'
import { RequestCardFrame } from './request-card-frame'
import type { QuestionAnswer, QuestionView } from './request-view'

type QuestionCardProps = {
  questions: QuestionView[]
  submitting?: boolean
  onSubmit?: (answers: QuestionAnswer[]) => void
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
  onCancel,
  initialStep = 0,
  initialAnswers,
  draft,
  onDraftChange
}: QuestionCardProps) {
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
  useEffect(() => () => window.clearTimeout(advanceTimer.current), [])

  const question = questions[step]
  const answer = answers[step]
  if (!question || !answer) return null

  const last = step === questions.length - 1
  const answered = isAnswered(answer)
  const canMove = answered || question.optional
  const actionLabel = submitting ? 'Sending…' : !answered && question.optional ? 'Skip' : last ? 'Submit' : 'Next'

  const update = (next: QuestionAnswer) => {
    window.clearTimeout(advanceTimer.current)
    const updated = answers.map((item, index) => (index === step ? next : item))
    if (onDraftChange) onDraftChange({ step, answers: updated })
    else setLocalAnswers(updated)
    return updated
  }

  const move = () => {
    if (!canMove || submitting) return
    if (last) onSubmit?.(answers)
    else setStep(step + 1)
  }

  const pick = (optionId: string) => {
    if (submitting) return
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
      icon={<MessageCircleQuestion aria-hidden="true" className="size-4" />}
      title={question.prompt}
      onCancel={onCancel}
      onKeyDown={onKeyDown}
      busy={submitting}
    >
      {questions.length > 1 && (
        <div className="flex items-center gap-1 px-4 pt-2">
          {questions.map((item, index) => {
            const done = answers[index] ? isAnswered(answers[index]) : false
            return (
              <button
                key={item.id}
                type="button"
                aria-current={index === step ? 'step' : undefined}
                onClick={() => setStep(index)}
                className={cn(
                  'flex items-center gap-1 rounded-md px-2 py-0.5 text-xs text-muted-foreground hover:bg-accent hover:text-foreground',
                  'focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none',
                  index === step && 'bg-accent text-foreground'
                )}
              >
                {done && <Check aria-hidden="true" className="size-3" />}
                {item.header ?? `Question ${index + 1}`}
              </button>
            )
          })}
          <span className="ml-auto text-xs text-muted-foreground tabular-nums">
            {step + 1}/{questions.length}
          </span>
        </div>
      )}
      <div className="mt-3 flex flex-col divide-y border-t">
        {question.options.length > 0 && (
          <div
            role={question.multiSelect ? 'group' : 'radiogroup'}
            aria-label={question.prompt}
            className="flex flex-col divide-y"
          >
            {question.options.map((option, index) => {
              const selected = answer.optionIds.includes(option.id)
              return (
                <div key={option.id}>
                  <button
                    type="button"
                    role={question.multiSelect ? 'checkbox' : 'radio'}
                    aria-checked={selected}
                    disabled={submitting}
                    onClick={() => pick(option.id)}
                    className={cn(
                      'flex w-full items-start gap-3 px-4 py-2.5 text-left hover:bg-accent',
                      'focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none focus-visible:ring-inset',
                      selected && 'bg-accent'
                    )}
                  >
                    <span
                      aria-hidden="true"
                      className={cn(
                        'flex size-6 shrink-0 items-center justify-center rounded-md bg-muted text-xs text-muted-foreground tabular-nums',
                        selected && 'bg-primary text-primary-foreground'
                      )}
                    >
                      {selected ? <Check className="size-3.5" /> : index + 1}
                    </span>
                    <span className="flex min-w-0 flex-col">
                      <span className="text-sm">{option.label}</span>
                      {option.description && (
                        <span className="text-xs text-muted-foreground">{option.description}</span>
                      )}
                    </span>
                  </button>
                </div>
              )
            })}
          </div>
        )}
        <div className="flex items-center gap-3 px-4 py-2">
          {question.allowFreeText ? (
            <>
              <span
                aria-hidden="true"
                className="flex size-6 shrink-0 items-center justify-center rounded-md bg-muted text-muted-foreground"
              >
                <Pencil className="size-3.5" />
              </span>
              <input
                value={answer.text}
                disabled={submitting}
                onChange={(event) =>
                  update({
                    ...answer,
                    text: event.target.value,
                    optionIds: question.multiSelect ? answer.optionIds : []
                  })
                }
                onKeyDown={(event) => {
                  if (event.key === 'Enter') {
                    event.preventDefault()
                    move()
                  }
                }}
                placeholder="Type your answer"
                aria-label="Your answer"
                className="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-muted-foreground"
              />
            </>
          ) : (
            <span className="flex-1" />
          )}
          <Button size="xs" variant={answered ? 'default' : 'ghost'} disabled={!canMove || submitting} onClick={move}>
            {actionLabel}
          </Button>
        </div>
      </div>
    </RequestCardFrame>
  )
}
