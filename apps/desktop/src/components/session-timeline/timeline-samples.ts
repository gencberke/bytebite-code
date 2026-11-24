// Fixed data for session timeline fixtures.
import type { AssistantMessageView, ReasoningView, ToolRunView, TurnBarView, UserMessageView, TaskListView, PlanView, TonedNoticeView } from './timeline-view'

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
  summary: 'Listed 1 directory, ran 1 command, and read 1 file',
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
    { id: 'read', kind: 'read', verb: 'Read', target: 'README.md', status: 'succeeded', durationLabel: '1ms' }
  ]
}

export const cleanRun: ToolRunView = {
  summary: 'Read 2 files',
  live: false,
  calls: [
    { id: 'a', kind: 'read', verb: 'Read', target: 'package.json', status: 'succeeded' },
    { id: 'b', kind: 'read', verb: 'Read', target: 'README.md', status: 'succeeded' }
  ]
}

export const liveRun: ToolRunView = {
  summary: 'Running 2 commands',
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
  failed: { status: 'failed', durationLabel: '2s', model: 'Opus 5.5' }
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
  details: 'Error: API request failed: 529 overloaded_error\n    at stream (cli.js:2210:15)\n    at async runTurn (cli.js:3301:9)'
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
