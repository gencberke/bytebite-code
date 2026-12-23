// GEN-366, pending owner review. Both views use the same Turn and relative clock.
import { SessionScreen, settledTurns } from '@/components/app-shell/session-screen-demo'
import { StatusBarDemo } from '@/components/status-bar/status-bar-demo'
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { PresentationClock } from '@/lib/presentation-clock'
import { SessionCard } from './session-card'
import { ProjectGroup, SessionSection } from './session-list-groups'
import { projects, sessions } from './session-list-samples'
import { backpressurePreview, previewClock } from './session-preview-samples'
import { SessionRow } from './session-row'

export const temporaryProjects = defineFixture({
  width: 1280,
  render: () => (
    <PresentationClock.Provider value={previewClock}>
      <SessionScreen
        collapsed
        defaultSidebarPeek
        statusPreview={<StatusBarDemo planned />}
        sidebar={
          <SessionSection label="Projects">
            <ProjectGroup project={projects.bytebiteCode} onNewSession={() => undefined}>
              <SessionRow underProject session={sessions.designReference} />
              <SessionRow underProject session={sessions.engineIpc} />
              <SessionRow underProject session={sessions.backpressure} preview={backpressurePreview} />
            </ProjectGroup>
            <ProjectGroup project={projects.ledger} onNewSession={() => undefined}>
              <SessionRow underProject session={sessions.idempotency} current />
              <SessionRow underProject session={sessions.flakyTest} />
            </ProjectGroup>
          </SessionSection>
        }
        timeline={settledTurns}
        composer={{}}
      />
    </PresentationClock.Provider>
  )
})

export const activityPreview = defineFixture({
  width: 640,
  render: () => (
    <PresentationClock.Provider value={previewClock}>
      <SidebarFrame>
        <SessionSection label="Recent">
          <SessionCard session={sessions.backpressure} preview={backpressurePreview} />
          <SessionCard session={sessions.designReference} />
          <SessionCard session={sessions.flakyTest} />
        </SessionSection>
      </SidebarFrame>
    </PresentationClock.Provider>
  )
})
