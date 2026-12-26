import type { ReactNode } from 'react'
import { stepName, type OnboardingStep } from './onboarding-view'

/**
 * One step: where the first run stands, the step's heading and content, and the way back and on.
 * Only the content scrolls, so the way on stays in reach in a small window.
 */
export function StepPage({
  step,
  steps,
  title,
  description,
  children,
  actions,
  notice
}: {
  step: OnboardingStep
  /** The steps this first run has. */
  steps: OnboardingStep[]
  title: string
  description: string
  children: ReactNode
  actions?: ReactNode
  /** Why the last way on failed, above the way back and on. */
  notice?: ReactNode
}) {
  return (
    <div className="flex w-full max-w-lg min-w-0 shrink-0 flex-col gap-4 py-8">
      <ol aria-label="Setup steps" className="flex gap-4 px-8 text-xs">
        {steps.map((candidate) => (
          <li
            key={candidate}
            aria-current={candidate === step ? 'step' : undefined}
            className={candidate === step ? 'font-medium text-foreground' : 'text-muted-foreground'}
          >
            {stepName[candidate]}
          </li>
        ))}
      </ol>
      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto px-8">
        <div className="my-auto flex flex-col gap-6 py-2">
          <div className="flex flex-col gap-1">
            <h1
              tabIndex={-1}
              // ui-check-ignore bare-outline-none: only a step change focuses the heading, to announce the step
              className="text-title font-medium text-balance text-foreground outline-none"
            >
              {title}
            </h1>
            <p className="text-sm text-muted-foreground">{description}</p>
          </div>
          {children}
        </div>
      </div>
      {notice ? <div className="px-8">{notice}</div> : null}
      {actions ? <footer className="flex items-center justify-between gap-2 px-8">{actions}</footer> : null}
    </div>
  )
}
