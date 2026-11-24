// Pending GEN-250 design (not approved): a Turn's changes folded into one line that opens
// Changes in the side panel. The approved `TurnChangesCard` stays.
import { FilePen } from 'lucide-react'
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
 * "Edited 3 files +41 −7" under the reply, in the tool rows' language: the edit glyph, the muted
 * verb and count, the diff counts. It opens Changes rather than folding, so it has no chevron;
 * its name says where it goes. A Turn without changes has no line.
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
      className="min-h-control-sm w-auto max-w-full self-start gap-2 px-1 text-sm text-chat-foreground-faint hover:text-chat-foreground"
    >
      <span className="flex min-w-0 items-center gap-1">
        <span className="flex size-4 shrink-0 items-center justify-center">
          <FilePen aria-hidden="true" className="size-3.5" />
        </span>
        <span className="min-w-0 truncate">{label}</span>
      </span>
      <ChangeCountLabels additions={additions} deletions={deletions} />
    </RowButton>
  )
}
