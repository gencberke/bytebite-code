import { defineFixture } from '@/fixtures/define-fixture'
import { SettingsPage } from './settings-page'
import { SessionViewSettings } from './settings-sections'
import { ApplicationSettings, GeneralSettings, settingsSections, SettingsSaveStatus } from './application-settings'
import { LocalErrorLog } from './local-error-log'
import { applicationSettings, appSettingsPages, errorLog } from './application-settings-samples'
import type { ApplicationSettingsView, ErrorLogView } from './application-settings-view'
import { ActionErrorNotice } from '@/components/session-timeline/state-notices'
import { sidebarPreferenceFailed } from '@/components/session-list/session-list-wording'
import { useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { SettingsWindow } from './settings-window'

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
        sections={settingsSections(page, view, { diagnostics: true })}
        saveStatus={<SettingsSaveStatus view={view.save} onRetry={() => {}} />}
      >
        {page === 'general' ? (
          <>
            <GeneralSettings view={view} onSidebar={() => {}} onEditor={() => {}} onFileLinkTarget={() => {}} />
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
      sections={settingsSections(page, applicationSettings)}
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
export const providerLogs = defineFixture({render: () => <Sample providerLogs={async () => undefined} />})
export const providerLogsFailed = defineFixture({render: () => <Sample providerLogs={async () => {throw new Error('Unavailable')}} />})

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
function PageNavigation({
  page = 'general',
  failed = false,
  onClose
}: {
  page?: 'general' | 'sessions'
  failed?: boolean
  onClose?: () => void
}) {
  const view: ApplicationSettingsView = {
    ...withSidebar,
    autoContinue: true,
    keepRunning: true,
    idleCompaction: 'beforeCacheExpires',
    autoResumeLimited: false,
    save: failed ? { status: 'error', error: 'Settings write test failure' } : { status: 'saved' }
  }
  const ignore = () => {}
  return (
    <SettingsPage
      className={onClose ? undefined : 'h-dvh w-dvw'}
      focusOnMount={Boolean(onClose)}
      pageId={page}
      pages={appSettingsPages}
      sections={settingsSections(page, view, { diagnostics: true })}
      saveStatus={<SettingsSaveStatus view={view.save} onRetry={ignore} />}
      onPageChange={ignore}
      onClose={onClose ?? ignore}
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
          <GeneralSettings view={view} onSidebar={ignore} onEditor={ignore} onFileLinkTarget={ignore} />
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

// GEN-299. Open each export in isolation to exercise the dialog's focus and Escape behavior.
function CurrentSettingsWindow({ sessionView = false }: { sessionView?: boolean }) {
  // Do not stack modal focus traps over the whole file in gallery mode.
  const [open, setOpen] = useState(() => new URLSearchParams(window.location.search).has('state'))
  const [failed, setFailed] = useState(true)
  const close = () => setOpen(false)
  if (!open) return <Button onClick={() => setOpen(true)}>Open settings</Button>
  return (
    <SettingsWindow onClose={close}>
      {sessionView ? (
        <SettingsPage
          pageId="session-view"
          pages={appSettingsPages}
          focusOnMount
          onClose={close}
          onPageChange={() => {}}
          saveStatus={
            <SettingsSaveStatus
              view={failed ? { status: 'error', error: 'Settings write test failure' } : { status: 'saved' }}
              onRetry={() => setFailed(false)}
            />
          }
        >
          <SessionViewSettings
            detail={{ reasoning: 'folded', toolCalls: 'folded', commandOutput: 'open' }}
            onDetailChange={() => {}}
          />
        </SettingsPage>
      ) : (
        <PageNavigation onClose={close} />
      )}
    </SettingsWindow>
  )
}

export const generalWindow = defineFixture({ render: () => <CurrentSettingsWindow /> })
export const sessionViewSaveFailedWindow = defineFixture({ render: () => <CurrentSettingsWindow sessionView /> })
