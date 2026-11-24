// Pending GEN-250 design (not approved): a Turn's changes folded into one line that opens the
// side panel's Changes tab. The approved `TurnChangesCard` stays.
import { FileDiff, PanelRight } from 'lucide-react'
import { RowButton } from '@/components/ui/row-button'
import { countLabel, turnChangesLabel } from './pending-turn-wording'
import type { TurnChangesSummaryView } from './pending-turn-view'

/** "+12,408 −3,977" in the diff colors; a zero side is left out. */
export function ChangeCountLabels({ additions, deletions }: { additions: number; deletions: number }) {
  return (
    <span aria-hidden="true" className="flex shrink-0 items-center gap-1 text-xs tabular-nums">
      {additions > 0 && <span className="text-chat-diff-added">+{countLabel(additions)}</span>}
      {deletions > 0 && <span className="text-chat-diff-removed">−{countLabel(deletions)}</span>}
    </span>
  )
}

/**
 * "Edited 3 files  +41 −7" under the reply. It is not a disclosure: it opens the Changes tab, so
 * it ends with the side panel's mark (shown on hover and focus) instead of a chevron. A Turn
 * without changes has no line.
 */
export function TurnChangesLine({ changes, onOpen }: { changes: TurnChangesSummaryView; onOpen: () => void }) {
  if (changes.files.length === 0) return null
  const additions = changes.files.reduce((sum, file) => sum + file.additions, 0)
  const deletions = changes.files.reduce((sum, file) => sum + file.deletions, 0)
  const label = turnChangesLabel(changes.files)
  return (
    <RowButton
      variant="quiet"
      data-slot="turn-changes-line"
      onClick={onOpen}
      aria-label={`${label}, ${countLabel(additions)} added, ${countLabel(deletions)} removed. Open in Changes`}
      className="group/changes min-h-control-sm w-auto max-w-full self-start px-1 text-sm text-chat-foreground-faint hover:text-chat-foreground"
    >
      <span className="flex min-w-0 items-center gap-1">
        <span className="flex size-4 shrink-0 items-center justify-center">
          <FileDiff aria-hidden="true" className="size-3.5" />
        </span>
        <span className="min-w-0 truncate">{label}</span>
      </span>
      <ChangeCountLabels additions={additions} deletions={deletions} />
      <PanelRight
        aria-hidden="true"
        className="size-3.5 shrink-0 can-hover:opacity-0 can-hover:group-hover/changes:opacity-100 can-hover:group-focus-visible/changes:opacity-100"
      />
    </RowButton>
  )
}
