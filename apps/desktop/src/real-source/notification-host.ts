import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { NotificationDelivery, NotificationHost, NotificationPermission } from '@/app-source/notifications-source'

/** Emitted by the host (`CLICKED_EVENT` and `FOREGROUND_EVENT` in notifications.rs). */
const clickedEvent = 'notification-clicked'
const foregroundEvent = 'app-foreground'

function subscription<T>(event: string, listener: (payload: T) => void) {
  const stop = listen<T>(event, ({ payload }) => listener(payload))
  return () => void stop.then((unlisten) => unlisten())
}

/**
 * The host keeps a clicked notification's Session until the window takes it, so a click while the
 * window is still starting opens its Session once the window listens.
 */
function clicks(listener: (sessionId: string) => void) {
  let stopped = false
  const take = () =>
    void invoke<string | null>('take_notification_click').then(
      (sessionId) => {
        if (sessionId && !stopped) listener(sessionId)
      },
      () => {}
    )
  const stop = listen(clickedEvent, take)
  void stop.then(take, () => {})
  return () => {
    stopped = true
    void stop.then((unlisten) => unlisten())
  }
}

/** The desktop host's notifications (GEN-41). */
export const tauriNotificationHost: NotificationHost = {
  permission: () => invoke<NotificationPermission>('notification_permission'),
  requestPermission: () => invoke<NotificationPermission>('request_notification_permission'),
  deliver: (notification) => invoke<NotificationDelivery>('deliver_notification', { notification }),
  remove: (sessionId) => invoke('remove_notifications', { sessionId: sessionId ?? null }),
  onClick: clicks,
  onForeground: (listener) => subscription<null>(foregroundEvent, () => listener())
}
