import type { IconComponent } from '@/components/ui/icons'
import type { ShortcutId } from '@/lib/shortcuts'
import type { MatchRange } from './session-search-view'

/** Something the app can do, offered in the ⌘K palette. */
export type PaletteCommand = {
  id: string
  /** What it does, starting with the verb or the place it opens. */
  label: string
  icon: IconComponent
  /** What it acts on, when the label does not say, such as the open Session's title. A query does not look here. */
  detail?: string
  /** Other words a reader may type for it. */
  keywords?: string
  shortcut?: ShortcutId
  /** Offered before anything is typed. The rest wait for a query, so the list stays short. */
  suggested?: boolean
  /** It opens a surface or a field that takes focus, so the palette does not give focus back. */
  movesFocus?: boolean
  run: () => void
}

export type CommandMatch = { command: PaletteCommand; labelMatches: MatchRange[] }

/** A query that starts with this asks for actions alone, whatever the Sessions are called. */
const actionPrefix = '>'

/** Whether the query asks for actions alone. */
export const asksForActions = (query: string) => query.trimStart().startsWith(actionPrefix)

/** Without case or accents, so "istanbul" finds "İstanbul" and "calisma" finds "Çalışma". */
const folded = (text: string) => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().replaceAll('ı', 'i')

const wordsOf = (text: string) =>
  folded(text)
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)

/**
 * The commands whose words start with every word of the query. A command found by its label comes
 * before one found only by a keyword; otherwise the given order stays.
 */
export function matchCommands(commands: PaletteCommand[], query: string): CommandMatch[] {
  const all = asksForActions(query)
  const typed = wordsOf(query)
  if (!typed.length) return commands.filter((c) => all || c.suggested).map((command) => ({ command, labelMatches: [] }))
  const found = commands.flatMap((command) => {
    const label = wordsOf(command.label)
    const words = [...label, ...wordsOf(command.keywords ?? '')]
    if (!typed.every((part) => words.some((word) => word.startsWith(part)))) return []
    const labelMatches = labelRanges(command.label, typed)
    return [{ command, labelMatches, byLabel: typed.every((part) => label.some((word) => word.startsWith(part))) }]
  })
  return [...found.filter((match) => match.byLabel), ...found.filter((match) => !match.byLabel)]
}

function labelRanges(label: string, typed: string[]): MatchRange[] {
  const ranges: MatchRange[] = []
  for (const word of label.matchAll(/[\p{L}\p{N}\p{M}]+/gu)) {
    const length = Math.max(0, ...typed.filter((part) => folded(word[0]).startsWith(part)).map((p) => p.length))
    if (!length) continue
    // Match lengths are folded. Highlight the corresponding original UTF-16
    // range, including combining marks attached to the last matched letter.
    let remaining = length
    for (const cluster of word[0].matchAll(/[^\p{M}]\p{M}*/gu)) {
      remaining -= folded(cluster[0]).length
      if (remaining <= 0) {
        ranges.push({ start: word.index, end: word.index + cluster.index + cluster[0].length })
        break
      }
    }
  }
  return ranges
}
