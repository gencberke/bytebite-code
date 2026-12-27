import { Fragment, useEffect, useId, useRef, useState } from 'react'
import type { ArchivedSessionRowView, ArchivedSessionsView } from '@/components/settings/session-archive-view'
import { archivedNow, sessionArchiveLabels as labels } from '@/components/settings/session-archive-wording'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { ArchiveIcon, ArrowRotateCcwIcon, ChevronDownMdIcon, ChevronRightMdIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { DeviceSection } from './session-list-groups'
import type { SessionDevice } from './session-list-view'
import { ProjectIcon } from './project-icon'
import { SessionContextMenu, type SessionIdActions } from './session-menu'
import { SessionSurface } from './session-surface'

export type ArchiveTraySection = {
  id: string
  /** The computer whose list this is, shown when more than one contributes rows. */
  device?: SessionDevice
  view: ArchivedSessionsView
  selected?: string
  idActions: (row: ArchivedSessionRowView) => SessionIdActions
  onOpen: (id: string) => void
  onRestore?: (id: string) => void
  onRetry: () => void
  onShowMore: () => void
}

type ArchiveTrayShared = {
  watch: () => () => void
  /** The title of the Session the user just archived, while Undo is offered. */
  justArchived?: string
  onUndo?: () => void
}

type ArchiveTraySingle = ArchiveTrayShared & {
  idActions: (row: ArchivedSessionRowView) => SessionIdActions
  view: ArchivedSessionsView
  selected?: string
  onOpen: (id: string) => void
  onRestore?: (id: string) => void
  onRetry: () => void
  onShowMore: () => void
}

type ArchiveTrayMultiple = ArchiveTrayShared & {
  sections: readonly ArchiveTraySection[]
}

/** The archive read supplies Project and archive time, without the provider or last Turn of an active card. */
export function ArchiveTray(props: ArchiveTraySingle | ArchiveTrayMultiple) {
  const sections: readonly ArchiveTraySection[] =
    'sections' in props
      ? props.sections
      : [
          {
            id: '',
            view: props.view,
            selected: props.selected,
            idActions: props.idActions,
            onOpen: props.onOpen,
            onRestore: props.onRestore,
            onRetry: props.onRetry,
            onShowMore: props.onShowMore
          }
        ]
  const { watch, justArchived, onUndo } = props
  const [open, setOpen] = useState(false)
  // Thus collapsed never reads any computer's archive, including remote ones.
  useEffect(() => (open ? watch() : undefined), [open, watch])
  const heading = useRef<HTMLButtonElement>(null)
  const listId = useId()
  const mixed = sections.length > 1
  const allReady = sections.length > 0 && sections.every(({ view }) => view.status === 'ready')
  const count = allReady
    ? sections.reduce((total, { view }) => total + (view.status === 'ready' ? view.rows.length : 0), 0)
    : undefined
  const hasMore = sections.some(({ view }) => view.status === 'ready' && view.hasMore)
  if (!sections.length) return null
  return (
    <section
      aria-label={labels.list}
      className="mx-2 my-3 flex max-h-1/2 min-h-0 shrink-0 flex-col gap-1 overflow-hidden rounded-md bg-sidebar-accent"
    >
      <RowButton
        ref={heading}
        variant="sidebar"
        aria-label="Archived"
        aria-controls={listId}
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="h-control-md shrink-0 px-2 text-label text-sidebar-secondary-foreground"
      >
        <ArchiveIcon className="size-4" />
        <span className="flex-1">Archived</span>
        {count !== undefined && (
          <span className="text-xs tabular-nums">
            {count}
            {hasMore ? '+' : ''}
          </span>
        )}
        {open ? <ChevronDownMdIcon className="size-4" /> : <ChevronRightMdIcon className="size-4" />}
      </RowButton>
      <div role="status" className="shrink-0">
        {justArchived !== undefined && onUndo ? (
          <div className="flex items-center gap-2 pb-1 pl-2 text-xs text-sidebar-secondary-foreground">
            <span className="min-w-0 flex-1 truncate">{archivedNow(justArchived)}</span>
            <Button
              variant="ghost"
              size="xs"
              onClick={() => {
                heading.current?.focus({ preventScroll: true })
                onUndo()
              }}
            >
              {labels.undo}
            </Button>
          </div>
        ) : null}
      </div>
      <div id={listId} hidden={!open} className="min-h-0 overflow-y-auto">
        {open &&
          sections.map((section) => {
            const { view } = section
            const content =
              view.status === 'loading' ? (
                <p role="status" className="px-2 py-1 text-xs text-muted-foreground">
                  {labels.loading}
                </p>
              ) : (
                <>
                  {view.status === 'ready' && (
                    <>
                      {view.rows.map((row) => (
                        <SessionContextMenu
                          key={`${section.id}:${row.id}`}
                          title={row.title}
                          actions={section.idActions(row)}
                        >
                          <SessionSurface
                            label={row.title}
                            description={mixed ? section.device?.name : undefined}
                            current={section.selected === row.id}
                            onSelect={() => section.onOpen(row.id)}
                            className="group/archive gap-1 px-2 py-2"
                          >
                            <div className="relative flex items-center gap-1.5 text-xs text-sidebar-secondary-foreground">
                              {row.projectName && <ProjectIcon className="size-3.5 shrink-0" />}
                              <span className="min-w-0 flex-1 truncate pr-6">
                                {row.projectName ?? labels.withoutProject}
                              </span>
                              {section.onRestore && (
                                <IconButton
                                  label={`Restore ${row.title}`}
                                  tooltip={labels.restore}
                                  size="xs"
                                  disabled={row.restoring}
                                  aria-busy={row.restoring || undefined}
                                  className="absolute right-0 can-hover:opacity-0 can-hover:group-hover/archive:opacity-100 can-hover:group-focus-within/archive:opacity-100"
                                  onClick={(event) => {
                                    event.stopPropagation()
                                    heading.current?.focus({ preventScroll: true })
                                    section.onRestore?.(row.id)
                                  }}
                                >
                                  <ArrowRotateCcwIcon />
                                </IconButton>
                              )}
                            </div>
                            <span className="text-fade text-row">{row.title}</span>
                            <span className="text-fade text-xs text-muted-foreground">{row.archivedLabel}</span>
                          </SessionSurface>
                          {row.restoreError && (
                            <p role="alert" className="px-2 text-xs text-destructive">
                              {row.restoreError}
                            </p>
                          )}
                        </SessionContextMenu>
                      ))}
                      {!view.rows.length && !view.hasMore && (
                        <p className="px-2 py-1 text-xs text-muted-foreground">{labels.empty}</p>
                      )}
                      {view.hasMore && !view.error && (
                        <RowButton
                          variant="sidebar"
                          disabled={view.loadingMore}
                          onClick={section.onShowMore}
                          className="h-control-md px-2 text-row"
                        >
                          {view.loadingMore ? labels.loading : labels.showMore}
                        </RowButton>
                      )}
                    </>
                  )}
                  {view.error && (
                    <>
                      <p role="alert" className="px-2 text-xs text-destructive">
                        {view.error}
                      </p>
                      <RowButton variant="sidebar" onClick={section.onRetry} className="h-control-md px-2 text-row">
                        {labels.retry}
                      </RowButton>
                    </>
                  )}
                </>
              )
            if (!mixed) return <Fragment key={section.id}>{content}</Fragment>
            return section.device ? (
              <DeviceSection key={section.id} device={section.device}>
                {content}
              </DeviceSection>
            ) : (
              <div key={section.id} role="group" aria-label={section.id} className="contents">
                {content}
              </div>
            )
          })}
      </div>
    </section>
  )
}
