import { useState } from 'react'
import { useFixtureInput, useFixtureSelect } from 'react-cosmos/client'
import { ApplicationSettings, SettingsSaveStatus } from '@/components/settings/application-settings'
import { applicationSettings } from '@/components/settings/application-settings-samples'
import type { ApplicationSettingsView } from '@/components/settings/application-settings-view'
import {
  general,
  log,
  logFailed,
  saveFailed,
  saving,
  titleUnavailable
} from '@/components/settings/application-settings.fixture'
import { galleryFixture } from './gallery-fixtures'

// The sample always carries a title, so the title handlers can spread it.
type SampleSettings = ApplicationSettingsView & { title: NonNullable<ApplicationSettingsView['title']> }

function InteractiveSettings() {
  const [settings, setSettings] = useState<SampleSettings>(applicationSettings)
  const [saveStatus] = useFixtureSelect('Save status', { options: ['saved', 'saving', 'error'] })
  const [error] = useFixtureInput('Save error', 'Could not save settings. Try again.')
  const [, setRetries] = useFixtureInput('Retry clicks', 0)

  return (
    <div className="flex flex-col items-start gap-3 bg-background p-4 text-foreground">
      <SettingsSaveStatus
        view={{ status: saveStatus, error: saveStatus === 'error' ? error : undefined }}
        onRetry={() => setRetries((count) => count + 1)}
      />
      <ApplicationSettings
        view={settings}
        onKeepRunning={(keepRunning) => setSettings((current) => ({ ...current, keepRunning }))}
        onAutoContinue={(autoContinue) => setSettings((current) => ({ ...current, autoContinue }))}
        onFollowUpBehavior={(followUpBehavior) => setSettings((current) => ({ ...current, followUpBehavior }))}
        onTitleModel={(selected) => setSettings((current) => ({ ...current, title: { ...current.title, selected } }))}
        onTitleEffort={(effort) => setSettings((current) => ({ ...current, title: { ...current.title, effort } }))}
        onEditor={(editor) => setSettings((current) => ({ ...current, editor }))}
      />
    </div>
  )
}

export default {
  General: galleryFixture(general),
  Saving: galleryFixture(saving),
  'Save failed': galleryFixture(saveFailed),
  'Title unavailable': galleryFixture(titleUnavailable),
  Log: galleryFixture(log),
  'Log failed': galleryFixture(logFailed),
  Interactive: InteractiveSettings
}
