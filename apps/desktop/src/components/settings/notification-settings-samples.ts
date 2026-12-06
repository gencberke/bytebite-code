import type { NotificationSettingsValue } from './notification-settings-view'

/** Notifications never turned on: the categories keep their defaults. */
export const notificationsOff: NotificationSettingsValue = { enabled: false, workCompletes: true, inputNeeded: true }

/** Turned on with both categories. */
export const notificationsOn: NotificationSettingsValue = { enabled: true, workCompletes: true, inputNeeded: true }
