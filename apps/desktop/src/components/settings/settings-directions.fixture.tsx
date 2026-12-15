// GEN-299 / GEN-310. Pending directions, using the same window, settings and local Usage samples.
import { useState } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { defaultTimelineDetail } from '@/components/session-timeline/timeline-detail'
import { Button } from '@/components/ui/button'
import { UsagePage } from '@/components/usage/usage-page'
import { readyPanel, sampleLimits } from '@/components/usage/usage-samples'
import { ApplicationSettings, generalSections, SettingsSaveStatus } from './application-settings'
import { applicationSettings, errorLog } from './application-settings-samples'
import type { ApplicationSettingsView } from './application-settings-view'
import { AppearanceControlsDemo, GeneralControlsDemo, TranscriptControlsDemo } from './settings-controls-demo'
import { SettingsNavigationDemo, type PreviewPage } from './settings-navigation-demo'
import { SettingsChoice } from './settings-rows'
import { LocalErrorLog } from './local-error-log'
import { NotificationSettings } from './notification-settings'
import { ProviderManagement } from './provider-management'
import { providerEntries } from './provider-management-samples'
import { archivedRows } from './session-archive-samples'
import { ArchivedSessionsGroup, AutomaticArchiveGroup } from './session-archive-settings'
import { SettingsPage } from './settings-page'
import { AppearanceSettings, SessionViewSettings, type AppearanceSettingsValue } from './settings-sections'

type Direction = 'current' | 'quiet' | 'grouped'

function Preview({
  initial,
  direction,
  failed = false
}: {
  initial: PreviewPage
  direction: Direction
  failed?: boolean
}) {
  const grouped = direction === 'grouped'
  const [saveFailed, setSaveFailed] = useState(failed)
  const [period, setPeriod] = useState(readyPanel.period)
  const [page, setPage] = useState(initial)
  const showError = saveFailed && page !== 'appearance'
  const [closed, setClosed] = useState(false)
  const [general, setGeneral] = useState<ApplicationSettingsView>({
    ...applicationSettings,
    sidebar: { sidebarView: 'projects' },
    keepRunning: true,
    autoResumeLimited: false,
    idleCompaction: 'onReturn',
    defaultPermission: 'provider'
  })
  const [days, setDays] = useState<number | null>(null)
  const [rows, setRows] = useState(archivedRows)
  const [log, setLog] = useState(false)
  const [appearance, setAppearance] = useState<AppearanceSettingsValue>({
    theme: 'system',
    palette: 'neutral',
    contrast: 'standard',
    motion: 'system',
    translucency: 'off',
    font: 'system',
    uiFontSize: 14,
    codeFontSize: 12
  })
  const [detail, setDetail] = useState(defaultTimelineDetail)
  const [notifications, setNotifications] = useState({ enabled: true, workCompletes: true, inputNeeded: true })
  const [updateChecks, setUpdateChecks] = useState(true)
  const saveStatus = ['general', 'sessions', 'appearance', 'session-view'].includes(page) ? (
    <SettingsSaveStatus
      view={showError ? { status: 'error', error: 'Settings storage is read-only.' } : general.save}
      onRetry={() => setSaveFailed(false)}
    />
  ) : undefined
  const content = (
    <>
      {grouped && page === 'general' && <GeneralControlsDemo value={general} onChange={setGeneral} />}
      {page === (grouped ? 'sessions' : 'general') && (
        <ApplicationSettings
          view={grouped ? { ...general, sidebar: undefined, editor: undefined } : general}
          onSidebar={(sidebar) => setGeneral({ ...general, sidebar })}
          onKeepRunning={(keepRunning) => setGeneral({ ...general, keepRunning })}
          onAutoContinue={(autoContinue) => setGeneral({ ...general, autoContinue })}
          onAutoResumeLimited={(autoResumeLimited) => setGeneral({ ...general, autoResumeLimited })}
          onIdleCompaction={(idleCompaction) => setGeneral({ ...general, idleCompaction })}
          onFollowUpBehavior={(followUpBehavior) => setGeneral({ ...general, followUpBehavior })}
          onDefaultPermission={(defaultPermission) => setGeneral({ ...general, defaultPermission })}
          onTitleModel={(selected) => setGeneral({ ...general, title: { ...general.title!, selected } })}
          onTitleEffort={
            general.title?.selected
              ? (effort) => setGeneral({ ...general, title: { ...general.title!, effort } })
              : undefined
          }
          onFileLinkTarget={(fileLinkTarget) => setGeneral({ ...general, fileLinkTarget })}
          onEditor={(editor) => setGeneral({ ...general, editor })}
        />
      )}
      {page === (grouped ? 'archive' : 'general') && (
        <>
          <AutomaticArchiveGroup view={{ days }} onDaysChange={setDays} />
          <ArchivedSessionsGroup
            view={{ status: 'ready', rows, hasMore: false, loadingMore: false }}
            onOpen={() => setClosed(true)}
            onRestore={(id) => setRows(rows.filter((row) => row.id !== id))}
            onRetry={() => {}}
            onShowMore={() => {}}
          />
        </>
      )}
      {page === 'general' && (
        <LocalErrorLog
          view={log ? errorLog : { status: 'closed', path: '', content: '' }}
          onOpen={() => setLog(true)}
          onClose={() => setLog(false)}
          onRetry={() => setLog(true)}
        />
      )}
      {page === 'appearance' &&
        (grouped ? (
          <AppearanceControlsDemo value={appearance} onChange={setAppearance} />
        ) : (
          <AppearanceSettings value={appearance} onValueChange={setAppearance} />
        ))}
      {page === 'notifications' && (
        <NotificationSettings view={{ value: notifications }} onValueChange={setNotifications} />
      )}
      {page === 'session-view' &&
        (grouped ? (
          <TranscriptControlsDemo value={detail} onChange={setDetail} />
        ) : (
          <SessionViewSettings detail={detail} onDetailChange={setDetail} />
        ))}
      {page === 'providers' && (
        <ProviderManagement
          instances={providerEntries}
          namedProfiles
          updateChecks={{ enabled: updateChecks, onChange: setUpdateChecks }}
          onSignIn={async () => undefined}
          onSave={async () => ({})}
          onRemove={async () => undefined}
          onCheck={() => {}}
          onUpdate={() => {}}
          onCancelSignIn={() => {}}
        />
      )}
      {page === 'usage' && (
        <UsagePage
          defaultTab="limits"
          history={{ ...readyPanel, period }}
          limits={sampleLimits}
          onPeriodChange={setPeriod}
          onRefreshLimits={() => {}}
          onRefreshHistory={() => {}}
        />
      )}
    </>
  )
  return (
    <div className="grid h-168 max-h-full grid-cols-1 grid-rows-1 overflow-hidden rounded-xl border">
      {closed ? (
        <Button className="place-self-center" onClick={() => setClosed(false)}>
          Open settings
        </Button>
      ) : grouped ? (
        <SettingsNavigationDemo
          page={page}
          onPageChange={setPage}
          onClose={() => setClosed(true)}
          saveStatus={saveStatus}
        >
          {content}
        </SettingsNavigationDemo>
      ) : page !== 'sessions' && page !== 'archive' ? (
        <SettingsPage
          responsive
          pageId={page}
          onPageChange={setPage}
          onClose={() => setClosed(true)}
          sections={
            direction === 'current' && page === 'general'
              ? generalSections(general, { automatic: true, archived: true, diagnostics: true })
              : undefined
          }
          saveStatus={saveStatus}
          className={
            direction === 'quiet' && page === 'general'
              ? 'max-md:[&_nav]:grid max-md:[&_nav]:grid-cols-3 [&_section]:gap-1 [&_section+section]:mt-3 [&_section_h2]:text-title [&_.surface-inset]:divide-y [&_.surface-inset]:rounded-none [&_.surface-inset]:bg-transparent [&_.surface-inset_.text-xs]:max-w-prose [&_.surface-inset_.text-xs]:leading-relaxed'
              : undefined
          }
        >
          {content}
        </SettingsPage>
      ) : null}
    </div>
  )
}

export const generalCurrent = defineFixture({
  width: 960,
  render: () => <Preview initial="general" direction="current" />
})
export const generalQuiet = defineFixture({ width: 960, render: () => <Preview initial="general" direction="quiet" /> })

export const groupedGeneral = defineFixture({
  width: 960,
  render: () => <Preview initial="general" direction="grouped" />
})
export const groupedAppearance = defineFixture({
  width: 960,
  render: () => <Preview initial="appearance" direction="grouped" />
})
export const groupedTranscript = defineFixture({
  width: 960,
  render: () => <Preview initial="session-view" direction="grouped" />
})
export const groupedSessions = defineFixture({
  width: 960,
  render: () => <Preview initial="sessions" direction="grouped" />
})
export const groupedArchive = defineFixture({
  width: 960,
  render: () => <Preview initial="archive" direction="grouped" />
})
export const groupedSaveFailed = defineFixture({
  width: 520,
  render: () => <Preview initial="sessions" direction="grouped" failed />
})

function CompareSettings() {
  const [direction, setDirection] = useState<Direction>('grouped')
  return (
    <div className="mx-auto flex h-dvh w-dvw max-w-256 flex-col gap-3 p-4">
      <div className="flex justify-center">
        <SettingsChoice<Direction>
          label="Compare Settings designs"
          choices={[
            { value: 'current', label: 'Current' },
            { value: 'quiet', label: 'A · Single page' },
            { value: 'grouped', label: 'B · Separate pages' }
          ]}
          value={direction}
          onValueChange={setDirection}
        />
      </div>
      <div className="mx-auto min-h-0 w-full max-w-240 flex-1">
        <Preview key={direction} initial="general" direction={direction} />
      </div>
    </div>
  )
}

export const compare = defineFixture({ render: () => <CompareSettings /> })
