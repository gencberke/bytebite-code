import { isLinuxPlatform, isWindowsPlatform } from '../../lib/desktop-platform.ts'
// The words of Settings → Notifications (notifications spec, GEN-41).

export const notificationLabels = {
  group: 'Desktop notifications',
  groupDescription: 'Shown only while ByteBite Code is in the background.',
  master: 'Notifications',
  workCompletes: 'Work completes',
  workCompletesDescription: 'A turn finishes or fails.',
  inputNeeded: 'Input is needed',
  inputNeededDescription: 'An agent asks for approval or an answer.',
  asking: isLinuxPlatform
    ? 'Checking desktop notifications…'
    : isWindowsPlatform
      ? 'Checking Windows notification settings…'
      : 'Asking macOS for permission…',
  // The settings path wraps as one piece, never leaving "›" or "Code." alone on a line.
  denied: isLinuxPlatform
    ? 'Allow notifications for ByteBite Code in your desktop notification settings.'
    : isWindowsPlatform
      ? `Notifications are off for ByteBite Code in Windows. Allow them in ${unbroken('Settings › System › Notifications › ByteBite Code')}.`
      : `Notifications are off for ByteBite Code in macOS. Allow them in ${unbroken('System Settings › Notifications › ByteBite Code')}.`,
  unavailable: isLinuxPlatform
    ? 'The desktop notification service is unavailable.'
    : 'Unavailable in this build. The installed app shows notifications.'
}

/** A notification preference the engine did not save; the saved preferences are still in use. */
export function notificationSaveFailed(error: string | null | undefined): string {
  const reason = error?.trim()
  const prefix = reason ? `${/[.!?]$/.test(reason) ? reason : `${reason}.`} ` : ''
  return `${prefix}Notifications could not be saved. Your last saved choice is still in use.`
}

/** Joins the words with no-break spaces, so the phrase moves to the next line whole. */
function unbroken(phrase: string): string {
  return phrase.replaceAll(' ', '\u00a0')
}
