import type { MatchRange } from './session-search-view'

/** Text with its matched ranges in the strong foreground. Ranges must be sorted and must not overlap. */
export function HighlightedText({ text, matches }: { text: string; matches: MatchRange[] }) {
  if (matches.length === 0) return <>{text}</>
  const parts: React.ReactNode[] = []
  let cursor = 0
  for (const { start, end } of matches) {
    if (start > cursor) parts.push(text.slice(cursor, start))
    parts.push(
      <mark key={start} className="bg-transparent font-medium text-foreground">
        {text.slice(start, end)}
      </mark>
    )
    cursor = end
  }
  if (cursor < text.length) parts.push(text.slice(cursor))
  return <>{parts}</>
}
