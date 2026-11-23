import { defineFixture } from '@/fixtures/define-fixture'
import { SettingsPage } from './settings-page'
import { SessionViewSettings } from './settings-sections'
import { ApplicationSettings, SettingsSaveStatus } from './application-settings'
import { LocalErrorLog } from './local-error-log'
import { applicationSettings, errorLog } from './application-settings-samples'
import type { ApplicationSettingsView, ErrorLogView } from './application-settings-view'

function Sample({
  view = applicationSettings,
  logView = { status: 'closed', path: '', content: '' }
}: {
  view?: ApplicationSettingsView
  logView?: ErrorLogView
}) {
  return (
    <div className="h-190 w-275">
      <SettingsPage
        pageId="general"
        pages={['general', 'session-view', 'providers']}
        onPageChange={() => {}}
        onClose={() => {}}
      >
        <SettingsSaveStatus view={view.save} onRetry={() => {}} />
        <ApplicationSettings
          view={view}
          onKeepRunning={() => {}}
          onAutoContinue={() => {}}
          onFollowUpBehavior={() => {}}
          onTitleModel={() => {}}
          onTitleEffort={() => {}}
          onEditor={() => {}}
          onDefaultPermissions={() => {}}
        />
        <LocalErrorLog view={logView} onOpen={() => {}} onClose={() => {}} onRetry={() => {}} />
      </SettingsPage>
    </div>
  )
}
export const general = defineFixture({ render: () => <Sample /> })
// The connected rollout uses the selected General anatomy with the capabilities backed by the engine.
function ConnectedSample({ page, failed = false }: { page: 'general' | 'session-view'; failed?: boolean }) {
  return (
    <SettingsPage
      className="h-dvh w-dvw"
      pageId={page}
      pages={['general', 'appearance', 'session-view', 'providers']}
      onPageChange={() => {}}
      onClose={() => {}}
      responsive
    >
      <SettingsSaveStatus
        view={failed ? { status: 'error', error: 'Settings write test failure' } : { status: 'saved' }}
        onRetry={() => {}}
      />
      {page === 'general' ? (
        <ApplicationSettings view={{ autoContinue: true, save: { status: 'saved' } }} onAutoContinue={() => {}} />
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
