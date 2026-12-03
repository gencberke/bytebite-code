// Design (pending proposal, GEN-289; not approved, not wired into the app): the archived Sessions
// in the floating layout's list column, opened from the Archived row at its foot. The same rows and
// actions as Settings → General's archived list (GEN-45), in the sidebar's shape.
import type { ArchivedSessionRowView } from '@/components/settings/session-archive-view'
import { sessionArchiveLabels as labels } from '@/components/settings/session-archive-wording'
import { Button } from '@/components/ui/button'
import { RowButton } from '@/components/ui/row-button'
import { Spinner } from '@/components/ui/spinner'

/**
 * Archived Sessions, newest archived first: the title, then the Project and when it was
 * archived. Choosing a row opens the Session to read; Restore, at its end on hover and focus,
 * brings it back to the sidebar.
 */
export function ArchivedSessionList({
  rows,
  onOpen,
  onRestore
}: {
  rows: ArchivedSessionRowView[]
  onOpen: (id: string) => void
  onRestore: (id: string) => void
}) {
  if (!rows.length) return <p className="px-2 py-1.5 text-row text-sidebar-secondary-foreground">{labels.empty}</p>
  return (
    <ul aria-label={labels.list} className="flex flex-col gap-0.5">
      {rows.map((row) => (
        <li key={row.id} className="group/archived relative">
          <RowButton
            variant="sidebar"
            aria-label={`${labels.open} ${row.title}`}
            onClick={() => onOpen(row.id)}
            className="flex-col items-stretch gap-0.5 py-1.5 pr-24 pl-2 can-hover:pr-2 can-hover:group-hover/archived:pr-24 can-hover:group-focus-within/archived:pr-24"
          >
            <span className="text-fade text-row">{row.title}</span>
            <span className="text-fade text-xs text-sidebar-secondary-foreground">
              {row.projectName ?? labels.withoutProject} · {row.archivedLabel}
            </span>
          </RowButton>
          <Button
            variant="outline"
            size="xs"
            aria-label={`${labels.restore} ${row.title}`}
            disabled={row.restoring}
            onClick={() => onRestore(row.id)}
            className="absolute top-1/2 right-2 -translate-y-1/2 can-hover:opacity-0 can-hover:group-hover/archived:opacity-100 can-hover:group-focus-within/archived:opacity-100"
          >
            {row.restoring ? <Spinner /> : null}
            {labels.restore}
          </Button>
        </li>
      ))}
    </ul>
  )
}
