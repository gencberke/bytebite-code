import type { ReactNode } from 'react'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { ContextUsageRing } from '@/components/composer/context-usage-ring'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { DockedTaskList } from './docked-task-list'
import { TaskList } from './task-list'
import type { TaskListView } from './timeline-view'
import { TurnLine } from './turn-line'

const codexTasks: TaskListView = {
  tasks: [
    { id: 'step-1', text: 'Inspect files', status: 'in-progress' },
    { id: 'step-2', text: 'Write tests', status: 'pending' }
  ]
}
const claudeTasks: TaskListView = {
  tasks: [{ id: 'todo-1', text: 'Read source', status: 'in-progress' }]
}

/** The task tray on the working composer, stacked as the session's dock stacks them. */
function OnComposer({ children, codex }: { children: ReactNode; codex?: boolean }) {
  return (
    <div className="flex flex-col gap-2">
      {children}
      <ComposerDemo turn="working" codex={codex} />
    </div>
  )
}

export const codexLiveTasks = defineFixture({
  render: () => (
    <ChatFrame>
      <OnComposer codex>
        <DockedTaskList list={codexTasks} defaultExpanded />
      </OnComposer>
    </ChatFrame>
  )
})

export const claudeLiveTasks = defineFixture({
  render: () => (
    <ChatFrame>
      <OnComposer>
        <DockedTaskList list={claudeTasks} defaultExpanded />
      </OnComposer>
    </ChatFrame>
  )
})

export const codexLiveContext = defineFixture({
  render: () => (
    <ChatFrame>
      <ContextUsageRing usage={{ usedLabel: '175', windowLabel: '1,000', fraction: 0.175 }} defaultOpen />
    </ChatFrame>
  )
})

export const claudeLiveContext = defineFixture({
  render: () => (
    <ChatFrame>
      <ContextUsageRing usage={{ usedLabel: '24' }} defaultOpen />
    </ChatFrame>
  )
})

export const codexSettledTasks = defineFixture({
  render: () => (
    <ChatFrame>
      <TaskList
        list={{
          tasks: [
            { ...codexTasks.tasks[0]!, status: 'done' },
            { ...codexTasks.tasks[1]!, status: 'in-progress' }
          ]
        }}
      />
    </ChatFrame>
  )
})

export const codexCompleteUsage = defineFixture({
  render: () => (
    <ChatFrame>
      <TurnLine
        bar={{ status: 'completed', durationLabel: '5s', model: 'Scripted Codex model', tokensLabel: '285 tokens' }}
        onToggle={() => {}}
      />
    </ChatFrame>
  )
})

export const claudePartialUsage = defineFixture({
  render: () => (
    <ChatFrame>
      <TurnLine
        bar={{
          status: 'completed',
          durationLabel: '0s',
          model: 'Claude Haiku 5.5',
          tokensLabel: '15 tokens reported (partial)'
        }}
        onToggle={() => {}}
      />
    </ChatFrame>
  )
})

export const claudeUnavailableUsage = defineFixture({
  render: () => (
    <ChatFrame>
      <TurnLine
        bar={{ status: 'completed', durationLabel: '0s', model: 'Claude Haiku 5.5', tokensLabel: 'Usage not reported' }}
        onToggle={() => {}}
      />
    </ChatFrame>
  )
})
