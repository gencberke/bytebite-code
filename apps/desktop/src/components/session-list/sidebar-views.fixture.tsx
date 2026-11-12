// Compositions of the owner's reference screenshots, built from the session list composites.
// They check rhythm and density; ordering logic belongs to the engine and the screen layer.
import { defineFixture } from '@/fixtures/define-fixture'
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
