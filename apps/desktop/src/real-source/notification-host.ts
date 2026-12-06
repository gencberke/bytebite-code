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

/** The desktop host's notifications (GEN-41). */
export const tauriNotificationHost: NotificationHost = {
  permission: () => invoke<NotificationPermission>('notification_permission'),
  requestPermission: () => invoke<NotificationPermission>('request_notification_permission'),
  deliver: (notification) => invoke<NotificationDelivery>('deliver_notification', { notification }),
  remove: (sessionId) => invoke('remove_notifications', { sessionId: sessionId ?? null }),
  onClick: (listener) => subscription<string>(clickedEvent, listener),
  onForeground: (listener) => subscription<null>(foregroundEvent, () => listener())
}
