import { defineFixture } from '@/fixtures/define-fixture'
import { SettingsPage } from './settings-page'
import { SessionViewSettings } from './settings-sections'
import { ApplicationSettings, SettingsSaveStatus } from './application-settings'
import { LocalErrorLog } from './local-error-log'
import { applicationSettings, appSettingsPages, errorLog } from './application-settings-samples'
import type { ApplicationSettingsView, ErrorLogView } from './application-settings-view'
import { ActionErrorNotice } from '@/components/session-timeline/state-notices'
import { sidebarPreferenceFailed } from '@/components/session-list/session-list-wording'
import type { ReactNode } from 'react'

function Sample({
  view = applicationSettings,
  logView = { status: 'closed', path: '', content: '' },
  notice
}: {
  view?: ApplicationSettingsView
  logView?: ErrorLogView
  notice?: ReactNode
}) {
  return (
    <div className="h-190 w-275">
      <SettingsPage
        pageId="general"
        pages={appSettingsPages}
        onPageChange={() => {}}
        onClose={() => {}}
        notice={notice}
      >
        <SettingsSaveStatus view={view.save} onRetry={() => {}} />
        <ApplicationSettings
          view={view}
          onSidebar={() => {}}
          onKeepRunning={() => {}}
          onAutoContinue={() => {}}
          onFollowUpBehavior={() => {}}
          onTitleModel={() => {}}
          onTitleEffort={() => {}}
          onEditor={() => {}}
          onDefaultPermission={() => {}}
        />
        <LocalErrorLog view={logView} onOpen={() => {}} onClose={() => {}} onRetry={() => {}} />
      </SettingsPage>
    </div>
  )
}
export const general = defineFixture({ render: () => <Sample /> })
// Design (pending, GEN-77): the connected Sidebar rows of `settings:general` at the top of this page,
// and a sidebar choice the engine refused, reported where the user is, as other sidebar actions are.
const withSidebar: ApplicationSettingsView = {
  ...applicationSettings,
  sidebar: { sidebarView: 'activity' }
}
export const sidebarRows = defineFixture({ render: () => <Sample view={withSidebar} /> })
export const sidebarSaveFailed = defineFixture({
  render: () => (
    <Sample
      view={withSidebar}
      notice={<ActionErrorNotice error={sidebarPreferenceFailed('Settings storage is read-only.')} />}
    />
  )
})
// The Settings window at its own size, as the app opens it; native parity compares these with the
// app's window (`tests/native/ui-parity.mjs`, case `settings`). General shows today's page.
function ConnectedSample({
  page,
  failed = false,
  autoResumeLimited
}: {
  page: 'general' | 'session-view'
  failed?: boolean
  autoResumeLimited?: boolean
}) {
  return (
    <SettingsPage
      className="h-dvh w-dvw"
      pageId={page}
      pages={appSettingsPages}
      onPageChange={() => {}}
      onClose={() => {}}
      responsive
    >
      <SettingsSaveStatus
        view={failed ? { status: 'error', error: 'Settings write test failure' } : { status: 'saved' }}
        onRetry={() => {}}
      />
      {page === 'general' ? (
        <ApplicationSettings
          view={{ ...applicationSettings, autoContinue: true, autoResumeLimited, save: { status: 'saved' } }}
          onSidebar={() => {}}
          onKeepRunning={() => {}}
          onAutoContinue={() => {}}
          onAutoResumeLimited={() => {}}
          onFollowUpBehavior={() => {}}
          onTitleModel={() => {}}
          onTitleEffort={() => {}}
          onEditor={() => {}}
          onDefaultPermission={() => {}}
        />
      ) : (
        <SessionViewSettings
          detail={{ reasoning: 'folded', toolCalls: failed ? 'folded' : 'open', commandOutput: 'open' }}
          onDetailChange={() => {}}
        />
      )}
    </SettingsPage>
  )
}
export const connectedGeneral = defineFixture({ render: () => <ConnectedSample page="general" /> })
export const connectedSessionView = defineFixture({ render: () => <ConnectedSample page="session-view" /> })
export const connectedSaveFailed = defineFixture({ render: () => <ConnectedSample page="session-view" failed /> })
// Pending (GEN-72): the switch that resumes a Session once when its usage limit resets, off by default.
export const resumeAfterLimits = defineFixture({
  render: () => <ConnectedSample page="general" autoResumeLimited={false} />
})

export const saving = defineFixture({
  render: () => <Sample view={{ ...applicationSettings, save: { status: 'saving' } }} />
})
export const saveFailed = defineFixture({
  render: () => (
    <Sample
      view={{ ...applicationSettings, save: { status: 'error', error: 'Could not save settings. Try again.' } }}
    />
  )
})
export const titleUnavailable = defineFixture({
  render: () => (
    <Sample
      view={{
        ...applicationSettings,
        title: {
          ...applicationSettings.title,
          notice: 'The selected model is unavailable. New Sessions use their first message as a title.'
        }
      }}
    />
  )
})
export const titleProviderUnavailable = defineFixture({
  render: () => (
    <Sample
      view={{
        ...applicationSettings,
        title: {
          ...applicationSettings.title,
          notice:
            'Codex uses a custom endpoint. Choose a title model that uses the built-in endpoint. New Sessions use their first message as a title.'
        }
      }}
    />
  )
})
// Pending native Settings comparisons for GEN-26.
const connectedTitle = {
  selected: 'alternate',
  choices: [{ id: 'alternate', label: 'Codex · Default · Alternate' }],
  effort: 'high',
  efforts: ['low', 'high']
}
export const titleNotSelected = defineFixture({
  render: () => (
    <Sample
      view={{
        autoContinue: false,
        save: { status: 'saved' },
        title: {
          ...connectedTitle,
          selected: '',
          effort: null,
          efforts: [],
          notice: 'New Sessions use their first message as a title.'
        }
      }}
    />
  )
})
export const titleSelected = defineFixture({
  render: () => <Sample view={{ autoContinue: false, save: { status: 'saved' }, title: connectedTitle }} />
})
export const titleEndpointUnavailable = defineFixture({
  render: () => (
    <Sample
      view={{
        autoContinue: false,
        save: { status: 'saved' },
        title: {
          ...connectedTitle,
          notice:
            'Codex uses a custom endpoint. Choose a title model that uses the built-in endpoint. New Sessions use their first message as a title.'
        }
      }}
    />
  )
})
export const log = defineFixture({ render: () => <Sample logView={errorLog} /> })
export const logFailed = defineFixture({
  render: () => <Sample logView={{ ...errorLog, status: 'error', error: 'The local error log could not be read.' }} />
})

// Pending GEN-27 comparisons with the real host's empty, warning and retry states.
const localLogPath = '~/Library/Application Support/dev.bytebite.code/diagnostics/errors.jsonl'
export const connectedLogEmpty = defineFixture({
  render: () => <Sample logView={{ status: 'ready', path: localLogPath, content: '' }} />
})
export const connectedLogWarning = defineFixture({
  render: () => (
    <Sample
      logView={{
        status: 'ready',
        path: localLogPath,
        content:
          '2026-11-20T12:00:00Z [provider.check] Codex check failed. Check its installation and sign-in, then retry in Settings.',
        warning: 'Some stored entries could not be read.'
      }}
    />
  )
})
export const connectedLogFailed = defineFixture({
  render: () => (
    <Sample
      logView={{
        status: 'error',
        path: '',
        content: '',
        error: 'The local error log file could not be read. Check application data permissions and retry.'
      }}
    />
  )
})
