import { childRequestTitle } from '@/components/session-timeline/child-work-wording'
import type { ApprovalRequest } from '@/generated/contracts'
import type { ApprovalRequestView, RequestReceiptView } from '@/components/session-requests/request-view'
export function approvalView(request: ApprovalRequest): ApprovalRequestView {
  return {
    title: requestTitle(request),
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
    detail: request.subject || undefined,
    answers: selected ? [selected.label] : [],
    status: request.status === 'resolved' ? 'resolved' : request.status === 'cancelled' ? 'cancelled' : 'expired',
    deliveryUncertain: request.uncertain
  }
}

/** The timeline's one-line mark names the Request and what it is about, as the card does. */
export function awaitingTitle(request: ApprovalRequest) {
  return [requestTitle(request), request.subject].filter(Boolean).join(' ')
}

/** A child's Request names the child: "Ping: Run this command?" (GEN-68). */
function requestTitle(request: ApprovalRequest) {
  return request.childTitle ? childRequestTitle(request.childTitle, request.title) : request.title
}
