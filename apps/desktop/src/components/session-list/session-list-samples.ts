// Fixed data for session list fixtures.
import type { ProjectView, ProviderView, SessionCardView } from './session-list-view'

export const projects = {
  sphyrna: { id: 'sphyrna', name: 'sphyrna', initials: 'SP', color: 'teal' },
  ledger: { id: 'ledger-api', name: 'ledger-api', initials: 'LA', color: 'violet' },
  thesis: { id: 'thesis-notes', name: 'thesis-notes', initials: 'TN', color: 'amber' }
} satisfies Record<string, ProjectView>

export const providers = {
  claude: { name: 'Claude Code', mark: 'claude' },
  codex: { name: 'Codex', mark: 'codex' }
} satisfies Record<string, ProviderView>

const base = {
  unread: false,
  childCount: 0,
  branch: { kind: 'branch', name: 'main' }
} as const

export const sessions = {
  designReference: {
    ...base,
    title: 'Design reference HTML',
    unread: true,
    state: 'done',
    timeLabel: 'now',
    project: projects.sphyrna,
    model: 'Opus 5.5',
    provider: providers.claude,
    preview:
      'The pill is gone: the card is now quiet rows with project and state, title, the latest status and the meta line.'
  },
  engineIpc: {
    ...base,
    title: 'Engine IPC sketch',
    state: 'needs-approval',
    timeLabel: '2m',
    project: projects.sphyrna,
    model: 'GPT-6.1',
    provider: providers.codex,
    preview: 'Wants to run cargo test -p engine protocol::'
  },
  backpressure: {
    ...base,
    title: 'PTY backpressure test',
    unread: true,
    state: 'done',
    timeLabel: '9m',
    project: projects.sphyrna,
    branch: { kind: 'worktree', name: 'engine-spike' },
    model: 'GPT-6.1',
    provider: providers.codex,
    preview: 'The reader now pauses when the buffer passes 64 KiB and resumes below 16 KiB.'
  },
  idempotency: {
    ...base,
    title: 'Add idempotency keys to payments',
    state: 'needs-approval',
    timeLabel: 'now',
    project: projects.ledger,
    branch: { kind: 'branch', name: 'feat/idempotency' },
    childCount: 1,
    model: 'GPT-6.1',
    provider: providers.codex,
    preview: 'Subtask wants to run cargo sqlx migrate info --source migrations'
  },
  idempotencySubtask: {
    ...base,
    title: 'Check pending migrations',
    state: 'needs-approval',
    timeLabel: 'now',
    project: projects.ledger,
    branch: { kind: 'branch', name: 'feat/idempotency' },
    model: 'Sonnet 5.5',
    provider: providers.claude,
    preview: 'Wants to run cargo sqlx migrate info --source migrations'
  },
  flakyTest: {
    ...base,
    title: 'Flaky settlement test',
    state: 'idle',
    timeLabel: '2h',
    project: projects.ledger,
    branch: { kind: 'branch', name: 'feat/idempotency' },
    model: 'Opus 5.5',
    provider: providers.claude,
    preview: 'The test depends on wall-clock time; I replaced it with an injected clock.'
  },
  settlementStates: {
    ...base,
    title: "Map the ledger's settlement states",
    state: 'failed',
    timeLabel: '5h',
    project: projects.ledger,
    branch: { kind: 'branch', name: 'feat/idempotency' },
    model: 'Sonnet 5.5',
    provider: providers.claude,
    preview: 'The turn stopped: the provider process exited with code 1.'
  },
  outline: {
    ...base,
    title: 'Outline chapter 3',
    state: 'error',
    timeLabel: '35m',
    project: projects.thesis,
    model: 'Opus 5.5',
    provider: providers.claude,
    preview:
      "Claude Code couldn't start. Claude Code isn't signed in on this Mac. Run claude in a terminal to sign in, then retry."
  },
  relatedWork: {
    ...base,
    title: 'Related work comparison table',
    state: 'delivery-unconfirmed',
    timeLabel: '50m',
    project: projects.thesis,
    model: 'GPT-6.1',
    provider: providers.codex,
    preview: 'Subtask result saved; Codex may not have received it. Deliver it again from the chat.'
  },
  literature: {
    ...base,
    title: 'Summarize the literature notes',
    state: 'working',
    timeLabel: 'now',
    project: projects.thesis,
    model: 'GPT-6.1',
    provider: providers.codex,
    preview: 'Reading notes/related-work.md'
  },
  question: {
    ...base,
    title: 'Pick a chart library',
    state: 'needs-answer',
    timeLabel: '4m',
    project: projects.sphyrna,
    model: 'Opus 5.5',
    provider: providers.claude,
    preview: 'Which library should the usage page use: a small SVG one or a canvas one?'
  }
} satisfies Record<string, SessionCardView>
