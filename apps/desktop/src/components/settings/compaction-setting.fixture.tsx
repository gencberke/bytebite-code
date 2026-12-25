// Settings → Sessions's "Compact idle sessions" (GEN-73, docs/specs/idle-compaction.md, "What is
// visible") in the Sessions group between "Resume after usage limits" and "Messages sent while the
// agent works", its neighbours as the Sessions page shows them, for placement only.
import { useState, type ReactNode } from 'react'
import { Switch } from '@/components/ui/switch'
import { modKeyLabel } from '@/lib/platform-keys'
import { defineFixture } from '@/fixtures/define-fixture'
import { appSettingsPages } from './application-settings-samples'
import { CompactIdleSessionsRow, type IdleCompactionView } from './compaction-setting'
import { SettingsPage } from './settings-page'
import { SettingsChoice, SettingsGroup, SettingsRow } from './settings-rows'

type Mode = IdleCompactionView

function Page({ children }: { children: ReactNode }) {
  return (
    <div className="h-150 overflow-hidden rounded-md border">
      <SettingsPage
        pageId="sessions"
        sections={['Sessions']}
        pages={appSettingsPages}
        onPageChange={() => {}}
        onClose={() => {}}
      >
        {children}
      </SettingsPage>
    </div>
  )
}

function CompactionRow({ mode }: { mode: Mode }) {
  const [value, setValue] = useState(mode)
  return <CompactIdleSessionsRow value={value} onValueChange={setValue} />
}

function Sessions({ mode }: { mode: Mode }) {
  return (
    <Page>
      <SettingsGroup title="Sessions">
        <SettingsRow
          label="Resume after usage limits"
          description="Continue a session once when its usage limit resets. You can cancel it in each session."
        >
          <Switch aria-label="Resume after usage limits" checked />
        </SettingsRow>
        <CompactionRow mode={mode} />
        <SettingsRow
          label="Messages sent while the agent works"
          description={`Queue them for the next turn or steer the current one. Press ${modKeyLabel}Enter to do the other for one message.`}
        >
          <SettingsChoice
            label="Messages sent while the agent works"
            value="queue"
            choices={[
              { value: 'queue', label: 'Queue' },
              { value: 'steer', label: 'Steer' }
            ]}
            onValueChange={() => {}}
          />
        </SettingsRow>
      </SettingsGroup>
    </Page>
  )
}

/** The default, While you're away. */
export const compactIdleSessions = defineFixture({ width: 960, render: () => <Sessions mode="beforeCacheExpires" /> })

/** When you return: only before the next message to a stale session. */
export const compactIdleSessionsOnReturn = defineFixture({ width: 960, render: () => <Sessions mode="onReturn" /> })

/** Never: only the user's own /compact compacts. */
export const compactIdleSessionsNever = defineFixture({ width: 960, render: () => <Sessions mode="off" /> })
