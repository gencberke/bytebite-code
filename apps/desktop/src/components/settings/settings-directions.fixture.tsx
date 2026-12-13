// GEN-299 / GEN-310. Pending directions, using the same window, settings and local Usage samples.
import { useState } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { defaultTimelineDetail } from '@/components/session-timeline/timeline-detail'
import { Button } from '@/components/ui/button'
import { UsagePage } from '@/components/usage/usage-page'
import { readyPanel, sampleLimits } from '@/components/usage/usage-samples'
import { ApplicationSettings, SettingsSaveStatus } from './application-settings'
import { applicationSettings, errorLog } from './application-settings-samples'
import type { ApplicationSettingsView } from './application-settings-view'
import { LocalErrorLog } from './local-error-log'
import { NotificationSettings } from './notification-settings'
import { ProviderManagement } from './provider-management'
import { providerEntries } from './provider-management-samples'
import { archivedRows } from './session-archive-samples'
import { ArchivedSessionsGroup, AutomaticArchiveGroup } from './session-archive-settings'
import { SettingsPage } from './settings-page'
import { AppearanceSettings, SessionViewSettings, type AppearanceSettingsValue } from './settings-sections'
import type { SettingsPageId } from './settings-view'

type Direction = 'current' | 'quiet'

function Preview({ initial, direction }: { initial: SettingsPageId; direction: Direction }) {
  const [period, setPeriod] = useState(readyPanel.period)
  const [page, setPage] = useState(initial)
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
  return (
    <div className="grid h-168 grid-cols-1 overflow-hidden rounded-xl border">
      {closed ? (
        <Button className="place-self-center" onClick={() => setClosed(false)}>
          Open settings
        </Button>
      ) : (
        <SettingsPage
          responsive
          key={page}
          pageId={page}
          onPageChange={setPage}
          onClose={() => setClosed(true)}
          className={
            direction === 'quiet' && page === 'general'
              ? 'max-md:[&_nav]:grid max-md:[&_nav]:grid-cols-3 [&_section]:gap-1 [&_section+section]:mt-3 [&_section_h2]:text-title [&_.surface-inset]:divide-y [&_.surface-inset]:rounded-none [&_.surface-inset]:bg-transparent [&_.surface-inset_.text-xs]:max-w-prose [&_.surface-inset_.text-xs]:leading-relaxed'
              : undefined
          }
        >
          {page === 'general' && (
            <>
              {direction === 'current' && <SettingsSaveStatus view={general.save} onRetry={() => {}} />}
              <ApplicationSettings
                view={general}
                onSidebar={(sidebar) => setGeneral({ ...general, sidebar })}
                onKeepRunning={(keepRunning) => setGeneral({ ...general, keepRunning })}
                onAutoContinue={(autoContinue) => setGeneral({ ...general, autoContinue })}
                onAutoResumeLimited={(autoResumeLimited) => setGeneral({ ...general, autoResumeLimited })}
                onIdleCompaction={(idleCompaction) => setGeneral({ ...general, idleCompaction })}
                onFollowUpBehavior={(followUpBehavior) => setGeneral({ ...general, followUpBehavior })}
                onDefaultPermission={(defaultPermission) => setGeneral({ ...general, defaultPermission })}
                onTitleModel={(selected) => setGeneral({ ...general, title: { ...general.title!, selected } })}
                onTitleEffort={(effort) => setGeneral({ ...general, title: { ...general.title!, effort } })}
                onFileLinkTarget={(fileLinkTarget) => setGeneral({ ...general, fileLinkTarget })}
                onEditor={(editor) => setGeneral({ ...general, editor })}
              />

              <AutomaticArchiveGroup view={{ days }} onDaysChange={setDays} />
              <ArchivedSessionsGroup
                view={{ status: 'ready', rows, hasMore: false, loadingMore: false }}
                onRestore={(id) => setRows(rows.filter((row) => row.id !== id))}
                onRetry={() => {}}
                onShowMore={() => {}}
              />
              <LocalErrorLog
                view={log ? errorLog : { status: 'closed', path: '', content: '' }}
                onOpen={() => setLog(true)}
                onClose={() => setLog(false)}
                onRetry={() => setLog(true)}
              />
            </>
          )}
          {page === 'appearance' && <AppearanceSettings value={appearance} onValueChange={setAppearance} />}
          {page === 'notifications' && (
            <NotificationSettings view={{ value: notifications }} onValueChange={setNotifications} />
          )}
          {page === 'session-view' && <SessionViewSettings detail={detail} onDetailChange={setDetail} />}
          {page === 'providers' && (
            <ProviderManagement
              instances={providerEntries}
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
        </SettingsPage>
      )}
    </div>
  )
}

export const generalCurrent = defineFixture({
  width: 960,
  render: () => <Preview initial="general" direction="current" />
})
export const generalQuiet = defineFixture({ width: 960, render: () => <Preview initial="general" direction="quiet" /> })
