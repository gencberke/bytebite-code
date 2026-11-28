// View types for Request composites (approvals and questions). Option ids are the
// provider's own and pass through unchanged; these types only describe what is shown.

export type RequestOptionView = {
  id: string
  label: string
  detail?: string
}

export type ApprovalRequestView = {
  /** "Allow Edit?", "Run npm test?" */
  title: string
  /** The command or path the request is about, shown first. */
  subject?: string
  subjectIsCommand?: boolean
  reason?: string
  /** A path or scope the agent needs access to. */
  access?: string
  /** Raw tool input, folded under Details. */
  details?: string
  /** In the provider's order; the first is the primary action. */
  options: RequestOptionView[]
}

export type QuestionOptionView = {
  id: string
  label: string
  description?: string
}

export type QuestionView = {
  id: string
  /** Short tab label when a Request asks several questions. */
  header?: string
  prompt: string
  options: QuestionOptionView[]
  multiSelect: boolean
  allowFreeText: boolean
  /** The question may be skipped without an answer. */
  optional: boolean
}

export type QuestionAnswer = {
  questionId: string
  optionIds: string[]
  text: string
}

export type RequestReceiptView = {
  title: string
  detail?: string
  /** One line per answer, already worded: "Allowed for this session", "Blue". */
  answers: string[]
  status: 'resolved' | 'cancelled' | 'expired' | 'sent'
  /** Absent when the time the Request settled is not known. */
  timeLabel?: string
  /** The answer may or may not have reached the provider; it is never sent again. */
  deliveryUncertain?: boolean
}
