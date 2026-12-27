import { useState } from 'react'
import { defaultTimelineDetail } from '@/components/session-timeline/timeline-detail'
import { DashboardSettings } from '@/components/dashboard/dashboard-settings'
import { sampleDashboard } from '@/components/dashboard/dashboard-samples'
import { Button } from '@/components/ui/button'
import { UsagePage } from '@/components/usage/usage-page'
import { readyPanel, sampleLimits } from '@/components/usage/usage-samples'
import { ApplicationSettings, GeneralSettings, SettingsSaveStatus } from './application-settings'
import { applicationSettings, appSettingsPages, errorLog } from './application-settings-samples'
import type { ApplicationSettingsView } from './application-settings-view'
import { LocalErrorLog } from './local-error-log'
import { NotificationSettings } from './notification-settings'
import { ProviderManagement } from './provider-management'
import { providerEntries } from './provider-management-samples'
import { archivedRows } from './session-archive-samples'
import { ArchivedSessionsGroup, AutomaticArchiveGroup } from './session-archive-settings'
import { SettingsPage } from './settings-page'
import { readScene } from '@/components/brand/scene-definition'
import { scenePrompt } from '@/components/brand/scene-prompt'
import meadow from '@/components/brand/scenes/meadow.json'
import { SceneSettings } from './scene-settings'
import { AppearanceSettings, SessionViewSettings, type AppearanceSettingsValue } from './settings-sections'

import type { SettingsPageId } from './settings-view'

/** One object for the fixture's life, as the app keeps an unchanged file's scene. */
const ownScene = readScene(meadow)

export function SettingsDemo({
  pageId: initial = 'general',
  failed = false,
  sceneProblem = false
}: {
  pageId?: SettingsPageId
  failed?: boolean
  /** One file in the scenes folder is wrong. */
  sceneProblem?: boolean
}) {
  const [dashboard, setDashboard] = useState(sampleDashboard)
  const [minutes, setMinutes] = useState(0)
  const [saveFailed, setSaveFailed] = useState(failed)
  const [period, setPeriod] = useState(readyPanel.period)
  const [page, setPage] = useState(initial)
  const showError = saveFailed
  const [closed, setClosed] = useState(false)
  const [general, setGeneral] = useState<ApplicationSettingsView>({
    ...applicationSettings,
    sidebar: { sidebarView: 'projects' },
    keepRunning: true,
    autoResumeLimited: false,
    idleCompaction: 'beforeCacheExpires',
    defaultPermission: 'provider'
  })
  const [days, setDays] = useState<number | null>(null)
  const [deleteDays, setDeleteDays] = useState<number | null>(null)
  const [outputDays, setOutputDays] = useState<number | null>(null)
  const [rows, setRows] = useState(archivedRows)
  const [log, setLog] = useState(false)
  const [appearance, setAppearance] = useState<AppearanceSettingsValue>({
    theme: 'system',
    palette: 'neutral',
    providerColors: true,
    contrast: 'standard',
    motion: 'system',
    scene: 'ocean',
    sceneMovement: 'normal',
    sceneStrength: 'standard',
    sceneBehindText: 'clear',
    sceneInSessions: false,
    translucency: 'off',
    font: 'system',
    uiFontSize: 14,
    codeFontSize: 12
  })
  const [channel, setChannel] = useState<'stable' | 'beta'>('stable')
  const [detail, setDetail] = useState(defaultTimelineDetail)
  const [notifications, setNotifications] = useState({ enabled: true, workCompletes: true, inputNeeded: true })
  const [updateChecks, setUpdateChecks] = useState(true)
  const saveStatus = ['general', 'sessions', 'appearance', 'scene', 'session-view'].includes(page) ? (
    <SettingsSaveStatus
      view={showError ? { status: 'error', error: 'Settings storage is read-only.' } : general.save}
      onRetry={() => setSaveFailed(false)}
    />
  ) : undefined
  const content = (
    <>
      {page === 'general' && (
        <GeneralSettings
          appUpdate={{
            channel,
            select: setChannel,
            phase: 'current',
            saveError: false,
            version: '0.3.1',
            history: [{ version: '0.3.1', notes: 'Dashboard and split panes.' }]
          }}
          view={general}
          onSidebar={(sidebar) => setGeneral({ ...general, sidebar })}
          onFileLinkTarget={(fileLinkTarget) => setGeneral({ ...general, fileLinkTarget })}
          onEditor={(editor) => setGeneral({ ...general, editor })}
        />
      )}
      {page === 'dashboard' && (
        <DashboardSettings
          view={dashboard}
          minutes={minutes}
          onChange={setMinutes}
          actions={{
            setLayout: (layout) => setDashboard({ ...dashboard, layout }),
            update: (change) => setDashboard({ ...dashboard, ...change }),
            setEffort: (effort) => setDashboard({ ...dashboard, effort })
          }}
        />
      )}
      {page === 'sessions' && (
        <ApplicationSettings
          view={general}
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
        />
      )}
      {page === 'archive' && (
        <>
          <AutomaticArchiveGroup
            view={{ days, deleteDays }}
            onDaysChange={setDays}
            onDeleteDaysChange={setDeleteDays}
            output={{
              days: outputDays,
              preview: async () => ({ byteLength: '48000000' }),
              save: async (next) => {
                setOutputDays(next)
                return { accepted: true }
              }
            }}
          />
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
          onOpenProviderLogs={async () => undefined}
          view={log ? errorLog : { status: 'closed', path: '', content: '' }}
          onOpen={() => setLog(true)}
          onClose={() => setLog(false)}
          onRetry={() => setLog(true)}
        />
      )}
      {page === 'appearance' && <AppearanceSettings value={appearance} onValueChange={setAppearance} />}
      {page === 'scene' && (
        <SceneSettings
          value={appearance}
          ownScenes={{
            scenes: [{ file: 'lighthouse-bay.json', name: 'Lighthouse Bay', scene: ownScene }],
            problems: sceneProblem ? ['dragon.json: cast[0].length must be a number from 0.02 to 1.5'] : [],
            prompt: scenePrompt('/Users/sam/Library/Application Support/dev.bytebite.code/scenes'),
            onOpenFolder: async () => undefined
          }}
          onValueChange={setAppearance}
        />
      )}
      {page === 'notifications' && (
        <NotificationSettings view={{ value: notifications }} onValueChange={setNotifications} />
      )}
      {page === 'session-view' && <SessionViewSettings detail={detail} onDetailChange={setDetail} />}
      {page === 'providers' && (
        <ProviderManagement
          instances={providerEntries}
          removed={[]}
          onRestore={async () => undefined}
          updateChecks={{ enabled: updateChecks, onChange: setUpdateChecks }}
          onSignIn={async () => undefined}
          onSave={async () => ({})}
          onRemove={async () => undefined}
          onCheck={() => {}}
          onRetryCheck={() => {}}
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
  return closed ? (
    <Button className="place-self-center" onClick={() => setClosed(false)}>
      Open settings
    </Button>
  ) : (
    <SettingsPage
      pageId={page}
      pages={appSettingsPages}
      onPageChange={setPage}
      onClose={() => setClosed(true)}
      saveStatus={saveStatus}
    >
      {content}
    </SettingsPage>
  )
}
