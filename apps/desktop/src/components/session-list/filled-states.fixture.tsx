// PLANNED (D-104, approved by the owner 2026-12-31): state marks are filled, every other icon stays
// in line. The app does not do this yet. Delete this preview when the marks are built.
import type { ReactNode } from 'react'
import { SessionScreen, settledTurns } from '@/components/app-shell/session-screen-demo'
import { ProviderManagement } from '@/components/settings/provider-management'
import { providerEntries } from '@/components/settings/provider-management-samples'
import { SettingsPage } from '@/components/settings/settings-page'
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { filledStates } from './filled-states'
import { ProjectGroup, SessionSection } from './session-list-groups'
import { projects, providers } from './session-list-samples'
import type { ProviderView, SessionState } from './session-list-view'
import { SessionRow } from './session-row'

const noop = () => undefined

// A Session's state appears in rows, cards and tabs; a provider's in Settings and the status bar.
const session = '[data-slot="session-state-icon"]'
const provider = ':is([data-slot="settings-content"], [data-slot="status-bar"])'
const providerMarks = /^(check-circle|x-circle|exclamation-mark-circle|warning)$/

// The real components keep rendering their own icons; a mask repaints the marks inside the frame.
// Keyline's full circles are 22px on the 24px grid and the app's are 20px, so they draw at 91%.
const style = Object.entries(filledStates)
  .map(([slug, body]) => {
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">${body}</svg>`
    const scopes = providerMarks.test(slug) ? `:is(${session}, ${provider})` : session
    const mark = `[data-filled-states] ${scopes} [data-icon="${slug}"]`
    const size = slug === 'warning' ? '100%' : '91%'
    return `${mark} { background: currentColor; mask: url("data:image/svg+xml,${encodeURIComponent(svg)}") center / ${size} no-repeat }
${mark} > * { display: none }`
  })
  .join('\n')

function Filled({ children }: { children: ReactNode }) {
  return (
    <div data-filled-states>
      <style>{style}</style>
      {children}
    </div>
  )
}

const { claude, codex, antigravity, opencode } = providers
const rows: [title: string, provider: ProviderView, state: SessionState][] = [
  ['Refine the session list', claude, 'done'],
  ['Which cache should we keep?', codex, 'needs-answer'],
  ['Run the migration tests', antigravity, 'needs-approval'],
  ['Review the release notes', claude, 'paused'],
  ['Fix the settlement test', opencode, 'error'],
  ['Summarize the usage page', codex, 'limited'],
  ['Port the engine to Rust', codex, 'working'],
  ['Index the thesis notes', claude, 'background'],
  ['Map settlement states', claude, 'failed'],
  ['Compare related work', codex, 'delivery-unconfirmed'],
  ['Compare panel layouts', claude, 'idle']
]

function SessionList() {
  return (
    <SessionSection label="Projects" headless>
      <ProjectGroup project={projects.bytebiteCode} onNewSession={noop}>
        {rows.map(([title, provider, state], index) => (
          <SessionRow
            key={title}
            session={{ title, provider, state, unread: false, timeLabel: '1h', childCount: 0 }}
            current={index === 0}
            underProject
          />
        ))}
      </ProjectGroup>
    </SessionSection>
  )
}

/** Every Session state: today's marks at the left, the approved ones at the right. */
export const comparison = defineFixture({
  render: () => (
    <div className="flex gap-8">
      <SidebarFrame>
        <SessionList />
      </SidebarFrame>
      <Filled>
        <SidebarFrame>
          <SessionList />
        </SidebarFrame>
      </Filled>
    </div>
  )
})

/** Rows and tabs in the window; the transcript and every other icon stay in line. */
export const inApp = defineFixture({
  width: 1280,
  render: () => (
    <Filled>
      <SessionScreen sidebar={<SessionList />} timeline={settledTurns} composer={{}} />
    </Filled>
  )
})

const statuses = ['ready', 'signed-out', 'unsupported', 'incompatible'] as const

/** A provider's status takes the same marks. */
export const providerStatus = defineFixture({
  width: 1100,
  render: () => (
    <Filled>
      <div className="h-150">
        <SettingsPage pageId="providers" onPageChange={noop} onClose={noop}>
          <ProviderManagement
            instances={providerEntries.map((entry, index) => ({ ...entry, status: statuses[index] ?? 'ready' }))}
            removed={[]}
            onSave={async () => ({})}
            onRestore={async () => undefined}
            onSignIn={async () => undefined}
            onRemove={async () => undefined}
            onCancelSignIn={noop}
            onCheck={noop}
            onUpdate={noop}
            onUpdateAll={noop}
            onRetryCheck={noop}
            updateChecks={{ enabled: true, onChange: noop }}
          />
        </SettingsPage>
      </div>
    </Filled>
  )
})
