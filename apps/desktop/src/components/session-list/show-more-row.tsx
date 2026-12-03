// Design (pending proposal, GEN-289; not approved, not wired into the app): the end of a long
// Project group, after T3 Code's thread list and the fullness proposal's first five rows.
import { RowButton } from '@/components/ui/row-button'

/**
 * The last row of a Project group that lists its newest Sessions first and holds the rest back:
 * "Show more" in the secondary text, starting where the Sessions' marks start.
 */
export function ShowMoreRow({ hidden, onShowMore }: { hidden: number; onShowMore: () => void }) {
  return (
    <RowButton
      variant="sidebar"
      onClick={onShowMore}
      data-slot="show-more-row"
      className="h-control-md gap-2 pr-2 pl-8 text-row text-sidebar-secondary-foreground can-hover:hover:text-sidebar-foreground"
    >
      Show more
      <span className="text-xs tabular-nums">{hidden}</span>
    </RowButton>
  )
}
