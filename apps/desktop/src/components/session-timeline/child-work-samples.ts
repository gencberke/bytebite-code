// Fixed data for the pending GEN-68 child work fixtures: one Codex, one Claude Code and one
// Antigravity subagent, in the shapes the findings observed (docs/reference/m2-provider-subagents-findings.md).
import type { ApprovalRequestView } from '@/components/session-requests/request-view'
import type { ChildWorkView } from './child-work-view'
import type { AssistantMessageView, ToolRunView, TurnBarView, UserMessageView } from './timeline-view'

// Codex: a child thread with its own Items; the title comes from its agent path (/root/ping).
const ping = {
  id: 'ping',
  title: 'Ping',
  brief: 'Run `cargo test -p sphyrna-queue` and report which tests fail, with the first assertion of each.'
} as const

// Claude Code: an Explore agent; its frames name the launching call.
const explore = {
  id: 'explore',
  role: 'Explore',
  title: "Find the reader's error path",
  brief:
    'Find where the PTY reader handles a read error and whether it resumes afterwards. Report file and line, no edits.'
} as const

// Antigravity: an invoke_subagent call; only its tool calls arrive, under its id prefix.
const researcher = {
  id: 'researcher',
  role: 'Researcher',
  title: 'Survey the queue tests',
  brief: 'List the queue crate tests and say which ones cover pausing.'
} as const

const antigravityUnreported = { providerName: 'Antigravity', facts: ['messages', 'outcome'] } as const

export const childWork = {
  pingRunning: { ...ping, state: 'running', elapsedLabel: '38s', progress: 'Running cargo test' },
  pingWaiting: { ...ping, state: 'waiting', waitingFor: 'approval', elapsedLabel: '52s' },
  pingCompleted: {
    ...ping,
    state: 'completed',
    elapsedLabel: '1m 12s',
    result:
      'Two of the sixteen queue tests fail. `pause_holds_head` expects Held and finds Running; `resume_after_restart` finds the queue empty.',
    usageLabel: 'GPT-6 Luna'
  },
  pingFailed: {
    ...ping,
    state: 'failed',
    elapsedLabel: '9s',
    failure: 'The subagent stopped: You have hit your usage limit. Try again at 7:20 PM.'
  },
  pingStopped: { ...ping, state: 'stopped', elapsedLabel: '21s' },
  pingUnknown: { ...ping, state: 'unknown', elapsedLabel: '40s' },
  exploreRunning: {
    ...explore,
    state: 'running',
    elapsedLabel: '1m 4s',
    progress: 'Reading src/pty/reader.ts'
  },
  exploreBackground: {
    ...explore,
    state: 'running',
    background: true,
    elapsedLabel: '3m 40s',
    progress: 'Searching for resume'
  },
  exploreCompleted: {
    ...explore,
    state: 'completed',
    elapsedLabel: '4m 2s',
    result:
      'src/pty/reader.ts:88 logs the error and returns from the loop; nothing restarts it. resume() exists at line 131 but no caller uses it after an error.',
    usageLabel: 'Haiku 5.5 · 18k tokens'
  },
  researcherRunning: {
    ...researcher,
    state: 'running',
    elapsedLabel: '24s',
    progress: 'Listing crates/sphyrna-queue/tests',
    unreported: antigravityUnreported
  },
  researcherEnded: { ...researcher, state: 'ended', unreported: antigravityUnreported },
  researcherFailed: {
    ...researcher,
    state: 'failed',
    elapsedLabel: '2s',
    failure: 'invoke_subagent: subagent type "Researcher" is not available in this workspace.'
  },
  /** A delegated child on another provider (GEN-69): the same entry with the provider's mark. */
  delegatedReview: {
    id: 'review',
    role: 'Task',
    title: 'Review the queue change',
    state: 'running',
    elapsedLabel: '2m 15s',
    progress: 'Reading crates/sphyrna-queue/src/pause.rs',
    brief: 'Review the pause and resume change on this branch for missed restart cases. Report findings only.',
    provider: { name: 'Claude Code', mark: 'claude' }
  }
} satisfies Record<string, ChildWorkView>

/** Codex's child Items: its command, then its reply. */
export const pingActivity = {
  running: {
    summary: 'Running a command',
    live: true,
    calls: [
      {
        id: 'test',
        kind: 'command',
        verb: 'Running',
        target: 'cargo test -p sphyrna-queue',
        status: 'running',
        command: 'cargo test -p sphyrna-queue'
      }
    ]
  },
  waiting: {
    summary: 'Waiting to run a command',
    live: true,
    calls: [
      {
        id: 'test',
        kind: 'command',
        verb: 'Waiting to run',
        target: 'cargo test -p sphyrna-queue',
        status: 'running',
        command: 'cargo test -p sphyrna-queue'
      }
    ]
  },
  done: {
    summary: 'Ran 1 command',
    live: false,
    calls: [
      {
        id: 'test',
        kind: 'command',
        verb: 'Ran',
        target: 'cargo test -p sphyrna-queue',
        status: 'failed',
        exitCode: 101,
        durationLabel: '41s',
        command: 'cargo test -p sphyrna-queue',
        output:
          'test pause_holds_head ... FAILED\ntest resume_after_restart ... FAILED\n\ntest result: FAILED. 14 passed; 2 failed'
      }
    ]
  }
} satisfies Record<string, ToolRunView>

/** Claude Code's child frames: reads and searches, then its forwarded text. */
export const exploreActivity = {
  running: {
    summary: 'Read 2 files, reading a file',
    live: true,
    calls: [
      { id: 'r1', kind: 'read', verb: 'Read', target: 'src/pty/mod.rs', status: 'succeeded' },
      { id: 's1', kind: 'search', verb: 'Searched', target: 'read error', status: 'succeeded' },
      { id: 'r2', kind: 'read', verb: 'Reading', target: 'src/pty/reader.ts', status: 'running' }
    ]
  },
  done: {
    summary: 'Read 3 files, searched twice',
    live: false,
    calls: [
      { id: 'r1', kind: 'read', verb: 'Read', target: 'src/pty/mod.rs', status: 'succeeded' },
      { id: 's1', kind: 'search', verb: 'Searched', target: 'read error', status: 'succeeded' },
      { id: 'r2', kind: 'read', verb: 'Read', target: 'src/pty/reader.ts', status: 'succeeded' },
      { id: 's2', kind: 'search', verb: 'Searched', target: 'resume(', status: 'succeeded' },
      { id: 'r3', kind: 'read', verb: 'Read', target: 'src/pty/backpressure.ts', status: 'succeeded' }
    ]
  }
} satisfies Record<string, ToolRunView>

export const exploreText =
  'The loop at reader.ts:88 returns on the first error. Checking whether anything calls resume().'

/** Antigravity's prefixed calls, the only work the child reports. */
export const researcherActivity = {
  running: {
    summary: 'Listed 1 folder, reading a file',
    live: true,
    calls: [
      { id: 'l1', kind: 'list', verb: 'Listed', target: 'crates/sphyrna-queue/tests', status: 'succeeded' },
      { id: 'r1', kind: 'read', verb: 'Reading', target: 'tests/pause.rs', status: 'running' }
    ]
  },
  done: {
    summary: 'Listed 1 folder, read 2 files',
    live: false,
    calls: [
      { id: 'l1', kind: 'list', verb: 'Listed', target: 'crates/sphyrna-queue/tests', status: 'succeeded' },
      { id: 'r1', kind: 'read', verb: 'Read', target: 'tests/pause.rs', status: 'succeeded' },
      { id: 'r2', kind: 'read', verb: 'Read', target: 'tests/restart.rs', status: 'succeeded' }
    ]
  }
} satisfies Record<string, ToolRunView>

export const childApproval: ApprovalRequestView = {
  title: 'Run this command?',
  subject: 'cargo test -p sphyrna-queue',
  subjectIsCommand: true,
  options: [
    { id: 'accept', label: 'Run once' },
    { id: 'acceptForSession', label: 'Always allow in this Session' },
    { id: 'decline', label: 'Decline' }
  ]
}

export const parentPrompts = {
  codex: {
    text: 'Start a subagent to run the queue tests, wait for it and tell me what failed.',
    timeLabel: '4:12 PM',
    delivery: 'sent'
  },
  claude: {
    text: 'Have an agent find how the PTY reader handles read errors. Keep going on the docs meanwhile.',
    timeLabel: '4:20 PM',
    delivery: 'sent'
  },
  antigravity: {
    text: 'Use a subagent to survey the queue tests and summarize what covers pausing.',
    timeLabel: '4:31 PM',
    delivery: 'sent'
  },
  several: {
    text: 'Split the review: one subagent per crate (queue, engine, codex). Summarize their findings.',
    timeLabel: '4:40 PM',
    delivery: 'sent'
  }
} satisfies Record<string, UserMessageView>

export const parentBars = {
  working: { status: 'working', durationLabel: '46s' },
  waiting: { status: 'working', durationLabel: '1m 3s' },
  codexSettled: { status: 'completed', durationLabel: '1m 31s', model: 'GPT-6 Luna', tokensLabel: '24k tokens' },
  claudeSettled: { status: 'completed', durationLabel: '38s', model: 'Haiku 5.5', tokensLabel: '9k tokens' },
  originWorking: { status: 'working', durationLabel: '6s' },
  originSettled: { status: 'completed', durationLabel: '12s', model: 'Haiku 5.5', tokensLabel: '6k tokens' },
  antigravitySettled: { status: 'completed', durationLabel: '52s', model: 'Gemini 4 Hydrogen' },
  severalWorking: { status: 'working', durationLabel: '2m 8s' },
  severalSettled: { status: 'completed', durationLabel: '3m 40s', model: 'GPT-6 Luna', tokensLabel: '61k tokens' }
} satisfies Record<string, TurnBarView>

export const parentAnswers = {
  codex: {
    text: 'Two queue tests fail. `pause_holds_head` expects the head to be held and finds it running, and `resume_after_restart` finds the queue empty after a restart.',
    timeLabel: '4:13 PM'
  },
  claude: {
    text: 'An Explore agent is looking into the reader in the background. Meanwhile I updated the docs section on backpressure.',
    timeLabel: '4:21 PM'
  },
  origin: {
    text: 'The agent found the cause: the reader returns on its first error at `src/pty/reader.ts:88` and nothing calls `resume()` afterwards. Want me to restart the loop there?',
    timeLabel: '4:25 PM'
  },
  antigravity: {
    text: 'Two tests cover pausing: `pause_holds_head` and `pause_survives_restart`, both in `tests/pause.rs`.',
    timeLabel: '4:32 PM'
  },
  several: {
    text: 'Queue: two restart cases are missed. Engine: no findings. Codex: the subagent failed on a usage limit, so that crate is not reviewed.',
    timeLabel: '4:44 PM'
  }
} satisfies Record<string, AssistantMessageView>

/** Three children launched together on Codex, for the group states. */
export const severalLive: ChildWorkView[] = [
  { id: 'queue', title: 'Queue', state: 'waiting', waitingFor: 'approval', elapsedLabel: '1m 2s' },
  { id: 'engine', title: 'Engine', state: 'running', elapsedLabel: '1m 2s', progress: 'Reading src/turn.rs' },
  { id: 'codex', title: 'Codex', state: 'completed', elapsedLabel: '48s', result: 'No findings.' }
]

export const severalSettled: ChildWorkView[] = [
  {
    id: 'queue',
    title: 'Queue',
    state: 'completed',
    elapsedLabel: '2m 40s',
    result: 'Two restart cases are missed.'
  },
  { id: 'engine', title: 'Engine', state: 'completed', elapsedLabel: '1m 55s', result: 'No findings.' },
  {
    id: 'codex',
    title: 'Codex',
    state: 'failed',
    elapsedLabel: '9s',
    failure: 'The subagent stopped: You have hit your usage limit. Try again at 7:20 PM.'
  }
]

/** The parent's own work beside a background child. */
export const parentDocsRun: ToolRunView = {
  summary: 'Read 1 file, edited 1 file',
  live: false,
  calls: [
    { id: 'd1', kind: 'read', verb: 'Read', target: 'docs/backpressure.md', status: 'succeeded' },
    { id: 'd2', kind: 'edit', verb: 'Edited', target: 'docs/backpressure.md', status: 'succeeded' }
  ]
}
