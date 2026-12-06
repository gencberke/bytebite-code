// Design (pending, GEN-45): the Archive rows and the Archived sessions list in Settings → General,
import { appSettingsPages } from './application-settings-samples'
// below the approved General groups. Off is the default and turning it on proposes seven days
// (proposed, built as the default); a refused save is reported as other preference failures are.
import type { ReactNode } from 'react'
import { ActionErrorNotice } from '@/components/session-timeline/state-notices'
import { defineFixture } from '@/fixtures/define-fixture'
import { SettingsPage } from './settings-page'
import { SettingsSaveStatus } from './application-settings'
import { ArchivedSessionsGroup, AutomaticArchiveGroup } from './session-archive-settings'
import { archivedRows } from './session-archive-samples'
import type { ArchivedSessionsView, AutomaticArchiveView } from './session-archive-view'
import { automaticArchiveFailed } from './session-archive-wording'

function Sample({
  automatic = { days: null },
  list = { status: 'ready', rows: archivedRows, hasMore: false, loadingMore: false },
  notice,
  defaultText
}: {
  automatic?: AutomaticArchiveView
  defaultText?: string
  list?: ArchivedSessionsView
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
        <SettingsSaveStatus view={{ status: 'saved' }} onRetry={() => {}} />
        <AutomaticArchiveGroup view={automatic} onDaysChange={() => {}} defaultText={defaultText} />
        <ArchivedSessionsGroup
          view={list}
          onOpen={() => {}}
          onRestore={() => {}}
          onRetry={() => {}}
          onShowMore={() => {}}
        />
      </SettingsPage>
    </div>
  )
}

/** Off, the default, with three archived Sessions, newest archived first; one has no Project. */
export const archiveOff = defineFixture({ render: () => <Sample /> })
/** On: the period field, seven days as proposed when it is turned on. */
export const archiveOn = defineFixture({ render: () => <Sample automatic={{ days: 7 }} /> })
/** The period the user typed is not 1 to 90 whole days: it is not saved, and the row says why. */
export const archiveDaysInvalid = defineFixture({
  render: () => <Sample automatic={{ days: 7 }} defaultText="120" />
})
/** The engine refused the period: the switch is back on the saved choice and the notice says why. */
export const archiveSaveFailed = defineFixture({
  render: () => (
    <Sample notice={<ActionErrorNotice error={automaticArchiveFailed('Settings storage is read-only.')} />} />
  )
})
export const listLoading = defineFixture({ render: () => <Sample list={{ status: 'loading' }} /> })
export const listEmpty = defineFixture({
  render: () => <Sample list={{ status: 'ready', rows: [], hasMore: false, loadingMore: false }} />
})
export const listReadFailed = defineFixture({
  render: () => <Sample list={{ status: 'error', error: 'Archived Sessions could not be read.' }} />
})
/** More archived Sessions follow the first page. */
export const listMore = defineFixture({
  render: () => <Sample list={{ status: 'ready', rows: archivedRows, hasMore: true, loadingMore: false }} />
})
/** One Restore in flight, one refused with the engine's reason. */
export const restoreStates = defineFixture({
  render: () => (
    <Sample
      list={{
        status: 'ready',
        rows: [
          { ...archivedRows[0]!, restoring: true },
          { ...archivedRows[1]!, restoreError: 'Settings storage is read-only. The Session stays archived.' },
          archivedRows[2]!
        ],
        hasMore: false,
        loadingMore: false
      }}
    />
  )
})
