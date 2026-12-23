import type { RequestReceiptView } from './request-view'
import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/class-names'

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
      {receipt.detail && <ReceiptDetail text={receipt.detail} />}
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

function ReceiptDetail({ text }: { text: string }) {
  const body = useRef<HTMLPreElement>(null)
  const [expanded, setExpanded] = useState(false)
  const [overflows, setOverflows] = useState(false)

  useLayoutEffect(() => {
    const node = body.current
    if (!node || expanded) return
    const measure = () => setOverflows(node.scrollHeight > node.clientHeight + 1)
    measure()
    if (typeof ResizeObserver === 'undefined') return
    const observer = new ResizeObserver(measure)
    observer.observe(node)
    return () => observer.disconnect()
  }, [text, expanded])

  return (
    <>
      <pre
        ref={body}
        tabIndex={expanded ? 0 : undefined}
        className={cn(
          'font-mono wrap-anywhere whitespace-pre-wrap',
          expanded ? 'max-h-64 overflow-y-auto' : 'max-h-12 overflow-clip',
          !expanded && overflows && 'mask-b-from-60%'
        )}
      >
        {text}
      </pre>
      {overflows && (
        <Button
          variant="ghost"
          size="xs"
          className="-ml-2 self-start"
          aria-expanded={expanded}
          onClick={() => setExpanded((value) => !value)}
        >
          {expanded ? 'Show less' : 'Show full details'}
        </Button>
      )}
    </>
  )
}
