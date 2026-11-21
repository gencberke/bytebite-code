import { hasModKey, isMacPlatform } from './platform-keys'

/** The app's keyboard shortcuts (orca-screens.md, answer 13). Ctrl takes ⌘'s place off macOS. */
export type ShortcutId =
  | 'new-session'
  | 'search-sessions'
  | 'toggle-sidebar'
  | 'open-settings'
  | 'toggle-changes'
  | 'toggle-plan-mode'
  | 'previous-session'
  | 'next-session'
  | 'navigate-back'
  | 'navigate-forward'
  | 'projects-view'
  | 'activity-view'
  | 'stop-turn'

type Chord = {
  /** `KeyboardEvent.key`, compared without case. */
  key: string
  /** The key as it is printed in a label. */
  glyph: string
  mod?: boolean
  shift?: boolean
}

export const shortcuts: Record<ShortcutId, { title: string; chord: Chord }> = {
  'new-session': { title: 'New session', chord: { key: 'n', glyph: 'N', mod: true } },
  'search-sessions': { title: 'Search sessions', chord: { key: 'k', glyph: 'K', mod: true } },
  'toggle-sidebar': { title: 'Toggle sidebar', chord: { key: 'b', glyph: 'B', mod: true } },
  'open-settings': { title: 'Settings', chord: { key: ',', glyph: ',', mod: true } },
  'toggle-changes': { title: 'Toggle changes', chord: { key: 'd', glyph: 'D', mod: true, shift: true } },
  'toggle-plan-mode': { title: 'Toggle plan mode', chord: { key: 'p', glyph: 'P', mod: true, shift: true } },
  'previous-session': { title: 'Previous session', chord: { key: 'ArrowUp', glyph: '↑', mod: true } },
  'next-session': { title: 'Next session', chord: { key: 'ArrowDown', glyph: '↓', mod: true } },
  'navigate-back': { title: 'Back', chord: { key: '[', glyph: '[', mod: true } },
  'navigate-forward': { title: 'Forward', chord: { key: ']', glyph: ']', mod: true } },
  'projects-view': { title: 'Projects view', chord: { key: '1', glyph: '1', mod: true } },
  'activity-view': { title: 'Activity view', chord: { key: '2', glyph: '2', mod: true } },
  'stop-turn': { title: 'Stop the running turn', chord: { key: 'Escape', glyph: 'Esc' } }
}

/** "⇧⌘P" on macOS, "Ctrl+Shift+P" elsewhere. */
export function shortcutLabel(id: ShortcutId): string {
  const { key, glyph, mod, shift } = shortcuts[id].chord
  if (isMacPlatform) return `${shift ? '⇧' : ''}${mod ? '⌘' : ''}${glyph}`
  const name = key === 'ArrowUp' ? 'Up' : key === 'ArrowDown' ? 'Down' : glyph
  return [mod && 'Ctrl', shift && 'Shift', name].filter(Boolean).join('+')
}

/** The same binding key by key, for keycaps: ["⇧", "⌘", "P"] on macOS, ["Ctrl", "Shift", "P"] elsewhere. */
export function shortcutKeys(id: ShortcutId): string[] {
  const { key, glyph, mod, shift } = shortcuts[id].chord
  if (isMacPlatform) return [shift && '⇧', mod && '⌘', glyph].filter((part): part is string => Boolean(part))
  const name = key === 'ArrowUp' ? 'Up' : key === 'ArrowDown' ? 'Down' : glyph
  return [mod && 'Ctrl', shift && 'Shift', name].filter((part): part is string => Boolean(part))
}

type KeyEventLike = { key: string; metaKey: boolean; ctrlKey: boolean; shiftKey: boolean; altKey: boolean }

export function matchesShortcut(event: KeyEventLike, id: ShortcutId): boolean {
  const { key, mod = false, shift = false } = shortcuts[id].chord
  return (
    event.key.toLowerCase() === key.toLowerCase() &&
    hasModKey(event) === mod &&
    event.shiftKey === shift &&
    !event.altKey &&
    // The other platform's modifier must not be held.
    (isMacPlatform ? !event.ctrlKey : !event.metaKey)
  )
}
