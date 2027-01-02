import { useState } from 'react'
import { ActivityByAttentionSample, ProjectViewSample } from '@/components/session-list/sidebar-samples'
import { ComposeEditSquareIcon } from '@/components/ui/icons'
import { defineFixture } from '@/fixtures/define-fixture'
import type { ActivityFilters } from '@/lib/activity-filters'
import { defaultActivityGrouping } from '@/lib/activity-grouping'
import { SidebarContent } from './sidebar-content'
import { SidebarNavButton } from './sidebar-nav-button'
import { SidebarSearchButton } from './sidebar-search-button'
import { SidebarViewToggle, type SidebarView } from './sidebar-view-toggle'

const options = {
  environment: [
    { id: 'local', label: 'MacBook', laptop: true },
    { id: 'office', label: 'Windows' }
  ],
  project: [{ id: 'bytebite-code', label: 'bytebite-code' }],
  provider: [{ id: 'codex', label: 'Codex' }]
}

function Sidebar({ initial, filtered, open }: { initial: SidebarView; filtered?: boolean; open?: boolean }) {
  const [view, setView] = useState(initial)
  const [grouping, setGrouping] = useState(defaultActivityGrouping)
  const [filters, setFilters] = useState<ActivityFilters>(
    filtered ? { environment: ['office'], status: ['attention'] } : {}
  )
  return (
    <div className="flex h-150 w-70 flex-col bg-sidebar pt-1 text-sidebar-foreground">
      <SidebarContent
        actions={
          <>
            <SidebarViewToggle
              view={view}
              onViewChange={setView}
              defaultOpen={open}
              settings={{
                grouping,
                onGroupingChange: setGrouping,
                filters,
                options,
                onFiltersChange: setFilters
              }}
            />
            <SidebarSearchButton onOpen={() => undefined} />
          </>
        }
        nav={<SidebarNavButton icon={ComposeEditSquareIcon} label="New session" onSelect={() => undefined} />}
      >
        {view === 'projects' ? <ProjectViewSample /> : <ActivityByAttentionSample />}
      </SidebarContent>
    </div>
  )
}

/** Projects, Activity, and Activity with two filters that hide Sessions. */
export const views = defineFixture({
  render: () => (
    <div className="flex gap-6">
      <Sidebar initial="projects" />
      <Sidebar initial="activity" />
      <Sidebar initial="activity" filtered />
    </div>
  )
})

/** What a right-click opens. */
export const menu = defineFixture({ render: () => <Sidebar initial="activity" filtered open /> })
