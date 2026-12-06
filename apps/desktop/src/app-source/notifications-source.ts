import type { CommandReceipt } from '../generated/contracts'

/** macOS's answer for ByteBite Code, or unavailable where this build cannot show notifications. */
export type NotificationPermission = 'notDetermined' | 'authorized' | 'denied' | 'unavailable'

/** The saved preferences (notifications spec): off until turned on; both categories start on. */
export type NotificationPreferences = { enabled: boolean; workCompletes: boolean; inputNeeded: boolean }

export const defaultNotificationPreferences: NotificationPreferences = {
  enabled: false,
  workCompletes: true,
  inputNeeded: true
}

/** Completion, failure and usage limit belong to Work completes; approval and question to Input is needed. */
export type NotificationKind = 'completion' | 'failure' | 'usageLimit' | 'approval' | 'question'

export type SessionNotification = { sessionId: string; kind: NotificationKind; title: string; body: string }

/**
 * What the host did with a delivery: shown; nothing because the app was in front or not allowed;
 * or taken back because its Session's notification, or every one, was removed meanwhile.
 */
export type NotificationDelivery = 'shown' | 'foreground' | 'notAllowed' | 'removed'

/** The host's side: permission, delivery, removal, clicks and the app coming forward. */
export interface NotificationHost {
  permission(): Promise<NotificationPermission>
  requestPermission(): Promise<NotificationPermission>
  deliver(notification: SessionNotification): Promise<NotificationDelivery>
  /** One Session's notification, or every one without a Session. */
  remove(sessionId?: string): Promise<void>
  onClick(listener: (sessionId: string) => void): () => void
  onForeground(listener: () => void): () => void
}

export type NotificationSettingsState = {
  /** What the switches show: the saved values, or a choice whose save is pending. */
  preferences: NotificationPreferences
  /** Undefined until the host answers. */
  permission?: NotificationPermission
  /** Turning notifications on waits for macOS's answer. */
  asking: boolean
}

/** The Notifications page: the saved preferences and the system permission. */
export interface NotificationSettingsSource {
  read(): NotificationSettingsState
  subscribe(listener: () => void): () => void
  /**
   * Turning on reads the permission and asks macOS once if it was never asked; it saves only when
   * allowed; refused, it saves nothing and the permission says why. Turning off saves and removes
   * shown notifications. Resolves with the save's receipt.
   */
  setEnabled(enabled: boolean): Promise<CommandReceipt>
  setCategories(
    change: Partial<Pick<NotificationPreferences, 'workCompletes' | 'inputNeeded'>>
  ): Promise<CommandReceipt>
  /** Reads the permission again, as returning to the foreground does. */
  refreshPermission(): void
  /** A clicked notification asks to open its Session. */
  onOpenSession(listener: (sessionId: string) => void): () => void
}
