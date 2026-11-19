import type { ChangesState } from '@/components/changes-panel/changes-view'
import { codexModels } from '@/components/composer/composer-samples'
import type { LaunchLocationView } from '@/components/new-session/new-session-view'
import { projects, sessions } from '@/components/session-list/session-list-samples'
import type { ApprovalRequestView } from '@/components/session-requests/request-view'
import { createdFile, editedFile } from '@/components/session-timeline/diff-samples'
import type {
  AssistantMessageView,
  TaskListView,
  ToolRunView,
  UserMessageView
} from '@/components/session-timeline/timeline-view'

export const openSessions = ['backpressure', 'engineIpc'] as const
export type StudySession = (typeof openSessions)[number]
export type StudyView = StudySession | 'new'
export const studyModel = codexModels[0]?.label ?? 'Codex'

export function isStudySession(id: string): id is StudySession {
  return openSessions.some((session) => session === id)
}

export const conversationPrompt: UserMessageView = {
  text: 'Cap the PTY buffer and run the stress test with a slow consumer.',
  timeLabel: '2:10 PM',
  delivery: 'sent'
}

export const conversationAnswer: AssistantMessageView = {
  text: [
    'The PTY reader now pauses reads above **64 KiB** and resumes below **16 KiB**. The two limits keep it from cycling on and off while the buffer drains.',
    '',
    '### Stress test',
    '',
    'All 12 backpressure tests passed. With the same slow consumer, peak RSS fell from **1.2 GB to 70 MB**.',
    '',
    '```sh',
    'cargo test -p sphyrna-engine backpressure',
    '```',
    '',
    'The watermarks live in [src/pty/backpressure.rs](src/pty/backpressure.rs).'
  ].join('\n'),
  timeLabel: '2:14 PM'
}

export const conversationRun: ToolRunView = {
  summary: 'Read 2 files and ran 1 command',
  live: false,
  calls: [
    { id: 'reader', kind: 'read', verb: 'Read', target: 'src/pty/reader.rs', status: 'succeeded' },
    { id: 'test', kind: 'read', verb: 'Read', target: 'tests/pty_backpressure.rs', status: 'succeeded' },
    {
      id: 'cargo',
      kind: 'command',
      verb: 'Ran',
      target: 'cargo test -p sphyrna-engine backpressure',
      command: 'cargo test -p sphyrna-engine backpressure',
      status: 'succeeded',
      durationLabel: '8s',
      exitCode: 0,
      output: 'test result: ok. 12 passed; 0 failed; 0 ignored'
    }
  ]
}

export const turnFiles = [editedFile, createdFile]
export const workspaceChanges: ChangesState = {
  kind: 'ready',
  files: [
    {
      ...editedFile,
      id: `unstaged:${editedFile.path}`,
      layer: 'unstaged',
      layerLabel: 'Unstaged',
      patch: `--- a/${editedFile.path}
+++ b/${editedFile.path}
@@ -12,4 +12,8 @@
 pub fn pump(&mut self) -> io::Result<()> {
-    let n = self.inner.read(&mut self.buf)?;
-    self.queue.extend_from_slice(&self.buf[..n]);
+    if self.queue.len() > HIGH_WATER {
+        self.paused = true;
+        return Ok(());
+    }
+    let n = self.inner.read(&mut self.buf)?;
+    self.queue.extend_from_slice(&self.buf[..n]);
     Ok(())
@@ -118,3 +122,3 @@
 fn resume(&mut self) {
     self.paused = false;
 }
`
    },
    {
      ...createdFile,
      id: `untracked:${createdFile.path}`,
      layer: 'untracked',
      layerLabel: 'New file',
      patch: `--- /dev/null
+++ b/${createdFile.path}
@@ -0,0 +1,4 @@
+pub const HIGH_WATER: usize = 64 * 1024;
+pub const LOW_WATER: usize = 16 * 1024;
+
+pub struct Backpressure;
`
    }
  ]
}

export const ipcPrompt: UserMessageView = {
  text: 'Sketch the IPC between the shell and the engine. Keep the reader and writer on separate tasks.',
  timeLabel: '2:18 PM',
  delivery: 'sent'
}

export const ipcTasks: TaskListView = {
  tasks: [
    { id: 'read', text: 'Read the request and response types', status: 'done' },
    { id: 'trace', text: 'Trace the reader and writer tasks', status: 'done' },
    { id: 'test', text: 'Run the protocol tests', status: 'in-progress' }
  ]
}

export const ipcApproval: ApprovalRequestView = {
  title: 'Run this command?',
  subject: 'cargo test -p sphyrna-engine protocol::',
  subjectIsCommand: true,
  reason: 'Check protocol framing before recommending the task split.',
  options: [
    { id: 'approve', label: 'Run once', detail: 'Run the protocol tests once.' },
    { id: 'approve-turn', label: 'Allow for this turn', detail: 'Allow the command until this turn finishes.' },
    { id: 'decline', label: 'Decline' }
  ]
}

export const launchLocation: LaunchLocationView = {
  kind: 'project',
  project: projects.sphyrna,
  git: { branch: 'main', branches: ['main', 'develop', 'ui/session-shell'], worktrees: [] }
}

export const studyProjects = [
  { project: projects.sphyrna, sessions: ['designReference', 'engineIpc', 'backpressure'] },
  { project: projects.ledger, sessions: ['idempotency', 'flakyTest', 'settlementStates'] },
  { project: projects.thesis, sessions: ['outline', 'relatedWork'] }
] as const satisfies ReadonlyArray<{
  project: (typeof projects)[keyof typeof projects]
  sessions: ReadonlyArray<keyof typeof sessions>
}>
