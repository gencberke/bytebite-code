import { PencilIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'

export type TurnChangesLineView = {
  fileCount: number
  additions: number
  deletions: number
  kind: 'added' | 'deleted' | 'edited'
  singlePath?: string
}

const countLabel = (count: number) => count.toLocaleString('en-US')
const verbs = { added: 'Created', deleted: 'Deleted', edited: 'Edited' } as const
/** The counts are this Turn's; what opens is the workspace as it is now (GEN-286). */
const turnChangesDestination = 'Open current workspace changes'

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
 * verb and count, the diff counts. It opens Changes rather than folding, so it has no chevron.
 * The counts were saved with the Turn, but Changes shows the workspace as it is now, so the
 * tooltip and the accessible name say that. A Turn without changes has no line.
 */
export function TurnChangesLine({
  changes,
  onOpen,
  tooltipOpen
}: {
  changes?: TurnChangesLineView
  onOpen: () => void
  /** Holds the tooltip open, for a fixture that shows it. */
  tooltipOpen?: boolean
}) {
  if (!changes || changes.fileCount === 0) return null
  const { fileCount, singlePath, kind, additions, deletions } = changes
  const label = `${verbs[kind]} ${fileCount === 1 ? singlePath : `${countLabel(fileCount)} files`}`
  const spoken = [label]
  if (additions > 0) spoken.push(`${countLabel(additions)} added`)
  if (deletions > 0) spoken.push(`${countLabel(deletions)} removed`)
  return (
    <Tooltip open={tooltipOpen}>
      <TooltipTrigger asChild>
        <RowButton
          variant="quiet"
          data-slot="turn-changes-line"
          onClick={onOpen}
          aria-label={`${spoken.join(', ')}. ${turnChangesDestination}`}
          className="min-h-control-sm w-auto max-w-full self-start gap-2 px-1 text-sm text-chat-foreground-faint hover:text-chat-foreground"
        >
          <span className="flex min-w-0 items-center gap-1">
            <span className="flex size-4 shrink-0 items-center justify-center">
              <PencilIcon aria-hidden="true" className="size-3.5" />
            </span>
            <span className="min-w-0 overflow-hidden text-ellipsis whitespace-pre">{label}</span>
          </span>
          {(additions > 0 || deletions > 0) && <ChangeCountLabels additions={additions} deletions={deletions} />}
        </RowButton>
      </TooltipTrigger>
      <TooltipContent side="bottom" align="start">
        {turnChangesDestination}
      </TooltipContent>
    </Tooltip>
  )
}
