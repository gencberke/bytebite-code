// Settings → General's "Compact idle sessions" (GEN-73, docs/specs/idle-compaction.md, "What is
// visible") in the Sessions group after "Resume after usage limits"; the group here shows that row
// for placement only. The note under "Before the cache expires" follows open question 1.
import { useState, type ReactNode } from 'react'
import { Switch } from '@/components/ui/switch'
import { defineFixture } from '@/fixtures/define-fixture'
import { appSettingsPages } from './application-settings-samples'
import { CompactIdleSessionsRow, type IdleCompactionView } from './compaction-setting'
import { SettingsPage } from './settings-page'
import { SettingsGroup, SettingsRow } from './settings-rows'

type Mode = IdleCompactionView

function Page({ children }: { children: ReactNode }) {
  return (
    <div className="h-150 overflow-hidden rounded-md border">
      <SettingsPage pageId="general" pages={appSettingsPages} onPageChange={() => {}} onClose={() => {}}>
        {children}
      </SettingsPage>
    </div>
  )
}

function CompactionRow({ mode }: { mode: Mode }) {
  const [value, setValue] = useState(mode)
  return <CompactIdleSessionsRow value={value} onValueChange={setValue} />
}

function General({ mode }: { mode: Mode }) {
  return (
    <Page>
      <SettingsGroup title="Sessions">
        <SettingsRow label="Resume after usage limits">
          <Switch aria-label="Resume after usage limits" />
        </SettingsRow>
        <CompactionRow mode={mode} />
      </SettingsGroup>
    </Page>
  )
}

/** The default, When you return. */
export const compactIdleSessions = defineFixture({ width: 960, render: () => <General mode="onReturn" /> })

/** Before the cache expires chosen: Codex and Antigravity fall back to When you return. */
export const compactIdleSessionsBeforeExpiry = defineFixture({
  width: 960,
  render: () => <General mode="beforeCacheExpires" />
})

/** Never: only the user's own /compact compacts. */
export const compactIdleSessionsNever = defineFixture({ width: 960, render: () => <General mode="off" /> })
