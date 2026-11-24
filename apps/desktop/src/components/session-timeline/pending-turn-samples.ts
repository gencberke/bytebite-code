// Fixed data for the pending GEN-250 Turn fixtures.
import chartSource from '@/fixtures/assets/chat-image-sample.svg'
import type { ChatImageView, FileWriteView, TurnChangesSummaryView } from './pending-turn-view'
import type { AssistantMessageView, ToolRunView, TurnBarView, UserMessageView } from './timeline-view'

export const speedPrompt: UserMessageView = {
  text: 'Make the Git read behind the tool menu faster, and measure it on the M2 Air.',
  timeLabel: '4:31 PM',
  delivery: 'sent'
}

export const speedAnswer: AssistantMessageView = {
  timeLabel: '4:42 PM',
  text: 'Opening the menu with **100 changed files** and entering the Changes panel now takes **424 ms on the engine side instead of 1.65 s**. The menu reads file details and counts together, and one Git process compares matching files.'
}

export const lines = {
  working: { status: 'working', durationLabel: '12s' },
  stopping: { status: 'stopping', durationLabel: '14s' },
  settled: { status: 'completed', durationLabel: '22s', model: 'GPT-6.2', tokensLabel: '18k tokens' },
  long: { status: 'completed', durationLabel: '10m 44s', model: 'GPT-6.2', tokensLabel: '182k tokens' },
  interrupted: { status: 'interrupted', durationLabel: '14s', model: 'Opus 5.5', tokensLabel: '3k tokens' },
  failed: { status: 'failed', durationLabel: '2s', model: 'Opus 5.5' }
} satisfies Record<string, TurnBarView>

export const changes = {
  none: { files: [] },
  one: { files: [{ path: 'src/pty/reader.rs', change: 'modified', additions: 12, deletions: 3 }] },
  created: {
    files: [
      { path: 'src/pty/limits.rs', change: 'added', additions: 24, deletions: 0 },
      { path: 'tests/backpressure.rs', change: 'added', additions: 61, deletions: 0 }
    ]
  },
  many: {
    files: [
      { path: 'src/pty/reader.rs', change: 'modified', additions: 12, deletions: 3 },
      { path: 'src/pty/limits.rs', change: 'added', additions: 24, deletions: 0 },
      { path: 'src/engine/session.rs', change: 'modified', additions: 5, deletions: 4 }
    ]
  },
  large: {
    files: Array.from({ length: 248 }, (_, index) => ({
      path: `crates/engine/src/generated/contract_${index}.rs`,
      change: 'modified' as const,
      additions: index === 0 ? 58 : 50,
      deletions: index === 0 ? 25 : 16
    }))
  }
} satisfies Record<string, TurnChangesSummaryView>

// The fixtures title each run with today's `toolRunSummary` and the proposed `calmToolRunSummary`.
export const calmRuns = {
  settled: {
    summary: 'Read 4 files, ran 2 commands',
    live: false,
    calls: [
      { id: 'r1', kind: 'read', verb: 'Read', target: 'src/pty/reader.rs', status: 'succeeded' },
      { id: 'r2', kind: 'read', verb: 'Read', target: 'src/pty/limits.rs', status: 'succeeded' },
      {
        id: 'c1',
        kind: 'command',
        verb: 'Ran',
        target: 'cargo test',
        status: 'succeeded',
        exitCode: 0,
        durationLabel: '8.2s',
        command: 'cargo test -p engine backpressure'
      },
      { id: 'r3', kind: 'read', verb: 'Read', target: 'src/engine/session.rs', status: 'succeeded' },
      { id: 'r4', kind: 'read', verb: 'Read', target: 'Cargo.toml', status: 'succeeded' },
      {
        id: 'c2',
        kind: 'command',
        verb: 'Ran',
        target: 'git status',
        status: 'succeeded',
        exitCode: 0,
        durationLabel: '14ms',
        command: 'git status --short'
      }
    ]
  },
  live: {
    summary: 'Read 4 files, running a command',
    live: true,
    calls: [
      { id: 'r1', kind: 'read', verb: 'Read', target: 'src/pty/reader.rs', status: 'succeeded' },
      { id: 'r2', kind: 'read', verb: 'Read', target: 'src/pty/limits.rs', status: 'succeeded' },
      { id: 'r3', kind: 'read', verb: 'Read', target: 'src/engine/session.rs', status: 'succeeded' },
      { id: 'r4', kind: 'read', verb: 'Read', target: 'Cargo.toml', status: 'succeeded' },
      {
        id: 'c1',
        kind: 'command',
        verb: 'Running',
        target: 'cargo test',
        status: 'running',
        command: 'cargo test -p engine backpressure'
      }
    ]
  },
  mixed: {
    summary: 'Searched 3 times, read 2 files, edited 1 file, ran 1 command',
    live: false,
    calls: [
      { id: 's1', kind: 'search', verb: 'Searched', target: 'HIGH_WATER', status: 'succeeded' },
      { id: 's2', kind: 'search', verb: 'Searched', target: 'pause()', status: 'succeeded' },
      { id: 's3', kind: 'search', verb: 'Searched', target: 'Backpressure', status: 'succeeded' },
      { id: 'r1', kind: 'read', verb: 'Read', target: 'src/pty/reader.rs', status: 'succeeded' },
      { id: 'r2', kind: 'read', verb: 'Read', target: 'src/pty/limits.rs', status: 'succeeded' },
      { id: 'e1', kind: 'edit', verb: 'Edited', target: 'src/pty/reader.rs', status: 'succeeded' },
      {
        id: 'c1',
        kind: 'command',
        verb: 'Tried to run',
        target: 'cargo test',
        status: 'failed',
        exitCode: 101,
        durationLabel: '6.0s',
        command: 'cargo test -p engine'
      }
    ]
  }
} satisfies Record<string, ToolRunView>

/** Codex reports a command as the shell line it ran; the line is titled by its program or script. */
export const commandLines = [
  'pnpm exec vite build --mode production',
  "/bin/zsh -lc 'cd apps/desktop && pnpm exec vite build'",
  'NODE_ENV=test npx vitest run src/engine',
  'node scripts/check.mjs --quick',
  'npm run dev -- --port 5179',
  'cargo test -p engine backpressure',
  'git log -3 --oneline | cat'
]

export const fileWrites: FileWriteView[] = [
  { path: 'src/pty/limits.rs', change: 'created', additions: 24, deletions: 0, status: 'succeeded' },
  { path: 'src/pty/reader.rs', change: 'edited', additions: 12, deletions: 3, status: 'succeeded' },
  { path: 'tests/backpressure.rs', change: 'created', additions: 0, deletions: 0, status: 'running' },
  { path: 'src/engine/session.rs', change: 'edited', additions: 0, deletions: 0, status: 'failed' }
]

export const chartImage: ChatImageView = {
  src: chartSource,
  alt: 'Elapsed time before and after, by number of changed files',
  name: 'artifacts/menu-timing.png',
  width: 960,
  height: 600
}

export const imageAnswer = {
  before: {
    timeLabel: '4:43 PM',
    text: 'Here is the timing chart from the five runs. The gap grows with the number of changed files:'
  },
  after: {
    timeLabel: '4:43 PM',
    text: 'At zero changed files both builds take 139 ms, so the fixed cost of the menu did not move.'
  }
} satisfies Record<string, AssistantMessageView>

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
