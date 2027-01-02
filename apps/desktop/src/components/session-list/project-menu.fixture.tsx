import { useState } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import type { ProjectSort } from '@/lib/project-sort'
import { ProjectGroup } from './session-list-groups'
import { projects, sessions } from './session-list-samples'
import { SessionRow } from './session-row'

const noop = () => undefined

function Project() {
  const [sort, setSort] = useState<ProjectSort>('created')
  return (
    <SidebarFrame>
      <ProjectGroup
        project={projects.ledger}
        onToggle={noop}
        onNewSession={noop}
        actions={{ pinned: false, onRename: noop, onPin: noop, onMoveDown: noop, onRemove: noop }}
        sort={{ value: sort, onChange: setSort }}
      >
        <SessionRow underProject session={sessions.idempotency} />
        <SessionRow underProject session={sessions.flakyTest} />
      </ProjectGroup>
    </SidebarFrame>
  )
}

/** Right-click the Project, or press its "···", for its actions and the order of its Sessions. */
export const actions = defineFixture({ render: () => <Project /> })
