import { hasModKey, isMacPlatform } from './platform-keys'

/** The app's keyboard shortcuts (orca-screens.md, answer 13). Ctrl takes ⌘'s place off macOS. */
export type ShortcutId =
  | 'new-session'
  | 'dashboard'
  | 'search-sessions'
  | 'show-shortcuts'
  | 'next-waiting'
  | 'new-tab'
  | 'close-tab'
  | 'select-reading-text'
  | 'find-in-session'
  | 'toggle-sidebar'
  | 'open-settings'
  | 'toggle-changes'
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
  /** Presses in a row it takes; the composer counts them. One unless set. */
  presses?: number
  /** A text field holding text keeps the key for its caret, as ⌘↑ and ⌘↓ move it to the text's start and end. */
  yieldsToText?: boolean
}

export const shortcuts: Record<ShortcutId, { title: string; chord: Chord }> = {
  dashboard: { title: 'Dashboard', chord: { key: 'd', glyph: 'D', mod: true } },
  'new-session': { title: 'New session', chord: { key: 'n', glyph: 'N', mod: true } },
  'search-sessions': { title: 'Search and actions', chord: { key: 'k', glyph: 'K', mod: true } },
  'show-shortcuts': { title: 'Keyboard shortcuts', chord: { key: '/', glyph: '/', mod: true } },
  'next-waiting': { title: 'Next session that needs you', chord: { key: 'j', glyph: 'J', mod: true } },
  'new-tab': { title: 'New tab', chord: { key: 't', glyph: 'T', mod: true } },
  'close-tab': { title: 'Close tab', chord: { key: 'w', glyph: 'W', mod: true } },
  'select-reading-text': { title: 'Select text in the current message or code block', chord: { key: 'a', glyph: 'A', mod: true } },
  'find-in-session': { title: 'Find in session', chord: { key: 'f', glyph: 'F', mod: true } },
  'toggle-sidebar': { title: 'Toggle sidebar', chord: { key: 'b', glyph: 'B', mod: true } },
  'open-settings': { title: 'Settings', chord: { key: ',', glyph: ',', mod: true } },
  'toggle-changes': { title: 'Toggle changes', chord: { key: 'd', glyph: 'D', mod: true, shift: true } },
  'previous-session': {
    title: 'Previous session',
    chord: { key: 'ArrowUp', glyph: '↑', mod: true, yieldsToText: true }
  },
  'next-session': { title: 'Next session', chord: { key: 'ArrowDown', glyph: '↓', mod: true, yieldsToText: true } },
  'navigate-back': { title: 'Back', chord: { key: '[', glyph: '[', mod: true } },
  'navigate-forward': { title: 'Forward', chord: { key: ']', glyph: ']', mod: true } },
  'projects-view': { title: 'Projects view', chord: { key: '1', glyph: '1', mod: true } },
  'activity-view': { title: 'Activity view', chord: { key: '2', glyph: '2', mod: true } },
  'stop-turn': { title: 'Stop the running turn', chord: { key: 'Escape', glyph: 'Esc', presses: 2 } }
}

/** "⇧⌘P" on macOS, "Ctrl+Shift+P" elsewhere. */
export function shortcutLabel(id: ShortcutId): string {
  const { key, glyph, mod, shift, presses } = shortcuts[id].chord
  if (presses) return Array(presses).fill(glyph).join(' ')
  if (isMacPlatform) return `${shift ? '⇧' : ''}${mod ? '⌘' : ''}${glyph}`
  const name = key === 'ArrowUp' ? 'Up' : key === 'ArrowDown' ? 'Down' : glyph
  return [mod && 'Ctrl', shift && 'Shift', name].filter(Boolean).join('+')
}

/** The same binding key by key, for keycaps: ["⇧", "⌘", "P"] on macOS, ["Ctrl", "Shift", "P"] elsewhere. */
export function shortcutKeys(id: ShortcutId): string[] {
  return chordKeys(shortcuts[id].chord)
}

function chordKeys({ key, glyph, mod, shift, presses }: Chord): string[] {
  if (presses) return Array<string>(presses).fill(glyph)
  if (isMacPlatform) return [shift && '⇧', mod && '⌘', glyph].filter((part): part is string => Boolean(part))
  const name = key === 'ArrowUp' ? 'Up' : key === 'ArrowDown' ? 'Down' : glyph
  return [mod && 'Ctrl', shift && 'Shift', name].filter((part): part is string => Boolean(part))
}

type KeyEventLike = {
  key: string
  metaKey: boolean
  ctrlKey: boolean
  shiftKey: boolean
  altKey: boolean
  target?: EventTarget | null
}

const textInputTypes = new Set(['text', 'search', 'url', 'email', 'tel', 'password'])

/** Whether the key goes to a text field that holds text: the draft being written, a name being edited. */
function holdsText(target: EventTarget | null | undefined): boolean {
  const element = target as (HTMLElement & { value?: string; type?: string }) | null | undefined
  if (!element?.tagName) return false
  if (element.tagName === 'TEXTAREA') return !!element.value
  if (element.tagName === 'INPUT') return textInputTypes.has(element.type ?? '') && !!element.value
  return element.isContentEditable && !!element.textContent
}

/**
 * Punctuation sits on different keys, some behind Shift or Option: a Turkish keyboard types "/" with
 * Shift and "[" with Option. The key already says which character was typed, so allow Shift and macOS Option. Elsewhere Ctrl+Alt can be AltGr typing text.
 */
const isPunctuation = (key: string) => key.length === 1 && !/[\p{L}\p{N}]/u.test(key)

export function matchesShortcut(event: KeyEventLike, id: ShortcutId): boolean {
  const { key, mod = false, shift = false, yieldsToText = false } = shortcuts[id].chord
  if (yieldsToText && holdsText(event.target)) return false
  return (
    event.key.toLowerCase() === key.toLowerCase() &&
    hasModKey(event) === mod &&
    (isPunctuation(key) ? isMacPlatform || !event.altKey : event.shiftKey === shift && !event.altKey) &&
    // The other platform's modifier must not be held.
    (isMacPlatform ? !event.ctrlKey : !event.metaKey)
  )
}

/** The app's shortcuts as the reference lists them, by what they act on. */
export const shortcutSections: { title: string; ids: ShortcutId[] }[] = [
  { title: 'Go to', ids: ['search-sessions', 'dashboard', 'next-waiting', 'previous-session', 'next-session', 'navigate-back', 'navigate-forward'] },
  { title: 'Sessions', ids: ['new-session', 'new-tab', 'close-tab', 'find-in-session', 'toggle-changes'] },
  { title: 'Window', ids: ['toggle-sidebar', 'projects-view', 'activity-view', 'open-settings', 'show-shortcuts'] }
]

/** The message box's own keys. The composer handles them; the reference names them. */
export const composerKeys: { title: string; keys: string[] }[] = [
  { title: 'Send', chord: { key: 'Enter', glyph: '↵' } },
  { title: 'New line', chord: { key: 'Enter', glyph: '↵', shift: true } },
  { title: 'Queue or steer instead', chord: { key: 'Enter', glyph: '↵', mod: true } },
  shortcuts['stop-turn'],
  { title: 'Commands and skills', chord: { key: '/', glyph: '/' } },
  { title: 'Bring back the last turn’s message', chord: { key: 'ArrowUp', glyph: '↑' } },
  { title: 'Mention a file', chord: { key: '@', glyph: '@' } }
].map(({ title, chord }) => ({ title, keys: chordKeys(chord) }))
