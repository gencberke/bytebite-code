// Fixed data for Request fixtures.
import type { ApprovalRequestView, QuestionView, RequestReceiptView } from './request-view'

export const editApproval: ApprovalRequestView = {
  title: 'Allow edit?',
  subject: 'src/a.ts',
  details: JSON.stringify(
    {
      file_path: 'src/a.ts',
      old_string: '// Demo constant.\nexport const value = 1;',
      new_string: '// Demo constant.\n// Exported so other modules can import it.\nexport const value = 1;'
    },
    null,
    2
  ),
  options: [
    { id: 'allow', label: 'Allow' },
    { id: 'allow-session', label: 'Allow for this session' },
    { id: 'deny', label: 'Decline' }
  ]
}

export const commandApproval: ApprovalRequestView = {
  title: 'Run this command?',
  subject: 'cargo sqlx migrate run --source migrations',
  subjectIsCommand: true,
  reason: 'Apply the new idempotency_keys migration before running the tests.',
  access: '~/code/ledger-api/migrations',
  options: [
    { id: 'approve', label: 'Run once' },
    { id: 'approve-prefix', label: 'Always allow cargo sqlx' },
    { id: 'decline', label: 'Decline' }
  ]
}

/** A provider that explains each option, as Codex does. */
export const describedCommandApproval: ApprovalRequestView = {
  ...commandApproval,
  options: [
    { id: 'approve', label: 'Run once', detail: 'Run this command once with the requested access.' },
    { id: 'approve-turn', label: 'Allow for this turn', detail: 'Allow it again until this turn ends.' },
    { id: 'decline', label: 'Decline', detail: 'Do not run it; the agent may continue.' }
  ]
}

export const colorQuestion: QuestionView = {
  id: 'color',
  header: 'Color',
  prompt: 'Which of the three colors should I use?',
  multiSelect: false,
  allowFreeText: true,
  optional: false,
  options: [
    { id: 'red', label: 'Red', description: 'A warm, high-contrast color.' },
    { id: 'blue', label: 'Blue', description: 'A cool, neutral color.' },
    { id: 'green', label: 'Green', description: 'A natural, calm color.' }
  ]
}

export const scopeQuestion: QuestionView = {
  id: 'scope',
  header: 'Scope',
  prompt: 'Which screens should use the new color?',
  multiSelect: true,
  allowFreeText: false,
  optional: true,
  options: [
    { id: 'sidebar', label: 'Sidebar' },
    { id: 'composer', label: 'Composer' },
    { id: 'settings', label: 'Settings' }
  ]
}

export const receipts = {
  approved: {
    title: 'Allow edit?',
    detail: 'src/a.ts',
    answers: ['Allowed for this session'],
    status: 'resolved',
    timeLabel: '3:54 PM'
  },
  answered: {
    title: 'Which of the three colors should I use?',
    answers: ['Blue'],
    status: 'resolved',
    timeLabel: '3:56 PM'
  },
  cancelled: {
    title: 'Run this command?',
    detail: 'cargo sqlx migrate run --source migrations',
    answers: [],
    status: 'cancelled',
    timeLabel: '4:02 PM'
  },
  expired: {
    title: 'Run this command?',
    detail: 'cargo test -p engine protocol::',
    answers: [],
    status: 'expired',
    timeLabel: '4:10 PM'
  }
} satisfies Record<string, RequestReceiptView>
