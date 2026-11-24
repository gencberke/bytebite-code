// Fixed data for the pending GEN-250 background task fixtures.
import type { BackgroundTaskView } from './background-task-view'
import type { AssistantMessageView, ToolRunView, TurnBarView, UserMessageView } from './timeline-view'

const devOutput = [
  '> desktop@0.1.0 dev',
  '> vite --port 5179',
  '',
  '  VITE v7.1.4  ready in 412 ms',
  '',
  '  ➜  Local:   http://127.0.0.1:5179/',
  '  ➜  press h + enter to show help',
  '4:52:10 PM [vite] hmr update /src/components/composer/composer.tsx'
].join('\n')

const failedOutput = [
  '4:58:31 PM [vite] Internal server error: Failed to resolve import "./limits" from "src/pty/reader.ts".',
  '  Plugin: vite:import-analysis',
  '  File: /Users/dev/sphyrna/apps/desktop/src/pty/reader.ts:3:24',
  ' ELIFECYCLE  Command failed with exit code 1.'
].join('\n')

const dev = {
  id: 'dev',
  kind: 'command',
  label: 'npm run dev',
  command: 'npm run dev -- --port 5179',
  outputTail: devOutput
} as const

export const tasks = {
  running: { ...dev, state: 'running', elapsedLabel: '3m 12s' },
  stopping: { ...dev, state: 'stopping', elapsedLabel: '3m 40s' },
  stopUnconfirmed: { ...dev, state: 'stopping', stopUnconfirmed: true, elapsedLabel: '3m 46s' },
  exitedClean: {
    id: 'build',
    kind: 'command',
    label: 'vite build --watch',
    command: 'pnpm exec vite build --watch',
    state: 'ended',
    end: { reason: 'exited', exitCode: 0 },
    elapsedLabel: '41s',
    outputTail: '✓ built in 2.31s\nwatching for file changes…\nbuild stopped: input closed'
  },
  exitedFailed: {
    ...dev,
    state: 'ended',
    end: { reason: 'exited', exitCode: 1 },
    elapsedLabel: '6m 19s',
    outputTail: failedOutput,
    droppedLabel: '184 KiB of earlier output not kept'
  },
  stopped: { ...dev, state: 'ended', end: { reason: 'stopped' }, elapsedLabel: '4m 2s' },
  closed: { ...dev, state: 'ended', end: { reason: 'closed' }, elapsedLabel: '1h 12m' },
  lost: { ...dev, state: 'ended', end: { reason: 'lost' }, elapsedLabel: '22m 5s' },
  unknown: { ...dev, state: 'ended', end: { reason: 'unknown' }, elapsedLabel: '9m 50s' },
  agentRunning: {
    id: 'reviewer',
    kind: 'agent',
    label: 'reviewer agent',
    state: 'running',
    elapsedLabel: '1m 4s'
  },
  agentFinished: {
    id: 'reviewer',
    kind: 'agent',
    label: 'reviewer agent',
    state: 'ended',
    end: { reason: 'exited' },
    elapsedLabel: '2m 30s',
    outputTail: 'Reviewed 3 files. Two findings: the reader never resumes after an error; the limit is not tested.'
  },
  testsRunning: {
    id: 'tests',
    kind: 'command',
    label: 'cargo test',
    command: 'cargo test -p engine -- --nocapture',
    state: 'running',
    elapsedLabel: '48s'
  }
} satisfies Record<string, BackgroundTaskView>

export const devPrompt: UserMessageView = {
  text: 'Start the dev server and check that the composer still loads.',
  timeLabel: '4:49 PM',
  delivery: 'sent'
}

export const devRun: ToolRunView = {
  summary: 'Read 2 files',
  live: false,
  calls: [
    { id: 'pkg', kind: 'read', verb: 'Read', target: 'apps/desktop/package.json', status: 'succeeded' },
    { id: 'vite', kind: 'read', verb: 'Read', target: 'apps/desktop/vite.config.ts', status: 'succeeded' }
  ]
}

export const devAnswer: AssistantMessageView = {
  timeLabel: '4:50 PM',
  text: 'The dev server is running at http://127.0.0.1:5179/ and the composer loads. I left the server running so you can try it.'
}

export const followUpWork: ToolRunView = {
  summary: 'Read 1 file, edited 1 file',
  live: false,
  calls: [
    { id: 'r', kind: 'read', verb: 'Read', target: 'src/pty/reader.ts', status: 'succeeded' },
    { id: 'e', kind: 'edit', verb: 'Edited', target: 'src/pty/reader.ts', status: 'succeeded' }
  ]
}

export const followUpLiveWork: ToolRunView = {
  summary: 'Reading a file',
  live: true,
  calls: [{ id: 'r', kind: 'read', verb: 'Reading', target: 'src/pty/reader.ts', status: 'running' }]
}

export const followUpAnswer: AssistantMessageView = {
  timeLabel: '4:58 PM',
  text: 'The dev server stopped because `reader.ts` imports `./limits`, which does not exist yet. I pointed the import at `./backpressure`, where the limits live. Restart it with `npm run dev` when you want it back.'
}

export const originLines = {
  working: { status: 'working', durationLabel: '6s' },
  settled: { status: 'completed', durationLabel: '9s', model: 'Opus 5.5', tokensLabel: '6k tokens' },
  devSettled: { status: 'completed', durationLabel: '22s', model: 'Opus 5.5', tokensLabel: '9k tokens' }
} satisfies Record<string, TurnBarView>
