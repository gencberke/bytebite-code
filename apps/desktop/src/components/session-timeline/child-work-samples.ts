// Fixed data for the pending GEN-68 child work fixtures: one Codex, one Claude Code and one
// Antigravity subagent, in the shapes the findings observed (docs/reference/m2-provider-subagents-findings.md).
import type { ApprovalRequestView } from '@/components/session-requests/request-view'
import type { ChildWorkView } from './child-work-view'
import type { AssistantMessageView, TaskListView, ToolRunView, TurnBarView, UserMessageView } from './timeline-view'

// Codex: a child thread with its own Items; the title comes from its agent path (/root/ping).
const ping = {
  id: 'ping',
  title: 'Ping',
  brief: 'Run `cargo test -p bytebite-code-queue` and report which tests fail, with the first assertion of each.'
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
    model: 'GPT-6 Luna'
  },
  pingFailed: {
    ...ping,
    state: 'failed',
    elapsedLabel: '9s',
    failure: 'The subagent stopped: You have hit your usage limit. Try again at 7:20 PM.'
  },
  pingStopped: { ...ping, state: 'stopped', elapsedLabel: '21s' },
  pingUnknown: { ...ping, state: 'unknown', lostAt: 'restart', elapsedLabel: '40s' },
  pingReopened: {
    ...ping,
    state: 'running',
    elapsedLabel: '1m 40s',
    progress: 'Running cargo test -p bytebite-code-engine'
  },
  pingLongNarrow: {
    ...ping,
    title: 'Check every restart path of the queue against the spec and list the ones without a test',
    state: 'running',
    elapsedLabel: '2m 4s',
    progress: 'Reading crates/bytebite-code-queue/tests/restart_after_pause_with_held_head.rs'
  },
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
  exploreStopping: { ...explore, state: 'running', background: true, stop: 'sent', elapsedLabel: '3m 52s' },
  exploreStopUnconfirmed: {
    ...explore,
    state: 'running',
    background: true,
    stop: 'unconfirmed',
    elapsedLabel: '3m 58s'
  },
  exploreAsking: { ...explore, state: 'waiting', waitingFor: 'answer', elapsedLabel: '1m 10s' },
  /** Launched from inside the Explore agent: a child of a child. */
  exploreNested: {
    id: 'explore-nested',
    role: 'general-purpose',
    title: 'Trace callers of resume()',
    state: 'completed',
    elapsedLabel: '48s',
    brief: 'List every caller of resume() in src/pty and say whether any runs after an error.',
    result: 'One caller, `Backpressure::drain` at backpressure.ts:40; it never runs after an error.'
  },
  exploreCompleted: {
    ...explore,
    state: 'completed',
    elapsedLabel: '4m 2s',
    result:
      'src/pty/reader.ts:88 logs the error and returns from the loop; nothing restarts it. resume() exists at line 131 but no caller uses it after an error.',
    model: 'Haiku 5.5',
    tokensLabel: '18k tokens'
  },
  researcherRunning: {
    ...researcher,
    state: 'running',
    elapsedLabel: '24s',
    progress: 'Reading tests/pause.rs',
    unreported: antigravityUnreported
  },
  researcherEnded: { ...researcher, state: 'ended', unreported: antigravityUnreported },
  researcherFailed: {
    ...researcher,
    state: 'failed',
    elapsedLabel: '2s',
    failure: 'invoke_subagent: subagent type "Researcher" is not available in this workspace.'
  },
  /**
   * A delegated child on another provider (GEN-69): the same entry with the provider's mark, named
   * by its title alone, with its model id and effort (owner, 2026-12-07).
   */
  delegatedReview: {
    id: 'review',
    delegated: true,
    title: 'Review the queue change',
    state: 'running',
    elapsedLabel: '2m 15s',
    progress: 'Reading crates/bytebite-code-queue/src/pause.rs',
    brief: 'Review the pause and resume change on this branch for missed restart cases. Report findings only.',
    model: 'claude-opus-5-5',
    effortLabel: 'High'
  },
  delegatedLongNarrow: {
    id: 'review-long',
    delegated: true,
    title: 'Review the pause and resume change for missed restart cases',
    state: 'running',
    elapsedLabel: '2m 15s',
    progress: 'Reading crates/bytebite-code-queue/src/pause_and_resume_after_restart.rs'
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
        target: 'cargo test -p bytebite-code-queue',
        status: 'running',
        command: 'cargo test -p bytebite-code-queue'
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
        target: 'cargo test -p bytebite-code-queue',
        status: 'running',
        command: 'cargo test -p bytebite-code-queue'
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
        target: 'cargo test -p bytebite-code-queue',
        status: 'failed',
        exitCode: 101,
        durationLabel: '41s',
        command: 'cargo test -p bytebite-code-queue',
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

/** The delegated review's own calls, matching its progress. */
export const reviewActivity: ToolRunView = {
  summary: 'Read 1 file, reading a file',
  live: true,
  calls: [
    { id: 'v1', kind: 'read', verb: 'Read', target: 'crates/bytebite-code-queue/src/lib.rs', status: 'succeeded' },
    { id: 'v2', kind: 'read', verb: 'Reading', target: 'crates/bytebite-code-queue/src/pause.rs', status: 'running' }
  ]
}

/** Ping's second round, after the parent sent it new work. */
export const pingFollowUp = {
  input: 'Now run `cargo test -p bytebite-code-engine` the same way.',
  run: {
    summary: 'Running a command',
    live: true,
    calls: [
      {
        id: 'engine-test',
        kind: 'command',
        verb: 'Running',
        target: 'cargo test -p bytebite-code-engine',
        status: 'running',
        command: 'cargo test -p bytebite-code-engine'
      }
    ]
  } satisfies ToolRunView
}

export const exploreText =
  'The loop at reader.ts:88 returns on the first error. Checking whether anything calls resume().'

/** Antigravity's prefixed calls, the only work the child reports. */
export const researcherActivity = {
  running: {
    summary: 'Listed 1 folder, reading a file',
    live: true,
    calls: [
      { id: 'l1', kind: 'list', verb: 'Listed', target: 'crates/bytebite-code-queue/tests', status: 'succeeded' },
      { id: 'r1', kind: 'read', verb: 'Reading', target: 'tests/pause.rs', status: 'running' }
    ]
  },
  done: {
    summary: 'Listed 1 folder, read 2 files',
    live: false,
    calls: [
      { id: 'l1', kind: 'list', verb: 'Listed', target: 'crates/bytebite-code-queue/tests', status: 'succeeded' },
      { id: 'r1', kind: 'read', verb: 'Read', target: 'tests/pause.rs', status: 'succeeded' },
      { id: 'r2', kind: 'read', verb: 'Read', target: 'tests/restart.rs', status: 'succeeded' }
    ]
  }
} satisfies Record<string, ToolRunView>

export const childApproval: ApprovalRequestView = {
  title: 'Run this command?',
  subject: 'cargo test -p bytebite-code-queue',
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
  delegated: {
    text: 'Have Claude Code review the queue change for missed restart cases while you update the docs.',
    timeLabel: '4:52 PM',
    delivery: 'sent'
  },
  several: {
    text: 'Split the review: one subagent per crate (queue, engine, runtime). Summarize their findings.',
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
    text: 'Queue: two restart cases are missed. Engine: no findings. Runtime: the subagent failed on a usage limit, so that crate is not reviewed.',
    timeLabel: '4:44 PM'
  }
} satisfies Record<string, AssistantMessageView>

/** A Turn that ended while the agents it launched, and so its current step, are still at work. */
export const afterTurn = {
  children: [
    { id: 'queue', title: 'Queue crate', state: 'running', elapsedLabel: '1m 43s', progress: 'Reading src/queue.rs' },
    { id: 'engine', title: 'Engine crate', state: 'running', elapsedLabel: '1m 42s', progress: 'Reading src/turn.rs' },
    { id: 'runtime', title: 'Runtime crate', state: 'running', elapsedLabel: '1m 42s', progress: 'Running cargo test' }
  ] satisfies ChildWorkView[],
  answer: {
    text: 'Three agents are reviewing the crates. I will summarize their findings when they finish.',
    timeLabel: '4:42 PM'
  } satisfies AssistantMessageView,
  tasks: {
    tasks: [
      { id: 'merge', text: 'Merge the queue branch', status: 'done' },
      { id: 'review', text: 'Review each crate with an agent', status: 'in-progress' },
      { id: 'fix', text: 'Fix the confirmed findings', status: 'pending' }
    ]
  } satisfies TaskListView
}

/** Three children launched together on Codex, for the group states. */
export const severalLive: ChildWorkView[] = [
  { id: 'queue', title: 'Queue crate', state: 'waiting', waitingFor: 'approval', elapsedLabel: '1m 2s' },
  { id: 'engine', title: 'Engine crate', state: 'running', elapsedLabel: '1m 2s', progress: 'Reading src/turn.rs' },
  { id: 'runtime', title: 'Runtime crate', state: 'completed', elapsedLabel: '48s', result: 'No findings.' }
]

export const severalSettled: ChildWorkView[] = [
  {
    id: 'queue',
    title: 'Queue crate',
    state: 'completed',
    elapsedLabel: '2m 40s',
    result: 'Two restart cases are missed.'
  },
  { id: 'engine', title: 'Engine crate', state: 'completed', elapsedLabel: '1m 55s', result: 'No findings.' },
  {
    id: 'runtime',
    title: 'Runtime crate',
    state: 'failed',
    elapsedLabel: '9s',
    failure: 'The subagent stopped: You have hit your usage limit. Try again at 7:20 PM.'
  }
]

/**
 * Three delegated tasks delivered by one Turn (GEN-69, pending): two on Claude Code and one on
 * Codex; one failed and one has a long title.
 */
export const deliveredTasks: (ChildWorkView & { provider: 'claude' | 'codex' })[] = [
  {
    id: 'review-queue',
    delegated: true,
    provider: 'claude',
    title: 'Review the queue change',
    state: 'completed',
    elapsedLabel: '4m 2s',
    result: 'Two restart cases are missed: a held head after a restart, and a resume while the queue is empty.',
    model: 'claude-opus-5-5',
    effortLabel: 'High'
  },
  {
    id: 'engine-tests',
    delegated: true,
    provider: 'codex',
    title: 'Run the engine tests against the pause and resume branch and list every failure with its first assertion',
    state: 'completed',
    elapsedLabel: '6m 18s',
    result: 'All 281 engine tests pass on the branch.',
    model: 'gpt-6-luna',
    effortLabel: 'Medium'
  },
  {
    id: 'review-runtime',
    delegated: true,
    provider: 'claude',
    title: 'Check the runtime crate for missed restart cases',
    state: 'failed',
    elapsedLabel: '9s',
    failure: 'You have hit your usage limit. Try again at 7:20 PM.',
    model: 'claude-opus-5-5',
    effortLabel: 'High'
  }
]

export const deliveryConversation = {
  prompt: {
    text: 'Delegate three checks of the pause and resume change: review the queue crate, run the engine tests, and review the runtime crate. Tell me what they find.',
    timeLabel: '5:02 PM',
    delivery: 'sent'
  } satisfies UserMessageView,
  launchBar: {
    status: 'completed',
    durationLabel: '18s',
    model: 'GPT-6 Luna',
    tokensLabel: '7k tokens'
  } satisfies TurnBarView,
  launchAnswer: {
    text: 'I delegated the three checks. Their results come back here as they finish.',
    timeLabel: '5:02 PM'
  } satisfies AssistantMessageView,
  deliveryBar: {
    status: 'completed',
    durationLabel: '24s',
    model: 'GPT-6 Luna',
    tokensLabel: '12k tokens'
  } satisfies TurnBarView,
  deliveryAnswer: {
    text: 'The queue review found two missed restart cases: a held head after a restart, and a resume while the queue is empty. All engine tests pass. The runtime review stopped on a usage limit, so that crate is not reviewed yet; I can run it again after 7:20 PM.',
    timeLabel: '5:09 PM'
  } satisfies AssistantMessageView
}

/** The parent's agent told that its delegated child asked (GEN-69): it answered in its own Turn. */
export const requestNoticeConversation = {
  noticeBar: {
    status: 'completed',
    durationLabel: '6s',
    model: 'GPT-6 Luna',
    tokensLabel: '9k tokens'
  } satisfies TurnBarView,
  noticeAnswer: {
    text: 'The queue review asks to write its findings to docs/review.md. I allowed it, since the task asked for a written report.',
    timeLabel: '5:04 PM'
  } satisfies AssistantMessageView,
  questionAnswer: {
    text: 'The runtime review asked whether to include the test helpers. I answered that it should review production code only.',
    timeLabel: '5:06 PM'
  } satisfies AssistantMessageView
}

/** The parent's own work beside a background child. */
export const parentDocsRun: ToolRunView = {
  summary: 'Read 1 file, edited 1 file',
  live: false,
  calls: [
    { id: 'd1', kind: 'read', verb: 'Read', target: 'docs/backpressure.md', status: 'succeeded' },
    { id: 'd2', kind: 'edit', verb: 'Edited', target: 'docs/backpressure.md', status: 'succeeded' }
  ]
}

// One Turn in which a delegated child reports on the way and ends while its parent works
// (GEN-69), for the lines those events leave.
const eventsChild = {
  id: 'review-events',
  delegated: true,
  title: 'Review the queue change',
  brief:
    'Review the pause and resume change on this branch for missed restart cases. Write the findings to docs/review.md.',
  model: 'claude-opus-5-5',
  effortLabel: 'High'
} satisfies Partial<ChildWorkView>

export const childEvents = {
  prompt: {
    text: 'Have a Claude agent review the queue change while you fix the restart test. Tell me what it finds.',
    timeLabel: '5:02 PM',
    delivery: 'sent'
  } satisfies UserMessageView,
  running: {
    ...eventsChild,
    state: 'running',
    elapsedLabel: '2m 40s',
    progress: 'Reading crates/bytebite-code-queue/src/resume.rs'
  } satisfies ChildWorkView,
  completed: {
    ...eventsChild,
    state: 'completed',
    elapsedLabel: '4m 2s',
    result: 'Two restart cases are missed: a held head after a restart, and a resume while the queue is empty.'
  } satisfies ChildWorkView,
  report: 'Halfway: pause.rs is clean. Looking at resume.rs next, where the held head is released after a restart.',
  workingBar: { status: 'working', durationLabel: '2m 46s' } satisfies TurnBarView,
  settledBar: {
    status: 'completed',
    durationLabel: '4m 31s',
    model: 'GPT-6 Luna',
    tokensLabel: '38k tokens'
  } satisfies TurnBarView,
  readRun: {
    summary: 'Read 2 files',
    live: false,
    calls: [
      { id: 'e1', kind: 'read', verb: 'Read', target: 'crates/bytebite-code-queue/tests/restart.rs', status: 'succeeded' },
      { id: 'e2', kind: 'read', verb: 'Read', target: 'crates/bytebite-code-queue/src/pause.rs', status: 'succeeded' }
    ]
  } satisfies ToolRunView,
  editRun: {
    summary: 'Edited 1 file, ran 1 command',
    live: false,
    calls: [
      { id: 'e3', kind: 'edit', verb: 'Edited', target: 'crates/bytebite-code-queue/tests/restart.rs', status: 'succeeded' },
      { id: 'e4', kind: 'command', verb: 'Ran', target: 'cargo test -p bytebite-code-queue restart', status: 'succeeded' }
    ]
  } satisfies ToolRunView,
  testRun: {
    summary: 'Ran 1 command',
    live: false,
    calls: [{ id: 'e5', kind: 'command', verb: 'Ran', target: 'cargo test -p bytebite-code-queue', status: 'succeeded' }]
  } satisfies ToolRunView,
  answer: {
    text: 'The restart test passes now. The review found two missed cases: a held head after a restart, and a resume while the queue is empty. Its notes are in docs/review.md.',
    timeLabel: '5:07 PM'
  } satisfies AssistantMessageView
}
