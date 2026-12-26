// Settings → Sessions's "Compact idle sessions" (GEN-73, docs/specs/idle-compaction.md, "What is
// visible") in the Conversation group under "Messages sent while the agent works", for placement only.
import { useState } from 'react'
import { modKeyLabel } from '@/lib/platform-keys'
import { defineFixture } from '@/fixtures/define-fixture'
import { appSettingsPages } from './application-settings-samples'
import { CompactIdleSessionsRow, type IdleCompactionView } from './compaction-setting'
import { SettingsPage } from './settings-page'
import { ChoiceRow, SettingsGroup } from './settings-rows'

function Sessions({ mode }: { mode: IdleCompactionView }) {
  const [value, setValue] = useState(mode)
  const [followUp, setFollowUp] = useState<'queue' | 'steer'>('queue')
  return (
    <div className="h-150 overflow-hidden rounded-md border">
      <SettingsPage pageId="sessions" pages={appSettingsPages} onPageChange={() => {}} onClose={() => {}}>
        <SettingsGroup title="Conversation">
          <ChoiceRow
            label="Messages sent while the agent works"
            description={`Queue for the next turn or steer the current one. ${modKeyLabel}Enter does the other for one message.`}
            value={followUp}
            options={{ queue: 'Queue', steer: 'Steer' }}
            onChange={setFollowUp}
          />
          <CompactIdleSessionsRow value={value} onValueChange={setValue} />
        </SettingsGroup>
      </SettingsPage>
    </div>
  )
}

/** The default, While you're away. */
export const compactIdleSessions = defineFixture({ width: 960, render: () => <Sessions mode="beforeCacheExpires" /> })

/** When you return: only before the next message to a stale session. */
export const compactIdleSessionsOnReturn = defineFixture({ width: 960, render: () => <Sessions mode="onReturn" /> })

/** Never: only the user's own /compact compacts. */
export const compactIdleSessionsNever = defineFixture({ width: 960, render: () => <Sessions mode="off" /> })
