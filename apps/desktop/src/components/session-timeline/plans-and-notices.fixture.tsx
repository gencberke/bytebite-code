import { CompareArrowsIcon } from '@/components/ui/icons'
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { AssistantMessage } from './assistant-message'
import { DockedTaskList } from './docked-task-list'
import { InterruptedTurnNotice } from './interrupted-turn-notice'
import { PlainNotice, TonedNotice } from './notice-row'
import { PlanCard } from './plan-card'
import {
  ActionErrorNotice,
  RuntimeRecoveryNotice,
  StorageErrorNotice,
  TurnOutcomeNotice,
  ProviderStatusNotice,
  ProviderVersionNotice
} from './state-notices'
import { SessionTurn } from './session-turn'
import { TaskList } from './task-list'
import { answer, bars, interruptedTurn, plan, prompt, providerError, settledRun, taskList } from './timeline-samples'
import { ToolRun } from './tool-run'
import { UserMessage } from './user-message'

export const taskListInRunningTurn = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={prompt} />}
        bar={bars.working}
        work={
          <>
            <TaskList list={taskList} />
            <ToolRun run={settledRun} />
          </>
        }
      />
    </ChatFrame>
  )
})

export const dockedTaskList = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="flex flex-col gap-2">
        <DockedTaskList list={taskList} />
        <ComposerDemo turn="working" />
      </div>
      <div className="flex flex-col gap-2">
        <DockedTaskList list={taskList} defaultExpanded />
        <ComposerDemo turn="working" />
      </div>
    </ChatFrame>
  )
})

export const planCard = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={
          <UserMessage message={{ ...prompt, text: 'Plan how to bound the PTY reader. Do not change code yet.' }} />
        }
        bar={{ ...bars.completed, durationLabel: '48s' }}
        work={<ToolRun run={settledRun} />}
        kept={<PlanCard plan={plan} />}
      />
      <PlanCard plan={plan} defaultExpanded />
    </ChatFrame>
  )
})

export const notices = defineFixture({
  render: () => (
    <ChatFrame>
      <PlainNotice icon={<CompareArrowsIcon />}>Model changed to Sonnet 5.5 · Medium</PlainNotice>
      <TonedNotice
        notice={providerError}
        actions={
          <Button variant="outline" size="sm">
            Retry
          </Button>
        }
      />
      <InterruptedTurnNotice notice={interruptedTurn} onContinue={() => undefined} />
      <AssistantMessage message={answer} />
    </ChatFrame>
  )
})

export const keptWhenFolded = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={prompt} />}
        bar={bars.completed}
        work={<ToolRun run={settledRun} />}
        kept={<TaskList list={{ tasks: taskList.tasks.map((task) => ({ ...task, status: 'done' as const })) }} />}
        answer={<AssistantMessage message={answer} />}
      />
    </ChatFrame>
  )
})

function AutoContinueDemo() {
  // The countdown restarts each time the fixture mounts; Cancel turns it back into the plain notice.
  const [continueAt, setContinueAt] = useState<number | undefined>(() => Date.now() + 10_000)
  const [continued, setContinued] = useState(false)
  return continued ? (
    <PlainNotice>Continued after the restart.</PlainNotice>
  ) : (
    <InterruptedTurnNotice
      notice={interruptedTurn}
      autoContinueAt={continueAt}
      onContinue={() => setContinued(true)}
      onCancelAutoContinue={() => setContinueAt(undefined)}
    />
  )
}

export const autoContinueCountdown = defineFixture({
  render: () => (
    <ChatFrame>
      <AutoContinueDemo />
    </ChatFrame>
  )
})

export const providerVersionWarning = defineFixture({
  render: () => (
    <ChatFrame>
      <ProviderVersionNotice
        provider="Codex"
        compatibility="unsupported"
        message="Codex 0.166.0 is outside the supported range. Install Codex 0.167.0 or newer."
        onOpenSettings={() => {}}
        onDismiss={() => {}}
      />
    </ChatFrame>
  )
})

/** GEN-245: the open Session's account is signed out or missing; pending owner review. */
export const providerStatus = defineFixture({
  render: () => (
    <ChatFrame>
      <ProviderStatusNotice
        provider="Claude"
        status="signed-out"
        message="Claude Code is not signed in; sign in from Settings → Providers and retry"
        onOpenSettings={() => {}}
        onDismiss={() => {}}
      />
      <ProviderStatusNotice
        provider="Codex"
        status="missing"
        message="Codex is not available in PATH. Install Codex and retry setup."
        onOpenSettings={() => {}}
        onDismiss={() => {}}
      />
    </ChatFrame>
  )
})

export const stateNotices = defineFixture({
  render: () => (
    <ChatFrame>
      <StorageErrorNotice
        error="The history store is already open in another ByteBite Code window."
        path="~/Library/Application Support/dev.bytebite.code/history.sqlite3"
      />
      <RuntimeRecoveryNotice error="Process 4312 from the previous run did not exit." />
      <ActionErrorNotice error="Another session is working in ~/code/ledger-api." />
    </ChatFrame>
  )
})

/** GEN-154: after a refused write saved history stays readable; pending owner approval. */
export const savingStopped = defineFixture({
  render: () => (
    <ChatFrame>
      <StorageErrorNotice
        savingStopped
        error="History write failed: disk I/O error"
        path="~/Library/Application Support/dev.bytebite.code/history.sqlite3"
      />
    </ChatFrame>
  )
})

export const turnOutcomes = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={prompt} />}
        bar={bars.failed}
        work={<ToolRun run={settledRun} />}
        kept={
          <TurnOutcomeNotice
            status="failed"
            error="Codex exited before the turn finished."
            unsavedContent={false}
            onTryAgain={() => {}}
          />
        }
      />
      <SessionTurn
        user={<UserMessage message={prompt} />}
        bar={bars.interrupted}
        work={<ToolRun run={settledRun} />}
        kept={<TurnOutcomeNotice status="interrupted" unsavedContent />}
      />
    </ChatFrame>
  )
})

export const providerProcessFailure = defineFixture({
  width: 736,
  render: () => (
    <TurnOutcomeNotice
      status="failed"
      error="Codex exited before the turn finished."
      failureDetail="Error: permission denied while loading fixture 私"
      unsavedContent={false}
    />
  )
})
