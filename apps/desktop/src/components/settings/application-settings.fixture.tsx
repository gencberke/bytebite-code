import { defineFixture } from '@/fixtures/define-fixture'
import { SettingsPage } from './settings-page'
import { SessionViewSettings } from './settings-sections'
import { ApplicationSettings, GeneralSettings, SettingsSaveStatus } from './application-settings'
import { LocalErrorLog } from './local-error-log'
import { applicationSettings, appSettingsPages, errorLog } from './application-settings-samples'
import type { ApplicationSettingsView, ErrorLogView } from './application-settings-view'
import type { ReactNode } from 'react'

function Sample({
  page = 'general',
  view = applicationSettings,
  providerLogs,
  logView,
  notice
}: {
  page?: 'general' | 'sessions'
  view?: ApplicationSettingsView
  providerLogs?: () => Promise<void>
  logView?: ErrorLogView
  notice?: ReactNode
}) {
  return (
    <div className="h-190 w-275">
      <SettingsPage
        pageId={page}
        pages={appSettingsPages}
        onPageChange={() => {}}
        onClose={() => {}}
        notice={notice}
        saveStatus={<SettingsSaveStatus view={view.save} onRetry={() => {}} />}
      >
        {page === 'general' ? (
          <>
            <GeneralSettings view={view} onEditor={() => {}} onFileLinkTarget={() => {}} />
            <LocalErrorLog
              onOpenProviderLogs={providerLogs}
              view={logView ?? { status: 'closed', path: '', content: '' }}
              onOpen={() => {}}
              onClose={() => {}}
              onRetry={() => {}}
            />
          </>
        ) : (
          <ApplicationSettings
            view={view}
            onKeepRunning={() => {}}
            onAutoContinue={() => {}}
            onFollowUpBehavior={() => {}}
            onTitleModel={() => {}}
            onTitleEffort={() => {}}
            onDefaultPermission={() => {}}
          />
        )}
      </SettingsPage>
    </div>
  )
}
export const general = defineFixture({ render: () => <Sample /> })
// The Settings window at its own size, as the app opens it; native parity compares these with the
// app's window. Keep the earlier scrolling-status examples alongside the current ones.
function ConnectedSample({
  page,
  failed = false,
  pinned = false,
  autoResumeLimited
}: {
  page: 'sessions' | 'session-view'
  failed?: boolean
  pinned?: boolean
  autoResumeLimited?: boolean
}) {
  const status = (
    <SettingsSaveStatus
      view={failed ? { status: 'error', error: 'Settings write test failure' } : { status: 'saved' }}
      onRetry={() => {}}
    />
  )
  return (
    <SettingsPage
      className="h-dvh w-dvw"
      pageId={page}
      pages={appSettingsPages}
      onPageChange={() => {}}
      onClose={() => {}}
      saveStatus={pinned ? status : undefined}
    >
      {!pinned && status}
      {page === 'sessions' ? (
        <ApplicationSettings
          view={{ ...applicationSettings, autoContinue: true, autoResumeLimited, save: { status: 'saved' } }}
          onKeepRunning={() => {}}
          onAutoContinue={() => {}}
          onAutoResumeLimited={() => {}}
          onFollowUpBehavior={() => {}}
          onTitleModel={() => {}}
          onTitleEffort={() => {}}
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
export const pinnedSessionView = defineFixture({ render: () => <ConnectedSample page="session-view" pinned /> })
export const pinnedSaveFailed = defineFixture({ render: () => <ConnectedSample page="session-view" pinned failed /> })
export const connectedGeneral = defineFixture({ render: () => <PageNavigation /> })
export const connectedSessionView = defineFixture({ render: () => <ConnectedSample page="session-view" /> })
export const connectedSaveFailed = defineFixture({ render: () => <ConnectedSample page="session-view" failed /> })
// Pending (GEN-72): the switch that resumes a Session once when its usage limit resets, off by default.
export const resumeAfterLimits = defineFixture({
  render: () => <ConnectedSample page="sessions" autoResumeLimited={false} />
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
      page="sessions"
      view={{
        ...applicationSettings,
        title: {
          ...applicationSettings.title,
          notice: 'The selected model is unavailable. New sessions use their first message as a title.'
        }
      }}
    />
  )
})
export const titleProviderUnavailable = defineFixture({
  render: () => (
    <Sample
      page="sessions"
      view={{
        ...applicationSettings,
        title: {
          ...applicationSettings.title,
          notice:
            'Codex uses a custom endpoint. Choose a title model that uses the built-in endpoint. New sessions use their first message as a title.'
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
      page="sessions"
      view={{
        autoContinue: false,
        save: { status: 'saved' },
        title: {
          ...connectedTitle,
          selected: '',
          effort: null,
          efforts: [],
          notice: 'New sessions use their first message as a title.'
        }
      }}
    />
  )
})
export const titleSelected = defineFixture({
  render: () => (
    <Sample page="sessions" view={{ autoContinue: false, save: { status: 'saved' }, title: connectedTitle }} />
  )
})
export const titleEndpointUnavailable = defineFixture({
  render: () => (
    <Sample
      page="sessions"
      view={{
        autoContinue: false,
        save: { status: 'saved' },
        title: {
          ...connectedTitle,
          notice:
            'Codex uses a custom endpoint. Choose a title model that uses the built-in endpoint. New sessions use their first message as a title.'
        }
      }}
    />
  )
})
// GEN-81 pending. The separate row never opens a real directory in the gallery.
export const providerLogs = defineFixture({ render: () => <Sample providerLogs={async () => undefined} /> })
export const providerLogsFailed = defineFixture({
  render: () => (
    <Sample
      providerLogs={async () => {
        throw new Error('Unavailable')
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

// GEN-299. The connected General destinations in a window-sized viewport.
function PageNavigation({ page = 'general', failed = false }: { page?: 'general' | 'sessions'; failed?: boolean }) {
  const view: ApplicationSettingsView = {
    ...applicationSettings,
    autoContinue: true,
    keepRunning: true,
    idleCompaction: 'beforeCacheExpires',
    autoResumeLimited: false,
    save: failed ? { status: 'error', error: 'Settings write test failure' } : { status: 'saved' }
  }
  const ignore = () => {}
  return (
    <SettingsPage
      className="h-dvh w-dvw"
      pageId={page}
      pages={appSettingsPages}
      saveStatus={<SettingsSaveStatus view={view.save} onRetry={ignore} />}
      onPageChange={ignore}
      onClose={ignore}
    >
      {page === 'sessions' ? (
        <ApplicationSettings
          view={view}
          onKeepRunning={ignore}
          onAutoContinue={ignore}
          onAutoResumeLimited={ignore}
          onIdleCompaction={ignore}
          onFollowUpBehavior={ignore}
          onTitleModel={ignore}
          onTitleEffort={ignore}
          onDefaultPermission={ignore}
        />
      ) : (
        <>
          <GeneralSettings view={view} onEditor={ignore} onFileLinkTarget={ignore} />
          <LocalErrorLog
            view={{ status: 'closed', path: '', content: '' }}
            onOpen={ignore}
            onClose={ignore}
            onRetry={ignore}
          />
        </>
      )}
    </SettingsPage>
  )
}

export const sessionsNavigation = defineFixture({ render: () => <PageNavigation page="sessions" /> })
export const generalNavigation = defineFixture({ render: () => <PageNavigation /> })
export const generalNavigationFailed = defineFixture({ render: () => <PageNavigation failed /> })

/** Session view with a refused save: the save status and its Retry stay under the page. */
export const sessionViewSaveFailed = defineFixture({
  render: () => (
    <SettingsPage
      className="h-dvh w-dvw"
      pageId="session-view"
      pages={appSettingsPages}
      onClose={() => {}}
      onPageChange={() => {}}
      saveStatus={
        <SettingsSaveStatus view={{ status: 'error', error: 'Settings write test failure' }} onRetry={() => {}} />
      }
    >
      <SessionViewSettings
        detail={{ reasoning: 'folded', toolCalls: 'folded', commandOutput: 'open' }}
        onDetailChange={() => {}}
      />
    </SettingsPage>
  )
})
