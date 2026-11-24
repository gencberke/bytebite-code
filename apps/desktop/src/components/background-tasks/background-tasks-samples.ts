// Fixed data for the pending Background tasks fixtures (GEN-250).
import type { BackgroundTaskView } from './background-tasks-view'

const devServerTail = `  VITE v7.3.1  ready in 412 ms

  ➜  Local:   http://127.0.0.1:5179/
  ➜  Network: use --host to expose
12:41:07 [vite] page reload src/components/side-panel/panel-tabs.tsx
12:41:22 [vite] hmr update /src/components/files-panel/file-tree.tsx
12:42:03 [vite] hmr update /src/components/files-panel/file-viewer.tsx`

const testTail = `test result: FAILED. 41 passed; 1 failed; 0 ignored

failures:
    runtime::background::tasks::stop_waits_for_confirmation

error: test failed, to rerun pass \`-p sphyrna-engine --lib\``

/** Two running, then every end reason. */
export const backgroundTasks: BackgroundTaskView[] = [
  {
    id: 'dev',
    label: 'pnpm --dir apps/desktop dev',
    kind: 'command',
    elapsed: '12m 4s',
    state: 'running',
    expanded: true,
    output: { kind: 'tail', text: devServerTail, dropped: '312 KB' }
  },
  {
    id: 'review',
    label: 'Reviewer',
    kind: 'agent',
    elapsed: '1m 38s',
    state: 'running'
  },
  {
    id: 'tests',
    label: 'cargo test -p sphyrna-engine',
    kind: 'command',
    elapsed: '48s',
    state: 'ended',
    end: { reason: 'exited', code: 101 },
    ended: '2 min ago'
  },
  {
    id: 'lint',
    label: 'pnpm check:ui',
    kind: 'command',
    elapsed: '6s',
    state: 'ended',
    end: { reason: 'exited', code: 0 },
    ended: '5 min ago'
  },
  {
    id: 'watch',
    label: 'cargo watch -x check',
    kind: 'command',
    elapsed: '21m 10s',
    state: 'ended',
    end: { reason: 'stopped' },
    ended: '9 min ago'
  },
  {
    id: 'explorer',
    label: 'Explorer',
    kind: 'agent',
    elapsed: '3m 2s',
    state: 'ended',
    end: { reason: 'lost' },
    ended: '14 min ago'
  },
  {
    id: 'storybook',
    label: 'pnpm --dir apps/desktop cosmos',
    kind: 'command',
    elapsed: '1h 4m',
    state: 'ended',
    end: { reason: 'closed' },
    ended: 'yesterday'
  },
  {
    id: 'tail',
    label: 'tail -f ~/Library/Logs/sphyrna/engine.log',
    kind: 'command',
    elapsed: '7m 31s',
    state: 'ended',
    end: { reason: 'unknown' },
    ended: 'yesterday'
  }
]

/** Stopping, and a stop the provider did not confirm within 5 seconds. */
export const stoppingTasks: BackgroundTaskView[] = [
  { id: 'dev', label: 'pnpm --dir apps/desktop dev', kind: 'command', elapsed: '12m 9s', state: 'stopping' },
  {
    id: 'server',
    label: 'python3 -m http.server 8080',
    kind: 'command',
    elapsed: '31m 2s',
    state: 'stop-unconfirmed'
  },
  { id: 'review', label: 'Reviewer', kind: 'agent', elapsed: '1m 43s', state: 'running' }
]

/** Codex gives a command's output only when it ends: the row says so instead of looking empty. */
export const silentTask: BackgroundTaskView[] = [
  {
    id: 'build',
    label: 'cargo build --release',
    kind: 'command',
    elapsed: '2m 16s',
    state: 'running',
    expanded: true,
    output: { kind: 'none', note: 'No output yet. Codex reports output when the command ends.' }
  }
]

/** A failed run opened to its tail. */
export const failedTaskOpen: BackgroundTaskView[] = [
  {
    id: 'tests',
    label: 'cargo test -p sphyrna-engine',
    kind: 'command',
    elapsed: '48s',
    state: 'ended',
    end: { reason: 'exited', code: 101 },
    ended: '2 min ago',
    expanded: true,
    output: { kind: 'tail', text: testTail }
  }
]
