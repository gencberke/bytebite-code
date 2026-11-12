/** macOS uses ⌘ where other platforms use Ctrl (STYLEGUIDE, UX rules). */
export const isMacPlatform: boolean =
  typeof navigator !== 'undefined' && /mac|iphone|ipad/i.test(navigator.platform || navigator.userAgent)

/** The label of the platform's command modifier: "⌘" or "Ctrl+". */
export const modKeyLabel = isMacPlatform ? '⌘' : 'Ctrl+'

export function hasModKey(event: { metaKey: boolean; ctrlKey: boolean }): boolean {
  return isMacPlatform ? event.metaKey : event.ctrlKey
}
