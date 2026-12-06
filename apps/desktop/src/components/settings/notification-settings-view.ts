/** The saved notification switches. */
export type NotificationSettingsValue = { enabled: boolean; workCompletes: boolean; inputNeeded: boolean }

/**
 * Why notifications cannot be shown: macOS denied them for ByteBite Code, or this build cannot
 * show them at all (an unbundled development build).
 */
export type NotificationBlock = 'denied' | 'unavailable'

export type NotificationSettingsView = {
  value: NotificationSettingsValue
  /** Absent while notifications can be shown or the permission is not known yet. */
  block?: NotificationBlock
  /** Turning notifications on waits for macOS's answer. */
  asking?: boolean
}
