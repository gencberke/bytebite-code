// DRAFT, not approved (owner asked for it on 2027-01-01): see edit-run-draft.tsx. `conversation`
// shows a whole Turn folded, `opened` the same Turn with its run and one edit open.
import { readerLines } from '@/components/files-panel/reader-code-draft'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { AssistantMessage } from './assistant-message'
import { EditRun, type EditView, type RunStep } from './edit-run-draft'
import { TurnLine } from './turn-line'
import { UserMessage } from './user-message'

const edits: EditView[] = [
  {
    kind: 'file-edit',
    id: 'root',
    path: 'apps/desktop/src/app/appearance-root.ts',
    verb: 'Edited',
    additions: 7,
    deletions: 2,
    lines: readerLines(
      `   applyColors(root, value[\`\${mode}Colors\`] ?? colorTheme(value.colorTheme)[mode], value.contrast, mode)
-  if (value.providerColors) delete root.dataset.providerColors
-  else root.dataset.providerColors = 'off'
+  setOrClear(root, 'providerColors', value.providerColors ? undefined : 'off')
   // Translucent surfaces need an unpainted page behind them. Every surface reads it from the root.
~21

+/** Absent means the default, so a stylesheet never has to name it. */
+function setOrClear(root: HTMLElement, name: string, value?: string) {
+  if (value === undefined) delete root.dataset[name]
+  else root.dataset[name] = value
+}
+`,
      13
    )
  },
  {
    kind: 'file-edit',
    id: 'test',
    path: 'apps/desktop/tests/appearance-root.test.ts',
    verb: 'Created',
    additions: 31,
    deletions: 0,
    lines: readerLines(`+import { applyAppearance } from '../src/app/appearance-root.ts'
+
+test('a default leaves no attribute behind', () => {
+  applyAppearance(root, defaults, true)
+  assert.equal(root.dataset.providerColors, undefined)
+})`)
  },
  {
    kind: 'file-edit',
    id: 'css',
    path: 'apps/desktop/src/styles/main.css',
    verb: 'Edited',
    additions: 3,
    deletions: 5,
    lines: readerLines(
      ` [data-provider-colors='off'] {
-  --provider-claude: var(--foreground);
+  --provider-claude: currentColor;
 }`,
      412
    )
  }
]
const call = (id: string, kind: 'read' | 'command', verb: string, target: string, extra = {}): RunStep => ({
  id,
  kind,
  verb,
  target,
  status: 'succeeded',
  ...extra
})
const steps: RunStep[] = [
  call('read', 'read', 'Read', 'appearance-root.ts'),
  ...edits,
  call('check', 'command', 'Ran', 'pnpm check --quick', {
    command: 'pnpm check --quick',
    exitCode: 0,
    durationLabel: '41s'
  })
]
const summary = 'Edited 3 files, read 1 file, ran 1 command'

const ask = {
  text: 'A default should not leave an attribute on the root element. Fix it and add a test.',
  timeLabel: '12:18 PM',
  delivery: 'sent' as const
}
const answer = {
  text: 'Defaults no longer leave an attribute behind. One helper in `appearance-root.ts` now sets or clears each one, and a new test covers it. The quick check passes.',
  timeLabel: '12:20 PM'
}

const turn = (open: boolean) =>
  defineFixture({
    render: () => (
      <ChatFrame>
        <UserMessage message={ask} />
        <div className="flex flex-col gap-3">
          <TurnLine bar={{ status: 'completed', durationLabel: '1m 52s' }} />
          <EditRun summary={summary} steps={steps} defaultExpanded={open} openEdits={['root']} />
        </div>
        <AssistantMessage message={answer} showControls />
      </ChatFrame>
    )
  })

export const conversation = turn(false)
export const opened = turn(true)

/** Folded runs only: one file, several, edits that are still arriving. */
export const sentences = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="flex flex-col gap-1">
        <EditRun summary="Edited appearance-root.ts" steps={edits.slice(0, 1)} />
        <EditRun summary="Edited 3 files" steps={edits} />
        <EditRun summary={summary} steps={steps} />
        <EditRun summary="Editing 2 files" steps={edits.slice(0, 2)} activity="appearance-root.test.ts" />
      </div>
    </ChatFrame>
  )
})
