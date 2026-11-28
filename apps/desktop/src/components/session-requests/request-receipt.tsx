import type { RequestReceiptView } from './request-view'
import type { ReactNode } from 'react'

const statusLabel: Record<RequestReceiptView['status'], string> = {
  resolved: 'Resolved',
  cancelled: 'Cancelled',
  expired: 'No longer answerable',
  sent: 'Answer sent · Delivery unconfirmed'
}

/** What remains in the timeline once a Request is settled. */
export function RequestReceipt({ receipt, answers }: { receipt: RequestReceiptView; answers?: ReactNode }) {
  return (
    <div data-slot="request-receipt" className="flex flex-col gap-0.5 border-l pl-3 text-xs text-chat-foreground-faint">
      <span className="text-chat-foreground">{receipt.title}</span>
      {receipt.detail && <span className="font-mono break-all">{receipt.detail}</span>}
      {receipt.answers.map((answer) => (
        <span key={answer}>→ {answer}</span>
      ))}
      {answers}
      {receipt.deliveryUncertain && receipt.status !== 'sent' ? (
        <span>The answer may not have reached the provider.</span>
      ) : null}
      <span className="tabular-nums">
        {[statusLabel[receipt.status], receipt.timeLabel].filter(Boolean).join(' · ')}
      </span>
    </div>
  )
}

export function RequestReceiptAnswer({ children }: { children: ReactNode }) {
  return <div>→ {children}</div>
}
