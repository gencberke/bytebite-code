import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import { Button } from '@/components/ui/button'
import { ExclamationMarkCircleIcon } from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { PendingIcon } from '@/components/ui/pending-icon'
import { Switch } from '@/components/ui/switch'
import { SettingsGroup, SettingsNote, SettingsRow } from './settings-rows'
import type { ArchivedSessionsView, AutomaticArchiveView } from './session-archive-view'
import { automaticArchiveDays, sessionArchiveLabels as labels } from './session-archive-wording'

/** The period typed into the field, or undefined unless it is a whole number of days in range. */
function parsedDays(text: string): number | undefined {
  const trimmed = text.trim()
  if (!/^\d+$/.test(trimmed)) return undefined
  const days = Number(trimmed)
  return days >= automaticArchiveDays.min && days <= automaticArchiveDays.max ? days : undefined
}

/**
 * Automatic archive (GEN-45): Off, or a whole number of days from 1 to 90. Turning it on proposes
 * seven days. Only an already enabled period saves on blur.
 */
export function AutomaticArchiveGroup({
  view,
  onDaysChange,
  defaultText
}: {
  view: AutomaticArchiveView
  onDaysChange: (days: number | null) => void
  /** Fixtures only: what the field holds before the user edits it. */
  defaultText?: string
}) {
  const [choosing, setChoosing] = useState(view.days === null && defaultText !== undefined)
  const switchRef = useRef<HTMLButtonElement>(null)
  const saved = String(view.days ?? automaticArchiveDays.prefill)
  const [text, setText] = useState(defaultText ?? saved)
  const [shownDays, setShownDays] = useState(view.days)
  // Off and seven days display the same suggestion, but only Off can have a pending confirmation.
  if (shownDays !== view.days) {
    setShownDays(view.days)
    setChoosing(false)
    setText(saved)
  }
  const invalid = parsedDays(text) === undefined
  const commit = () => {
    const days = parsedDays(text)
    if (days === undefined) return
    setChoosing(false)
    if (days !== view.days) onDaysChange(days)
  }
  const period = (
    <SettingsRow
      label={labels.after}
      description={
        invalid ? (
          <span id="automatic-archive-days-error" className="text-destructive">
            {labels.invalidDays}
          </span>
        ) : (
          labels.afterDescription
        )
      }
    >
      <div className="flex shrink-0 items-center gap-2 text-row text-muted-foreground">
        <Input
          aria-label={`${labels.after}, ${labels.days}`}
          data-revert-on-escape={text !== saved ? '' : undefined}
          aria-invalid={invalid || undefined}
          aria-describedby={invalid ? 'automatic-archive-days-error' : undefined}
          className="w-20 text-right tabular-nums"
          inputMode="numeric"
          value={text}
          onChange={(event) => setText(event.target.value)}
          onBlur={(event) => {
            if (!choosing && event.relatedTarget !== switchRef.current) commit()
          }}
          onKeyDown={(event) => {
            if (event.key === 'Enter') commit()
            else if (event.key === 'Escape' && text !== saved) {
              // Escape reverts the field first; a second Escape reaches Settings and closes it.
              event.stopPropagation()
              setText(saved)
            }
          }}
        />
        {labels.days}
      </div>
    </SettingsRow>
  )
  return (
    <SettingsGroup title={labels.group} showTitle={false}>
      <SettingsRow label={labels.automatic} description={labels.automaticDescription}>
        <Switch
          aria-label={labels.automatic}
          checked={view.days !== null}
          ref={switchRef}
          onCheckedChange={(on) => {
            if (on) {
              setText(saved)
              setChoosing(true)
            } else onDaysChange(null)
          }}
        />
      </SettingsRow>
      {view.days !== null ? (
        period
      ) : choosing ? (
        <Dialog open onOpenChange={setChoosing}>
          <DialogContent
            onCloseAutoFocus={(event) => {
              event.preventDefault()
              switchRef.current?.focus()
            }}
          >
            <DialogHeader>
              <DialogTitle>Turn on automatic archiving?</DialogTitle>
              <DialogDescription>
                Matching sessions move to Archived immediately. You can restore them at any time.
              </DialogDescription>
            </DialogHeader>
            <div className="surface-inset">{period}</div>
            <DialogFooter>
              <Button variant="outline" onClick={() => setChoosing(false)}>
                Cancel
              </Button>
              <Button disabled={invalid} onClick={commit}>
                Turn on
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      ) : null}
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
