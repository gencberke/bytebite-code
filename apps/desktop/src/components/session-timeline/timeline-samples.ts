// Fixed data for session timeline fixtures.
import type {
  AssistantMessageView,
  ReasoningView,
  ToolRunView,
  TurnBarView,
  UserMessageView,
  TaskListView,
  PlanView,
  TonedNoticeView
} from './timeline-view'

export const prompt: UserMessageView = {
  text: 'Run `ls /nope`, then `git log -3`, then read README.md.',
  timeLabel: '1:53 PM',
  delivery: 'sent'
}

export const longPrompt: UserMessageView = {
  text: Array.from(
    { length: 14 },
    (_, index) => `${index + 1}. Check the settlement state machine for case ${index + 1} and note any gaps.`
  ).join('\n'),
  timeLabel: '2:10 PM',
  delivery: 'sent'
}

export const reasoning: ReasoningView = {
  label: 'Thought for 12s',
  text: 'The user wants three steps in order. `ls /nope` will fail, which is expected; I should report it rather than retry. Then `git log -3` and a read of README.md.'
}

export const interimReply: AssistantMessageView = {
  text: "I'll run those commands in the requested order.",
  timeLabel: '1:53 PM'
}

export const answer: AssistantMessageView = {
  text: '`ls /nope` reported that the path does not exist. `git log -3` showed one commit: `9143148` ("Initial demo files"). [README.md](README.md) contains the **Demo** heading and describes a small scratch project.',
  timeLabel: '1:53 PM'
}

export const richAnswer: AssistantMessageView = {
  timeLabel: '2:14 PM',
  text: [
    '## What changed',
    '',
    'The reader now pauses when the buffer passes **64 KiB** and resumes below 16 KiB. See [the reader](src/pty/reader.rs) and the `Backpressure` type.',
    '',
    '- Added a high-water mark',
    '- Added a low-water mark',
    '  - both are configurable',
    '',
    '1. Run the stress test',
    '2. Compare memory before and after',
    '',
    '> The old reader buffered without limit.',
    '',
    '```rust',
    'if buffered > HIGH_WATER {',
    '    reader.pause();',
    '}',
    '```',
    '',
    '```',
    'cargo test -p engine backpressure',
    '```',
    '',
    '| Case | Before | After |',
    '| --- | --- | --- |',
    '| 1 MiB burst | 1.2 GB | 70 MB |',
    '| Slow reader | grows | flat |'
  ].join('\n')
}

export const settledRun: ToolRunView = {
  summary: 'Listed 1 folder, ran 1 command, read 1 file',
  live: false,
  calls: [
    {
      id: 'ls',
      kind: 'list',
      verb: 'Tried to list',
      target: 'nope',
      status: 'failed',
      exitCode: 1,
      durationLabel: '0ms',
      command: 'ls /nope',
      output: 'ls: /nope: No such file or directory'
    },
    {
      id: 'git',
      kind: 'command',
      verb: 'Ran',
      target: 'git log',
      status: 'succeeded',
      exitCode: 0,
      durationLabel: '12ms',
      command: 'git log -3 --oneline',
      output: '9143148 Initial demo files'
    },
    {
      id: 'read',
      kind: 'read',
      verb: 'Read',
      target: 'README.md',
      path: 'README.md',
      status: 'succeeded',
      durationLabel: '1ms'
    }
  ]
}

/** A settled run that explored, edited and checked, as a Codex-shaped Turn does. */
export const editedRun: ToolRunView = {
  summary: 'Ran 2 commands, read 2 files, searched once, edited 2 files',
  live: false,
  calls: [
    {
      id: 'status',
      kind: 'command',
      verb: 'Ran',
      target: 'git status',
      status: 'succeeded',
      exitCode: 0,
      durationLabel: '18ms',
      command: 'git status --short',
      output: ' M README.md'
    },
    { id: 'readme', kind: 'read', verb: 'Read', target: 'README.md', path: 'README.md', status: 'succeeded' },
    {
      id: 'decisions',
      kind: 'read',
      verb: 'Read',
      target: 'docs/decisions.md',
      path: 'docs/decisions.md',
      status: 'succeeded'
    },
    { id: 'grep', kind: 'search', verb: 'Searched', target: 'prepare_wrapper in native.rs', status: 'succeeded' },
    {
      id: 'edit-readme',
      kind: 'edit',
      verb: 'Edited',
      target: 'README.md',
      path: 'README.md',
      status: 'succeeded',
      output: '+4 −0'
    },
    {
      id: 'edit-decisions',
      kind: 'edit',
      verb: 'Edited',
      target: 'docs/decisions.md',
      path: 'docs/decisions.md',
      status: 'succeeded'
    },
    {
      id: 'check',
      kind: 'command',
      verb: 'Ran',
      target: 'pnpm check --quick',
      status: 'succeeded',
      exitCode: 0,
      durationLabel: '41s',
      command: 'pnpm check --quick',
      output: 'All 15 checks passed.'
    }
  ]
}

export const cleanRun: ToolRunView = {
  summary: 'Read 2 files',
  live: false,
  calls: [
    { id: 'a', kind: 'read', verb: 'Read', target: 'package.json', path: 'package.json', status: 'succeeded' },
    { id: 'b', kind: 'read', verb: 'Read', target: 'README.md', path: 'README.md', status: 'succeeded' }
  ]
}

export const liveRun: ToolRunView = {
  summary: 'Ran 1 command, running a command',
  live: true,
  calls: [
    {
      id: 'echo',
      kind: 'command',
      verb: 'Ran',
      target: 'echo',
      status: 'succeeded',
      exitCode: 0,
      durationLabel: '3ms',
      command: 'echo start'
    },
    {
      id: 'sleep',
      kind: 'command',
      verb: 'Running',
      target: 'sleep',
      status: 'running',
      command: 'sleep 20 && echo done'
    }
  ]
}

export const bars = {
  working: { status: 'working', durationLabel: '12s' },
  completed: { status: 'completed', durationLabel: '8s', model: 'GPT-6.1', tokensLabel: '12k tokens' },
  interrupted: { status: 'interrupted', durationLabel: '14s', model: 'Opus 5.5', tokensLabel: '3k tokens' },
  failed: { status: 'failed', durationLabel: '2s', model: 'Opus 5.5' },
  long: {
    status: 'completed',
    durationLabel: '70m 44s',
    model: 'Claude Opus 5.5 (1M context)',
    tokensLabel: '1,482,306 tokens reported (partial)'
  }
} satisfies Record<string, TurnBarView>

export const taskList: TaskListView = {
  tasks: [
    { id: 't1', text: 'Read the pump loop in src/pty/reader.rs', status: 'done' },
    { id: 't2', text: 'Add a high-water mark to pause reading', status: 'done' },
    { id: 't3', text: 'Write a backpressure test with a slow reader', status: 'in-progress' },
    { id: 't4', text: 'Run cargo test -p engine', status: 'pending' },
    { id: 't5', text: 'Summarize the change', status: 'pending' }
  ]
}

export const plan: PlanView = {
  text: `## Plan: bounded PTY reader

1. **Measure** the current buffer growth with a slow consumer.
2. **Add a high-water mark** in \`src/pty/reader.rs\`: pause reading above 64 KiB, resume below 16 KiB.
3. **Expose the state** to the engine so a paused reader shows in diagnostics.
4. **Test** with \`cargo test -p engine backpressure\`:
   - a 1 MiB burst stays under 70 MB
   - a slow reader no longer grows without limit
5. **Document** the limits in \`docs/architecture.md\`.

### Out of scope
- Changing the provider protocol.
- Tuning the limits per provider.

### Risks
- A paused reader could hide a stuck provider; the diagnostics line covers that.
- The limits may be too tight for large tool output.`
}

export const providerError: TonedNoticeView = {
  tone: 'error',
  title: 'Claude Code stopped with an error.',
  body: 'The turn ended before an answer. Retry sends the same message again.',
  details:
    'Error: API request failed: 529 overloaded_error\n    at stream (cli.js:2210:15)\n    at async runTurn (cli.js:3301:9)'
}

export const interruptedTurn: TonedNoticeView = {
  tone: 'warning',
  title: 'This turn was interrupted when ByteBite Code closed.',
  body: 'The provider may not have finished its work. Continue asks it to pick up where it stopped.'
}

/** X21: the reference forms providers write, a web link, and code that is not a reference. */
export const fileLinksAnswer: AssistantMessageView = {
  text: [
    'The pause happens in [reader.rs](src/pty/reader.rs#L42), and the limits live in [the constants](src/pty/backpressure.rs:3).',
    'Codex names lines in code: `src/engine/session.rs:118` and `src/engine/turn.rs:27:9`.',
    'Plain code stays code: `Vec::with_capacity(64)`, and so does a version like `1.2.3`.',
    'Background reading: [Tokio docs](https://docs.rs/tokio).'
  ].join('\n\n'),
  timeLabel: '2:20 PM'
}

/** Replies with tables: a plain one, one wider than the column, one inside a list. */
export const tableAnswers = {
  plain: {
    timeLabel: '4:42 PM',
    text: [
      'The numbers are the median of five runs of each build in the same repository.',
      '',
      '| Changed files | Git processes | CPU time | Elapsed |',
      '| --- | ---: | ---: | ---: |',
      '| 0 | 20 → 20 | 107 → 106 ms | 139 → 139 ms |',
      '| 50 | 122 → 36 | 642 → 205 ms | 766 → 276 ms |',
      '| 100 | 222 → 52 | 1,269 → 332 ms | 1,653 → 424 ms |',
      '',
      'CPU time in the same flow fell by about **74%**.'
    ].join('\n')
  },
  wide: {
    timeLabel: '4:50 PM',
    text: [
      'Every run, unrounded, so the spread is visible:',
      '',
      '| Build | Files | Run 1 | Run 2 | Run 3 | Run 4 | Run 5 | Median | Git processes | Peak memory | Commit |',
      '| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |',
      '| old | 100 | 1,702 ms | 1,653 ms | 1,611 ms | 1,688 ms | 1,640 ms | 1,653 ms | 222 | 184 MB | `9143148` |',
      '| new | 100 | 431 ms | 424 ms | 418 ms | 440 ms | 421 ms | 424 ms | 52 | 96 MB | `290bccb` |',
      '| new, warm cache | 100 | 212 ms | 207 ms | 209 ms | 215 ms | 204 ms | 209 ms | 52 | 95 MB | `290bccb` |'
    ].join('\n')
  },
  inList: {
    timeLabel: '4:55 PM',
    text: [
      'Two things changed:',
      '',
      '1. The menu reads file details and counts together.',
      '2. The engine compares matching files in one Git process:',
      '',
      '   | Changed files | Before | After |',
      '   | ---: | ---: | ---: |',
      '   | 50 | 122 | 36 |',
      '   | 100 | 222 | 52 |',
      '',
      '3. Patches are read from the current workspace when the panel opens.'
    ].join('\n')
  }
} satisfies Record<string, AssistantMessageView>
