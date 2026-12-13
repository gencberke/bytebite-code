import { SessionInspector } from '@/components/session-inspector/session-inspector'
import type { SessionInspectorView } from '@/components/session-inspector/session-inspector-view'
import { providers } from '@/components/session-list/session-list-samples'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { LiveTaskList, TaskList } from './task-list'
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

/**
 * The latest Turn's context in the Session details' Model section, where the app shows it
 * (GEN-290): the popover open from the window bar's end, in a scratch folder with nothing else.
 */
function InDetails({ view }: { view: Pick<SessionInspectorView, 'provider' | 'model' | 'context'> }) {
  return (
    <div className="flex h-110 w-120 flex-col bg-sidebar">
      <div className="flex h-bar items-center justify-end pr-2">
        <SessionInspector
          view={{
            workspace: { name: 'scratch', path: '~/scratch', git: 'none' },
            changes: { files: 0 },
            tasks: { live: [], ended: 0 },
            ...view
          }}
          defaultOpen
        />
      </div>
    </div>
  )
}

export const codexLiveTasks = defineFixture({
  render: () => (
    <ChatFrame>
      <LiveTaskList list={codexTasks} />
    </ChatFrame>
  )
})

export const claudeLiveTasks = defineFixture({
  render: () => (
    <ChatFrame>
      <LiveTaskList list={claudeTasks} />
    </ChatFrame>
  )
})

export const codexLiveContext = defineFixture({
  render: () => (
    <InDetails
      view={{
        provider: providers.codex,
        model: 'Scripted Codex model',
        context: { usedLabel: '175', windowLabel: '1,000', fraction: 0.175 }
      }}
    />
  )
})

export const claudeLiveContext = defineFixture({
  render: () => (
    <InDetails view={{ provider: providers.claude, model: 'Claude Haiku 5.5', context: { usedLabel: '24' } }} />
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
