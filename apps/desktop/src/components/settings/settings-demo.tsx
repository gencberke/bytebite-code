// Fixture support: the settings page wired to local state, so pages and controls respond in
// the gallery.
import { defaultTimelineDetail, type TimelineDetail } from '@/components/session-timeline/timeline-detail'
import { useState } from 'react'
import { SettingsPage } from './settings-page'
import { UsagePage } from '@/components/usage/usage-page'
import { readyPanel, sampleLimits } from '@/components/usage/usage-samples'
import { providerInstances } from './settings-samples'
import {
  AppearanceSettings,
  GeneralSettings,
  NotificationSettings,
  ProviderSettings,
  type GeneralSettingsValue,
  type AppearanceSettingsValue,
  type NotificationSettingsValue,
  SessionViewSettings
} from './settings-sections'
import type { SettingsPageId } from './settings-view'

export function SettingsDemo({
  pageId: initialPage = 'general',
  checking = false
}: {
  pageId?: SettingsPageId
  checking?: boolean
}) {
  const [pageId, setPageId] = useState(initialPage)
  const [general, setGeneral] = useState<GeneralSettingsValue>({
    sidebarView: 'projects',
    activityOrder: 'attention',
    keepRunning: true,
    autoContinue: false
  })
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
  const [detail, setDetail] = useState<TimelineDetail>(defaultTimelineDetail)
  const [notifications, setNotifications] = useState<NotificationSettingsValue>({
    enabled: true,
    workCompletes: true,
    inputNeeded: true
  })

  return (
    <SettingsPage pageId={pageId} onPageChange={setPageId} onClose={() => undefined}>
      {pageId === 'general' ? <GeneralSettings value={general} onValueChange={setGeneral} /> : null}
      {pageId === 'appearance' ? <AppearanceSettings value={appearance} onValueChange={setAppearance} /> : null}
      {pageId === 'session-view' ? <SessionViewSettings detail={detail} onDetailChange={setDetail} /> : null}
      {pageId === 'notifications' ? (
        <NotificationSettings value={notifications} onValueChange={setNotifications} />
      ) : null}
      {pageId === 'providers' ? (
        <ProviderSettings instances={providerInstances} checking={checking} onRefresh={() => undefined} />
      ) : null}
      {pageId === 'usage' ? (
        <UsagePage
          history={readyPanel}
          limits={sampleLimits}
          onPeriodChange={() => undefined}
          onRefreshHistory={() => undefined}
          onRefreshLimits={() => undefined}
        />
      ) : null}
    </SettingsPage>
  )
}
