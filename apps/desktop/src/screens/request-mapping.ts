import type { ApprovalRequest } from '@/generated/contracts'
import type { ApprovalRequestView, RequestReceiptView } from '@/components/session-requests/request-view'
export function approvalView(request: ApprovalRequest): ApprovalRequestView {
  return {
    title: request.title,
    subject: request.subject,
    subjectIsCommand: request.isCommand,
    reason: request.reason,
    access: request.scope,
    details: request.details,
    options: request.options
  }
}
export function requestReceipt(request: ApprovalRequest): RequestReceiptView {
  const selected = request.options.find((o) => o.id === request.selectedOption)
  return {
    title: request.title,
    detail: request.uncertain
      ? 'Response delivery or resolution is unconfirmed. This response path is no longer live.'
      : request.status === 'resolved'
        ? 'Provider closed the response path. Operation results are shown separately.'
        : request.subject,
    answers: selected ? [`Selected response: ${selected.label}`] : [],
    status: request.status === 'resolved' ? 'resolved' : request.status === 'cancelled' ? 'cancelled' : 'expired',
    timeLabel: ''
  }
}
