// The session screen assembled from the composites, with fixed data. It checks how the pieces
// sit together; wiring to the engine belongs to the screen layer.
import { ProjectViewSample } from '@/components/session-list/sidebar-samples'
import { ApprovalCard } from '@/components/session-requests/approval-card'
import { AwaitingRequestRow } from '@/components/session-requests/awaiting-request-row'
import { editApproval } from '@/components/session-requests/request-samples'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { bars, liveRun, prompt, taskList } from '@/components/session-timeline/timeline-samples'
import { DockedTaskList } from '@/components/session-timeline/docked-task-list'
import { ToolRun } from '@/components/session-timeline/tool-run'
import { UserMessage } from '@/components/session-timeline/user-message'
import { NewSessionDemo } from '@/components/new-session/new-session-demo'
import { gitProject } from '@/components/new-session/new-session-samples'
import { SettingsDemo } from '@/components/settings/settings-demo'
import { defineFixture } from '@/fixtures/define-fixture'

import { SessionScreen, settledTurns } from './session-screen-demo'

export const settledSession = defineFixture({
  width: 1280,
  render: () => <SessionScreen sidebar={<ProjectViewSample />} timeline={settledTurns} composer={{}} shortcuts />
})

export const workingWithPendingApproval = defineFixture({
  width: 1280,
  render: () => (
    <SessionScreen
      sidebar={<ProjectViewSample />}
      view="activity"
      timeline={
        <>
          {settledTurns}
          <SessionTurn
            user={<UserMessage message={{ ...prompt, text: 'Add a comment to src/a.ts.' }} />}
            bar={bars.working}
            work={
              <>
                <ToolRun run={liveRun} />
                <AwaitingRequestRow kind="approval" title="Allow edit? src/a.ts" />
              </>
            }
          />
        </>
      }
      dock={
        // As the session screen stacks them: the request above, the task list docked to the composer.
        <>
          <ApprovalCard request={editApproval} />
          <DockedTaskList list={taskList} />
        </>
      }
      composer={{ turn: 'working', canSteer: true }}
    />
  )
})

export const sidebarCollapsed = defineFixture({
  width: 1280,
  render: () => <SessionScreen sidebar={<ProjectViewSample />} timeline={settledTurns} composer={{}} collapsed />
})

export const newSession = defineFixture({
  width: 1280,
  render: () => (
    <SessionScreen
      sidebar={<ProjectViewSample withCurrent={false} />}
      center={<NewSessionDemo location={gitProject} />}
      newSessionOpen
    />
  )
})

export const changesOpen = defineFixture({
  width: 1280,
  render: () => (
    <SessionScreen sidebar={<ProjectViewSample />} timeline={settledTurns} composer={{}} sidePanel="changes" />
  )
})

/** The panel button opens the panel on its "+" page, which offers what can be opened (GEN-253). */
export const sidePanelTools = defineFixture({
  width: 1280,
  render: () => (
    <SessionScreen sidebar={<ProjectViewSample />} timeline={settledTurns} composer={{}} sidePanel="tools" />
  )
})

/** Transparency at its default level, 40% (D-66). */
export const translucent = defineFixture({
  width: 1280,
  render: () => <SessionScreen sidebar={<ProjectViewSample />} timeline={settledTurns} composer={{}} translucent />
})

/** Settings fills the main frame in its own tab (owner, 2026-12-25). The Session waits behind it. */
export const settingsOpen = defineFixture({
  width: 1280,
  render: () => (
    <SessionScreen sidebar={<ProjectViewSample />} timeline={settledTurns} composer={{}} settings={<SettingsDemo />} />
  )
})
export const settingsCollapsedTranslucent = defineFixture({
  width: 1000,
  render: () => (
    <SessionScreen
      sidebar={<ProjectViewSample />}
      timeline={settledTurns}
      composer={{}}
      settings={<SettingsDemo />}
      sidePanel="changes"
      collapsed
      translucent
    />
  )
})
