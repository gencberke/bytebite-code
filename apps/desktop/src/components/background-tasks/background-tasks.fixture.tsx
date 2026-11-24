// Pending GEN-250 composites (D-62): the Background tasks tab's content.
import { defineFixture } from '@/fixtures/define-fixture'
import { PanelFrame } from '@/fixtures/panel-frame'
import { PanelTabsDemo } from '@/components/side-panel/panel-tabs-demo'
import { BackgroundTaskList } from './background-task-list'
import { backgroundTasks, failedTaskOpen, silentTask, stoppingTasks } from './background-tasks-samples'
import type { BackgroundTaskView } from './background-tasks-view'

const ignore = () => undefined

function Tab({ tasks, width = 480, running }: { tasks: BackgroundTaskView[]; width?: 320 | 480; running?: number }) {
  return (
    <PanelFrame width={width}>
      <PanelTabsDemo
        tab="tasks"
        compact={width === 320}
        tabs={[
          { id: 'changes', title: 'Changes', changes: { files: 0 } },
          { id: 'files', title: 'Files' },
          { id: 'tasks', title: 'Background tasks', running }
        ]}
        tasks={
          <BackgroundTaskList
            tasks={tasks}
            onExpandedChange={ignore}
            onStop={ignore}
            onStopAll={ignore}
            onShowInConversation={ignore}
          />
        }
      />
    </PanelFrame>
  )
}

/** Running tasks first, one opened to its tail with earlier output dropped; then every end reason. */
export const tasks = defineFixture({ render: () => <Tab tasks={backgroundTasks} running={2} /> })

/** One stopping, one whose stop the provider has not confirmed after 5 seconds. */
export const stopping = defineFixture({ render: () => <Tab tasks={stoppingTasks} running={3} /> })

/** A running command whose provider gives no output until it ends. */
export const noOutputYet = defineFixture({ render: () => <Tab tasks={silentTask} running={1} /> })

/** A command that exited with a non-zero code, opened to its tail. */
export const failedOpen = defineFixture({ render: () => <Tab tasks={failedTaskOpen} /> })

export const empty = defineFixture({ render: () => <Tab tasks={[]} /> })

export const narrowest = defineFixture({ render: () => <Tab tasks={backgroundTasks} width={320} running={2} /> })
