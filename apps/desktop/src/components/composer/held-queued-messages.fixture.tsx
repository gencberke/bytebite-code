// Pending GEN-250 (not approved): a queued message held while background tasks run, in the
// approved queue tray. Background tasks are not listed above the composer (owner, 2026-11-24).
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { BackgroundTaskRow } from '@/components/session-timeline/background-task-row'
import { devAnswer, devPrompt, devRun, originLines, tasks } from '@/components/session-timeline/background-task-samples'
import { ToolRun } from '@/components/session-timeline/tool-run'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { UserMessage } from '@/components/session-timeline/user-message'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { ComposerDemo } from './composer-demo'
import { HeldQueuedMessages } from './held-queued-messages'

const noop = () => undefined

export const heldMessage = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={devPrompt} />}
        bar={originLines.devSettled}
        work={<ToolRun run={devRun} />}
        kept={<BackgroundTaskRow task={tasks.running} onStop={noop} />}
        answer={<AssistantMessage message={devAnswer} showControls />}
      />
      <div className="flex flex-col gap-2">
        <HeldQueuedMessages
          messages={[
            {
              id: 'held',
              text: 'Review the reader change before the server restarts.',
              settingsLabel: 'Opus 5.5 · high · Ask'
            }
          ]}
          reason="Claude Code needs a restart."
          onStopTasksAndSend={noop}
          onDelete={noop}
        />
        <ComposerDemo />
      </div>
    </ChatFrame>
  )
})
