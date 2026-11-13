import { ChevronRight, Loader2, ShieldQuestion } from 'lucide-react'
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/class-names'
import { RequestCardFrame } from './request-card-frame'
import type { ApprovalRequestView } from './request-view'

type ApprovalCardProps = {
  request: ApprovalRequestView
  /** The option being sent, while the answer is on its way. */
  submittingOptionId?: string
  defaultDetailsOpen?: boolean
  onChoose?: (optionId: string) => void
  onCancel?: () => void
}

/** An approval the agent waits on, shown in the composer dock until answered. */
export function ApprovalCard({
  request,
  submittingOptionId,
  defaultDetailsOpen = false,
  onChoose,
  onCancel
}: ApprovalCardProps) {
  const [detailsOpen, setDetailsOpen] = useState(defaultDetailsOpen)
  const busy = submittingOptionId !== undefined
  // The buttons carry labels only, as in the design; what each option does is in Details.
  const described = request.options.filter((option) => option.detail)

  return (
    <RequestCardFrame
      label="Approval request"
      icon={<ShieldQuestion aria-hidden="true" className="size-4" />}
      title={request.title}
      onCancel={onCancel}
      busy={busy}
    >
      <div className="flex max-h-72 flex-col gap-2 overflow-y-auto px-4 pt-2 text-sm text-muted-foreground">
        {request.subject &&
          (request.subjectIsCommand ? (
            <pre className="rounded-md border border-chat-code-border bg-chat-code-surface px-2.5 py-1.5 font-mono text-chat-code whitespace-pre-wrap text-chat-code-foreground">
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
            <span className="font-mono text-chat-code break-all">{request.access}</span>
          </p>
        )}
        {(request.details || described.length > 0) && (
          <div className="flex flex-col">
            <button
              type="button"
              aria-expanded={detailsOpen}
              onClick={() => setDetailsOpen((value) => !value)}
              className="-mx-1 flex items-center justify-between rounded-md px-1 py-1 text-left hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
            >
              Details
              <ChevronRight
                aria-hidden="true"
                className={cn(
                  'size-3.5 transition-transform motion-reduce:transition-none',
                  detailsOpen && 'rotate-90'
                )}
              />
            </button>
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
              <pre className="pt-1 font-mono text-chat-code whitespace-pre-wrap break-all">{request.details}</pre>
            )}
          </div>
        )}
      </div>
      <div className="flex flex-wrap gap-2 px-4 pt-3 pb-3">
        {request.options.map((option, index) => {
          const sending = option.id === submittingOptionId
          return (
            <Button
              key={option.id}
              aria-label={option.label}
              aria-description={option.detail}
              size="sm"
              variant={index === 0 ? 'default' : 'outline'}
              disabled={busy}
              onClick={() => onChoose?.(option.id)}
            >
              {sending && <Loader2 className="size-4 animate-spin motion-reduce:animate-none" />}
              {option.label}
            </Button>
          )
        })}
      </div>
    </RequestCardFrame>
  )
}
