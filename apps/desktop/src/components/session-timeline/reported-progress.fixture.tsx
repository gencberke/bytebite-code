import { ContextUsageRing } from '@/components/composer/context-usage-ring'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { DockedTaskList } from './docked-task-list'
import { TaskList } from './task-list'
import type { TaskListView } from './timeline-view'
import { TurnBar } from './turn-bar'

const codexTasks: TaskListView = {
  tasks: [
    { id: 'step-1', text: 'Inspect files', status: 'in-progress' },
    { id: 'step-2', text: 'Write tests', status: 'pending' }
  ]
}
const claudeTasks: TaskListView = {
  tasks: [{ id: 'todo-1', text: 'Read source', status: 'in-progress' }]
}

export const codexLiveTasks = defineFixture({
  render: () => (
    <ChatFrame>
      <DockedTaskList list={codexTasks} defaultExpanded />
    </ChatFrame>
  )
})

export const claudeLiveTasks = defineFixture({
  render: () => (
    <ChatFrame>
      <DockedTaskList list={claudeTasks} defaultExpanded />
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
      <TurnBar
        bar={{ status: 'completed', durationLabel: '5s', model: 'Scripted Codex model', tokensLabel: '285 tokens' }}
        onToggle={() => {}}
      />
    </ChatFrame>
  )
})

export const claudePartialUsage = defineFixture({
  render: () => (
    <ChatFrame>
      <TurnBar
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
      <TurnBar
        bar={{ status: 'completed', durationLabel: '0s', model: 'Claude Haiku 5.5', tokensLabel: 'Usage not reported' }}
        onToggle={() => {}}
      />
    </ChatFrame>
  )
})
