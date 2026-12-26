import { defineFixture } from '@/fixtures/define-fixture'
import { SettingsDemo } from './settings-demo'
import type { SettingsPageId } from './settings-view'

function preview(pageId: SettingsPageId, failed = false) {
  return defineFixture({
    width: failed ? 520 : 960,
    render: () => (
      <div className="grid h-168 max-h-full grid-cols-1 grid-rows-1 overflow-hidden rounded-xl border">
        <SettingsDemo pageId={pageId} failed={failed} />
      </div>
    )
  })
}
export const groupedGeneral = preview('general')
export const groupedAppearance = preview('appearance')
export const groupedScene = preview('scene')
export const groupedNotifications = preview('notifications')
export const groupedProviders = preview('providers')
export const groupedTranscript = preview('session-view')
export const groupedDashboard = preview('dashboard')
export const groupedSessions = preview('sessions')
export const groupedArchive = preview('archive')
export const groupedSaveFailed = preview('sessions', true)
export const groupedSessionsNarrow = defineFixture({
  width: 520,
  render: () => (
    <div className="grid h-168 max-h-full grid-cols-1 grid-rows-1 overflow-hidden rounded-xl border">
      <SettingsDemo pageId="sessions" />
    </div>
  )
})
