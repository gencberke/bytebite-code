import { defineFixture } from '@/fixtures/define-fixture'
import { SettingsPage } from './settings-page'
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
