import { OutputRetentionRow, type OutputRetentionProps } from './output-retention-row'
import { useEffect, useLayoutEffect, useRef } from 'react'
import { archivePeriods } from '@/lib/archive-periods'
import { Button } from '@/components/ui/button'
import { ExclamationMarkCircleIcon } from '@/components/ui/icons'
import { PendingIcon } from '@/components/ui/pending-icon'
import { ChoiceRow, SettingsGroup, SettingsNote, SettingsRow } from './settings-rows'
import type { ArchivedSessionsView, AutomaticArchiveView } from './session-archive-view'
import { sessionArchiveLabels as labels } from './session-archive-wording'

function periodChoice(days: number | null) {
  return days === null ? 'off' : `days-${days}`
}

function periodOptions(saved: number | null) {
  // Preserve a custom interval saved before presets until the owner changes it.
  const days = saved !== null && !archivePeriods.includes(saved) ? [...archivePeriods, saved] : archivePeriods
  return {
    off: 'Off',
    ...Object.fromEntries(days.map((day) => [periodChoice(day), day === 1 ? '1 day' : `${day} days`]))
  }
}

function chosenDays(choice: string) {
  return choice === 'off' ? null : Number(choice.slice('days-'.length))
}

export function AutomaticArchiveGroup({
  view,
  onDaysChange,
  onDeleteDaysChange,
  output
}: {
  output?: OutputRetentionProps
  view: AutomaticArchiveView
  onDaysChange: (days: number | null) => void
  onDeleteDaysChange: (days: number | null) => void
}) {
  return (
    <SettingsGroup title={labels.group} showTitle={false}>
      <ChoiceRow
        label={labels.automatic}
        description={labels.automaticDescription}
        options={periodOptions(view.days)}
        value={periodChoice(view.days)}
        onChange={(choice) => onDaysChange(chosenDays(choice))}
      />
      <ChoiceRow
        label={labels.deleteAfter}
        description={labels.deleteDescription}
        options={periodOptions(view.deleteDays)}
        value={periodChoice(view.deleteDays)}
        onChange={(choice) => onDeleteDaysChange(chosenDays(choice))}
      />
      {output && <OutputRetentionRow {...output} />}
      {view.days !== null && view.deleteDays !== null && (
        <SettingsNote>
          After {view.days} {view.days === 1 ? 'day' : 'days'} of inactivity, a session moves to Archived. Unless
          restored, it is deleted {view.deleteDays} days later ({view.days + view.deleteDays} days total).
        </SettingsNote>
      )}
    </SettingsGroup>
  )
}

/**
 * The archived Sessions, newest archived first, with Open and Restore on each. A restored row leaves
 * the list; focus that was on it moves to the row that took its place, else the one before it.
 */
export function ArchivedSessionsGroup({
  view,
  onOpen,
  onRestore,
  onRetry,
  onShowMore,
  watch
}: {
  view: ArchivedSessionsView
  /** Held while the list shows, so it reads and follows changes meanwhile; returns the release. */
  watch?: () => () => void
  /** Absent where an archived Session cannot be opened. */
  onOpen?: (id: string) => void
  onRestore: (id: string) => void
  onRetry: () => void
  onShowMore: () => void
}) {
  const list = useRef<HTMLDivElement>(null)
  useEffect(() => watch?.(), [watch])
  const restoring = useRef<{ id: string; index: number } | undefined>(undefined)
  const rows = view.status === 'ready' ? view.rows : undefined
  useLayoutEffect(() => {
    const pending = restoring.current
    if (!pending || !rows) return
    const rowIndex = rows.findIndex((entry) => entry.id === pending.id)
    if (rows[rowIndex]?.restoring) return
    restoring.current = undefined
    const active = document.activeElement
    if (active && active !== document.body && active.isConnected) return
    const buttons = [...(list.current?.querySelectorAll<HTMLElement>('[data-archived-restore]') ?? [])]
    // A failed Restore keeps its row and its button, wherever rows archived meanwhile moved it;
    // a restored row hands focus to the next.
    const target = rowIndex !== -1 ? rowIndex : Math.min(pending.index, buttons.length - 1)
    buttons[target]?.focus()
  }, [rows])
  return (
    <SettingsGroup title={labels.list} description={labels.listDescription}>
      <div ref={list} data-slot="archived-sessions" aria-busy={view.status === 'loading'} className="contents">
        {view.status === 'loading' ? (
          <SettingsRow
            label={
              <span role="status" className="flex items-center gap-2 text-muted-foreground">
                <PendingIcon className="size-3.5" />
                {labels.loading}
              </span>
            }
          />
        ) : view.status === 'error' ? (
          <ArchiveError error={view.error} onRetry={onRetry} />
        ) : (
          <>
            {view.rows.length ? null : <SettingsNote>{labels.empty}</SettingsNote>}
            {view.rows.map((row, index) => (
              <SettingsRow
                key={row.id}
                label={<span className="block truncate">{row.title}</span>}
                description={
                  row.restoreError ? (
                    <span role="alert" className="flex items-start gap-1.5 text-destructive">
                      <ExclamationMarkCircleIcon className="mt-px size-3.5 shrink-0" />
                      {row.restoreError}
                    </span>
                  ) : (
                    `${row.projectName ?? labels.withoutProject} · ${row.archivedLabel}`
                  )
                }
              >
                <div className="flex shrink-0 items-center gap-2">
                  {onOpen ? (
                    <Button
                      variant="ghost"
                      size="sm"
                      aria-label={`${labels.open} ${row.title}`}
                      onClick={() => onOpen(row.id)}
                    >
                      {labels.open}
                    </Button>
                  ) : null}
                  <Button
                    variant="outline"
                    size="sm"
                    data-archived-restore=""
                    aria-label={`${labels.restore} ${row.title}`}
                    disabled={row.restoring}
                    onClick={() => {
                      restoring.current = { id: row.id, index }
                      onRestore(row.id)
                    }}
                  >
                    {row.restoring ? <PendingIcon /> : null}
                    {labels.restore}
                  </Button>
                </div>
              </SettingsRow>
            ))}
            {view.error ? <ArchiveError error={view.error} onRetry={onRetry} /> : null}
            {view.hasMore && !view.error ? (
              <div className="px-4 py-3">
                <Button variant="outline" size="sm" disabled={view.loadingMore} onClick={onShowMore}>
                  {view.loadingMore ? <PendingIcon /> : null}
                  {labels.showMore}
                </Button>
              </div>
            ) : null}
          </>
        )}
      </div>
    </SettingsGroup>
  )
}

function ArchiveError({ error, onRetry }: { error: string; onRetry: () => void }) {
  return (
    <SettingsRow
      label={
        <span role="alert" className="flex items-start gap-1.5">
          <ExclamationMarkCircleIcon className="mt-0.5 size-3.5 shrink-0 text-destructive" />
          {error}
        </span>
      }
    >
      <Button variant="outline" size="sm" onClick={onRetry}>
        {labels.retry}
      </Button>
    </SettingsRow>
  )
}
