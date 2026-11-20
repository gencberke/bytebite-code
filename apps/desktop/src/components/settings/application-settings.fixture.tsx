import { defineFixture } from '@/fixtures/define-fixture'
import { SettingsPage } from './settings-page'
import { SessionViewSettings } from './settings-sections'
import { ApplicationSettings, ErrorLogDialog, SettingsSaveStatus } from './application-settings'
import { applicationSettings, errorLog } from './application-settings-samples'
import type { ApplicationSettingsView } from './application-settings-view'

function Sample({ view = applicationSettings }: { view?: ApplicationSettingsView }) {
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
          onTitleModel={() => {}}
          onTitleEffort={() => {}}
          onEditor={() => {}}
          onOpenLog={() => {}}
        />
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
export const log = defineFixture({
  render: () => (
    <>
      <Sample />
      <ErrorLogDialog view={errorLog} onClose={() => {}} onRetry={() => {}} />
    </>
  )
})
export const logFailed = defineFixture({
  render: () => (
    <>
      <Sample />
      <ErrorLogDialog
        view={{ ...errorLog, status: 'error', error: 'The local error log could not be read.' }}
        onClose={() => {}}
        onRetry={() => {}}
      />
    </>
  )
})
