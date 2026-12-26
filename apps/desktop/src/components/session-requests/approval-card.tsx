import { ActivityMark } from '@/components/ui/activity-mark'
import { ChevronRightMdIcon } from '@/components/ui/icons'
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { RowButton } from '@/components/ui/row-button'
import { PendingIcon } from '@/components/ui/pending-icon'
import { cn } from '@/lib/class-names'
import { RequestCardFrame, useCanRespond } from './request-card-frame'
import type { ApprovalRequestView } from './request-view'

type ApprovalCardProps = {
  request: ApprovalRequestView
  /** The option being sent, while the answer is on its way. */
  submittingOptionId?: string
  defaultDetailsOpen?: boolean
  onChoose?: (optionId: string) => void
}

/** An approval the agent waits on, shown in the composer dock until answered. */
export function ApprovalCard({ request, submittingOptionId, defaultDetailsOpen = false, onChoose }: ApprovalCardProps) {
  const [detailsOpen, setDetailsOpen] = useState(defaultDetailsOpen)
  const canRespond = useCanRespond()
  const busy = submittingOptionId !== undefined
  // The buttons carry labels only, as in the design; what each option does is in Details.
  const described = request.options.filter((option) => option.detail)

  return (
    <RequestCardFrame
      label="Approval request"
      icon={<ActivityMark state="needs-approval" />}
      title={request.title}
      busy={busy}
    >
      <div className="flex max-h-72 flex-col gap-2 overflow-y-auto px-4 pt-2 text-sm text-muted-foreground">
        {request.subject &&
          (request.subjectIsCommand ? (
            <pre className="surface-inset px-3 py-2 font-mono text-chat-code whitespace-pre-wrap text-chat-code-foreground">
              {request.subject}
            </pre>
          ) : (
            <p className="break-all">{request.subject}</p>
          ))}
        {request.reason && (
          <p>
            <span className="text-foreground">Reason: </span>
            {request.reason}
          </p>
        )}
        {request.access && (
          <p>
            <span className="text-foreground">Needs access to: </span>
            <span className="font-mono text-chat-code wrap-anywhere">{request.access}</span>
          </p>
        )}
        {(request.details || described.length > 0) && (
          <div className="flex flex-col">
            <RowButton
              aria-expanded={detailsOpen}
              onClick={() => setDetailsOpen((value) => !value)}
              className="-mx-1.5 min-h-control-sm w-auto justify-between px-1.5 hover:text-foreground"
            >
              Details
              <ChevronRightMdIcon
                aria-hidden="true"
                className={cn(
                  'size-3.5 transition-transform motion-reduce:transition-none',
                  detailsOpen && 'rotate-90'
                )}
              />
            </RowButton>
            {detailsOpen && described.length > 0 && (
              <dl className="flex flex-col gap-1 pt-1">
                {described.map((option) => (
                  <div key={option.id}>
                    <dt className="inline text-foreground">{option.label}: </dt>
                    <dd className="inline">{option.detail}</dd>
                  </div>
                ))}
              </dl>
            )}
            {detailsOpen && request.details && (
              <pre className="surface-inset mt-1 px-3 py-2 font-mono text-chat-code whitespace-pre-wrap wrap-anywhere">
                {request.details}
              </pre>
            )}
          </div>
        )}
      </div>
      <div data-slot="request-options" className="flex flex-wrap gap-2 px-4 pt-3 pb-4">
        {request.options.map((option, index) => {
          const sending = option.id === submittingOptionId
          return (
            <Button
              key={option.id}
              aria-label={option.label}
              aria-description={option.detail}
              variant={index === 0 ? 'default' : 'outline'}
              disabled={busy || !canRespond}
              onClick={() => onChoose?.(option.id)}
            >
              {sending && <PendingIcon />}
              {option.label}
            </Button>
          )
        })}
      </div>
    </RequestCardFrame>
  )
}
