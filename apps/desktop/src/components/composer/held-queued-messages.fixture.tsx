import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { BackgroundTaskRow } from '@/components/session-timeline/background-task-row'
import { devAnswer, devPrompt, devRun, originLines, tasks } from '@/components/session-timeline/background-task-samples'
import { ToolRun } from '@/components/session-timeline/tool-run'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { UserMessage } from '@/components/session-timeline/user-message'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { ComposerDemo } from './composer-demo'
import { QueuedMessages } from './queued-messages'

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
        <QueuedMessages
          canSteer={false}
          onSteer={noop}
          messages={[
            {
              id: 'held',
              text: 'Review the reader change before the server restarts.',
              settingsLabel: 'Opus 5.5 · high · Ask'
            }
          ]}
          held={{ reason: 'Claude Code needs a restart.', onStopTasksAndSend: noop }}
          onDelete={noop}
        />
        <ComposerDemo />
      </div>
    </ChatFrame>
  )
})
