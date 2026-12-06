// Fixture support: the settings page wired to local state, so pages and controls respond in
// the gallery.
import { defaultTimelineDetail, type TimelineDetail } from '@/components/session-timeline/timeline-detail'
import { useState } from 'react'
import { SettingsPage } from './settings-page'
import { UsagePage } from '@/components/usage/usage-page'
import { readyPanel, sampleLimits } from '@/components/usage/usage-samples'
import { AppearanceSettings, type AppearanceSettingsValue, SessionViewSettings } from './settings-sections'
import { NotificationSettings } from './notification-settings'
import type { NotificationSettingsValue } from './notification-settings-view'
import type { SettingsPageId } from './settings-view'

/** General and Providers have their own fixtures on the connected composites; this demo shows the rest. */
const demoPages: SettingsPageId[] = ['appearance', 'session-view', 'notifications', 'usage']

export function SettingsDemo({ pageId: initialPage = 'appearance' }: { pageId?: SettingsPageId }) {
  const [pageId, setPageId] = useState(initialPage)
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
    <SettingsPage pageId={pageId} pages={demoPages} onPageChange={setPageId} onClose={() => undefined}>
      {pageId === 'appearance' ? <AppearanceSettings value={appearance} onValueChange={setAppearance} /> : null}
      {pageId === 'session-view' ? <SessionViewSettings detail={detail} onDetailChange={setDetail} /> : null}
      {pageId === 'notifications' ? (
        <NotificationSettings view={{ value: notifications }} onValueChange={setNotifications} />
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
