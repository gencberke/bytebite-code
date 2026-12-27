import { useState, type ReactNode } from 'react'
import { sidebarPreferenceFailed } from '@/components/session-list/session-list-wording'
import { ActionErrorNotice } from '@/components/session-timeline/state-notices'
import { defineFixture } from '@/fixtures/define-fixture'
import { defaultSessionCards, type SessionCardPreferences } from '@/lib/session-card-layout'
import { appSettingsPages } from './application-settings-samples'
import { SettingsPage } from './settings-page'
import { SidebarSettings } from './sidebar-settings'

function Page({
  view = 'activity',
  notice,
  ...cards
}: Partial<SessionCardPreferences> & { view?: 'projects' | 'activity'; notice?: ReactNode }) {
  const [value, setValue] = useState({ view, cards: { ...defaultSessionCards, ...cards } })
  return (
    <div className="h-240 overflow-hidden rounded-xl bg-panel">
      <SettingsPage
        pageId="sidebar"
        pages={appSettingsPages}
        onPageChange={() => undefined}
        onClose={() => undefined}
        notice={notice}
      >
        <SidebarSettings value={value} onChange={(patch) => setValue({ ...value, ...patch })} />
      </SettingsPage>
    </div>
  )
}

export const latestReply = defineFixture({ width: 1100, render: () => <Page /> })
export const harnessAtEnd = defineFixture({ width: 1100, render: () => <Page harness="end" /> })
export const projects = defineFixture({ width: 1100, render: () => <Page view="projects" /> })
export const narrow = defineFixture({ width: 620, render: () => <Page layout="details" /> })
/** A refused save shows where the user is, as other sidebar actions do. */
export const saveFailed = defineFixture({
  width: 1100,
  render: () => (
    <Page notice={<ActionErrorNotice error={sidebarPreferenceFailed('Settings storage is read-only.')} />} />
  )
})
