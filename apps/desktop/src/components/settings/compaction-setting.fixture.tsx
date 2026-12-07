// Pending (GEN-73): Settings → General's "Compact idle sessions" (docs/specs/idle-compaction.md,
// "What is visible"), drawn with the select row recipe of Default permissions. It joins the
// Sessions group after "Resume after usage limits"; the group here shows that row for placement
// only. Nothing is wired. The label, description and options are the spec's (after T3 Code); the
// note under "Before the cache expires" follows open question 1's recommendation; it carries the
// spec option's "(Claude Code)", which the 256 px select cuts off.
import type { ReactNode } from 'react'
import { NativeSelect } from '@/components/ui/native-select'
import { Switch } from '@/components/ui/switch'
import { defineFixture } from '@/fixtures/define-fixture'
import { appSettingsPages } from './application-settings-samples'
import { SettingsPage } from './settings-page'
import { SettingsGroup, SettingsRow } from './settings-rows'

type Mode = 'onReturn' | 'beforeCacheExpires' | 'off'

const modes: { value: Mode; label: string }[] = [
  { value: 'onReturn', label: 'When you return' },
  { value: 'beforeCacheExpires', label: 'Before the cache expires' },
  { value: 'off', label: 'Never' }
]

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
  return (
    <SettingsRow
      label="Compact idle sessions"
      description={
        <>
          <span className="block">
            When to compact an idle session over 200,000 tokens: when you return, just before its prompt cache expires,
            or never.
          </span>
          {mode === 'beforeCacheExpires' ? (
            <span className="mt-1 block">
              Only Claude Code reports when its cache expires; Codex and Antigravity compact when you return.
            </span>
          ) : null}
        </>
      }
    >
      <NativeSelect aria-label="Compact idle sessions" className="w-64 shrink-0" defaultValue={mode}>
        {modes.map((entry) => (
          <option key={entry.value} value={entry.value}>
            {entry.label}
          </option>
        ))}
      </NativeSelect>
    </SettingsRow>
  )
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
