// Compositions of the owner's reference screenshots, built from the session list composites.
// They check rhythm and density; ordering logic belongs to the engine and the screen layer.
import { defineFixture } from '@/fixtures/define-fixture'
import { useState } from 'react'
import { ProjectGroup } from './session-list-groups'
import { SessionRow } from './session-row'
import { projects, sessions } from './session-list-samples'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { ActivityByAttentionSample, ActivityByLastActivitySample, ProjectViewSample } from './sidebar-samples'

export const projectView = defineFixture({
  render: () => (
    <SidebarFrame>
      <ProjectViewSample />
    </SidebarFrame>
  )
})

export const activityByAttention = defineFixture({
  render: () => (
    <SidebarFrame>
      <ActivityByAttentionSample />
    </SidebarFrame>
  )
})

export const activityByLastActivity = defineFixture({
  render: () => (
    <SidebarFrame>
      <ActivityByLastActivitySample />
    </SidebarFrame>
  )
})

function GroupControlsFixture({ initiallyExpanded = true }: { initiallyExpanded?: boolean }) {
  const [expanded, setExpanded] = useState(initiallyExpanded)
  return (
    <SidebarFrame>
      <ProjectGroup
        project={projects.sphyrna}
        expanded={expanded}
        onToggle={() => setExpanded(!expanded)}
        onNewSession={() => {}}
        actions={{
          pinned: false,
          onRename: () => {},
          onPin: () => {},
          onMoveUp: () => {},
          onMoveDown: () => {},
          onRemove: () => {}
        }}
      >
        <SessionRow session={sessions.designReference} underProject />
        <SessionRow session={sessions.engineIpc} underProject />
      </ProjectGroup>
    </SidebarFrame>
  )
}
export const projectGroupControls = defineFixture({ render: () => <GroupControlsFixture /> })
export const projectGroupFolded = defineFixture({ render: () => <GroupControlsFixture initiallyExpanded={false} /> })
