// Compositions of the owner's reference screenshots, built from the session list composites.
// They check rhythm and density; ordering logic belongs to the engine and the screen layer.
import { defineFixture } from '@/fixtures/define-fixture'
import { useState } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { PlusIcon } from '@/components/ui/icons'
import { MoreSessions, ProjectGroup, SessionSection } from './session-list-groups'
import { SessionRow } from './session-row'
import { manySessions, projects, sessions } from './session-list-samples'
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
        project={projects.bytebiteCode}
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

/** Recents folds from its heading like a Project (GitHub #5, pending owner review). */
function RecentsFixture({ initiallyExpanded = true }: { initiallyExpanded?: boolean }) {
  const [expanded, setExpanded] = useState(initiallyExpanded)
  return (
    <SidebarFrame>
      <SessionSection
        label="Recents"
        expanded={expanded}
        onToggle={() => setExpanded(!expanded)}
        action={
          <IconButton size="xs" label="New session without a project">
            <PlusIcon />
          </IconButton>
        }
      >
        <SessionRow session={sessions.designReference} />
        <SessionRow session={sessions.engineIpc} />
      </SessionSection>
    </SidebarFrame>
  )
}
export const recentsControls = defineFixture({ render: () => <RecentsFixture /> })
export const recentsFolded = defineFixture({ render: () => <RecentsFixture initiallyExpanded={false} /> })

/**
 * A Project of twelve Sessions (GEN-290, pending owner review): its newest five and the one
 * waiting past them, then Show more; shown in full, then Show less.
 */
function ManySessionsFixture({ initiallyShown }: { initiallyShown: 'first' | 'all' }) {
  const [shown, setShown] = useState(initiallyShown)
  const listed = shown === 'all' ? manySessions : manySessions.filter((s, i) => i < 5 || s.state !== 'idle')
  return (
    <SidebarFrame>
      <ProjectGroup project={projects.bytebiteCode} onNewSession={() => {}}>
        {listed.map((session) => (
          <SessionRow key={session.title} session={session} underProject />
        ))}
        <MoreSessions
          more={manySessions.length - listed.length}
          canShowLess={shown === 'all'}
          underProject
          onShowMore={() => setShown('all')}
          onShowLess={() => setShown('first')}
        />
      </ProjectGroup>
    </SidebarFrame>
  )
}
export const projectShowMore = defineFixture({ render: () => <ManySessionsFixture initiallyShown="first" /> })
export const projectShowLess = defineFixture({ render: () => <ManySessionsFixture initiallyShown="all" /> })
