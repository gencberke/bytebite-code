import {
  ArrowDownIcon,
  ArrowUpIcon,
  ChevronDownMdIcon,
  ChevronRightMdIcon,
  DotsHorizontalIcon,
  PencilIcon,
  PinIcon,
  PlusIcon,
  TrashIcon,
  UnpinIcon
} from '@/components/ui/icons'
import { useEffect, useId, useLayoutEffect, useRef, type MouseEvent, type ReactNode } from 'react'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import { SessionTitleEditor } from './session-title-editor'
import { ProjectIcon } from './project-icon'
import { deviceIcon } from '@/components/remote/remote-view'
import { activityLabels } from './session-list-wording'
import type { ProjectView, SessionDevice } from './session-list-view'
import { showMoreSessions, sidebarLabels } from './session-list-wording'

/**
 * A top-level section of the sidebar: Pinned and Projects in the project view; Needs you,
 * Working, Done, Recent or the date groups in the activity view. Space above it and a sentence-case
 * heading set it apart, so sections never read as more sessions. No rule between sections
 * (owner's choice). Its action, such as New session, sits at the end of the heading (after Capy).
 * With `onToggle` the heading folds the section as a project bar does; it has no folder to show
 * whether it is open, so a chevron does, once the pointer or focus is on it or while it is folded
 * (owner, 2026-12-28: a chevron on every heading was noise).
 */
export function SessionSection({
  label,
  count,
  action,
  children,
  expanded = true,
  cards,
  onToggle,
  headless
}: {
  label: string
  count?: number
  action?: ReactNode
  children: ReactNode
  expanded?: boolean
  onToggle?: () => void
  /** Its rows are cards of several lines: space alone parts them, and the sections further. */
  cards?: boolean
  /** What is above already names the section; the label stays for assistive technology. */
  headless?: boolean
}) {
  const rowsId = useId()
  const Chevron = expanded ? ChevronDownMdIcon : ChevronRightMdIcon
  return (
    <section
      aria-label={label}
      data-slot="session-section"
      className={cn('flex flex-col gap-0.5', cards ? 'not-first:mt-6' : 'not-first:mt-4')}
    >
      {!headless && (
        <header
          className={cn(
            'group/section flex h-control-xs items-center gap-2 pr-2 text-xs font-medium text-muted-foreground',
            onToggle ? 'rounded-md transition-colors can-hover:hover:bg-sidebar-row-hover' : 'pl-2'
          )}
        >
          {onToggle ? (
            <RowButton
              // The heading around it carries the hover.
              variant="quiet"
              aria-expanded={expanded}
              aria-controls={expanded ? rowsId : undefined}
              onClick={onToggle}
              className="h-full flex-1 gap-1 pl-2"
            >
              <span className="min-w-0 truncate">{label}</span>
              <Chevron
                className={cn(
                  'size-3.5 shrink-0',
                  expanded &&
                    'can-hover:opacity-0 can-hover:group-focus-within/section:opacity-100 can-hover:group-hover/section:opacity-100'
                )}
              />
            </RowButton>
          ) : (
            <span className="min-w-0 flex-1 truncate">{label}</span>
          )}
          {count !== undefined && <span className="font-normal tabular-nums">{count}</span>}
          {action}
        </header>
      )}
      {expanded ? (
        <div id={rowsId} className={cards ? 'flex flex-col gap-2' : 'contents'}>
          {children}
        </div>
      ) : null}
    </section>
  )
}

/** One computer's part of the project view, once the list holds several. Its sections follow. */
export function DeviceSection({ device, children }: { device: SessionDevice; children: ReactNode }) {
  const Icon = deviceIcon(device.kind)
  return (
    <section
      aria-label={device.name}
      data-slot="device-section"
      className="flex flex-col not-first:mt-4 not-first:border-t not-first:pt-3"
    >
      <h3 className="flex h-control-sm items-center gap-2 px-2 text-label">
        <Icon aria-hidden="true" className="size-4 shrink-0 text-sidebar-secondary-foreground" />
        <bdi className="min-w-0 truncate">{device.name}</bdi>
        {!device.online && (
          <span className="text-xs font-normal text-sidebar-secondary-foreground">{activityLabels.offline}</span>
        )}
      </h3>
      {children}
    </section>
  )
}

/**
 * A project and its sessions in the project view, after Codex: the project name and the
 * session titles share one size and weight and start at the same edge, so the tile alone
 * marks the project, and space between groups marks where one ends. Rows inside a group
 * take `underProject` to align with the name. The tile starts at the section label's edge;
 * the project bar itself folds the group (owner's choice: no chevron, no count).
 */
export function ProjectGroup({
  project,
  onNewSession,
  children,
  expanded = true,
  onToggle,
  renaming,
  onRenameCommit,
  onRenameCancel,
  actions
}: {
  project: ProjectView
  onNewSession?: () => void
  children: ReactNode
  expanded?: boolean
  onToggle?: () => void
  renaming?: boolean
  onRenameCommit?: (name: string) => void
  onRenameCancel?: () => void
  actions?: {
    pinned: boolean
    onRename: () => void
    onPin: () => void
    /** Absent at that end of the list. */
    onMoveUp?: () => void
    onMoveDown?: () => void
    onRemove: () => void
  }
}) {
  const rowsId = useId()
  const bar = useRef<HTMLButtonElement>(null)
  const wasRenaming = useRef(renaming)
  // Closing the name editor returns focus to the bar it replaced, not to the page.
  useEffect(() => {
    if (wasRenaming.current && !renaming) bar.current?.focus({ preventScroll: true })
    wasRenaming.current = renaming
  }, [renaming])
  return (
    <section
      aria-label={project.name}
      data-slot="project-group"
      data-project-id={project.id}
      className="flex flex-col gap-0.5 not-first-of-type:mt-3"
    >
      <div className="group/project flex h-control-md items-center gap-1 rounded-md pr-1 text-sidebar-foreground transition-colors can-hover:hover:bg-sidebar-row-hover has-[[data-state=open]]:bg-sidebar-row-hover">
        {renaming && onRenameCommit && onRenameCancel ? (
          <span className="flex min-w-0 flex-1 items-center gap-2 pl-2">
            <ProjectIcon open={expanded} className="text-sidebar-secondary-foreground" />
            <SessionTitleEditor
              title={project.name}
              label="Project title"
              onCommit={onRenameCommit}
              onCancel={onRenameCancel}
            />
          </span>
        ) : (
          <RowButton
            ref={bar}
            title={project.root}
            aria-description={project.root}
            // The bar around it carries the hover.
            variant="quiet"
            aria-expanded={onToggle ? expanded : undefined}
            aria-controls={onToggle && expanded ? rowsId : undefined}
            disabled={!onToggle}
            onClick={onToggle}
            // ui-check-ignore disabled-opacity: a project that cannot fold is a label, not an unavailable action
            className="h-full flex-1 gap-2 pl-2 disabled:opacity-100"
          >
            <ProjectIcon open={expanded} className="text-sidebar-secondary-foreground" />
            <span className="min-w-0 flex-1 text-fade text-row">{project.name}</span>
          </RowButton>
        )}
        {onNewSession ? (
          <IconButton
            size="xs"
            label={`New session in ${project.name}`}
            tooltip={project.root ? `New session in ${project.root}` : 'New session'}
            aria-description={project.root}
            onClick={onNewSession}
            className="text-sidebar-secondary-foreground can-hover:opacity-0 can-hover:group-hover/project:opacity-100 can-hover:group-focus-within/project:opacity-100 can-hover:group-has-[[data-state=open]]/project:opacity-100"
          >
            <PlusIcon />
          </IconButton>
        ) : null}
        {actions ? (
          <DropdownMenu modal={false}>
            <DropdownMenuTrigger asChild>
              <IconButton
                size="xs"
                label={`Project actions: ${project.name}`}
                tooltip="Project actions"
                className="text-sidebar-secondary-foreground can-hover:opacity-0 can-hover:group-hover/project:opacity-100 can-hover:group-focus-within/project:opacity-100 data-[state=open]:opacity-100"
              >
                <DotsHorizontalIcon />
              </IconButton>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="min-w-52">
              <DropdownMenuItem onSelect={actions.onRename}>
                <PencilIcon />
                Rename
              </DropdownMenuItem>
              <DropdownMenuItem onSelect={actions.onPin}>
                {actions.pinned ? <UnpinIcon /> : <PinIcon />}
                {actions.pinned ? 'Unpin' : 'Pin'}
              </DropdownMenuItem>
              <DropdownMenuItem disabled={!actions.onMoveUp} onSelect={actions.onMoveUp}>
                <ArrowUpIcon />
                Move up
              </DropdownMenuItem>
              <DropdownMenuItem disabled={!actions.onMoveDown} onSelect={actions.onMoveDown}>
                <ArrowDownIcon />
                Move down
              </DropdownMenuItem>
              <DropdownMenuSeparator />
              <DropdownMenuItem variant="destructive" onSelect={actions.onRemove}>
                <TrashIcon />
                Remove…
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        ) : null}
      </div>
      {expanded ? (
        <div id={rowsId} className="contents">
          {children}
        </div>
      ) : null}
    </section>
  )
}

/**
 * The end of a group that lists only its newest Sessions (GEN-290, after T3 Code's settled shelf):
 * a quiet row that reveals the next page, and once the group shows more than its first Sessions,
 * a row that folds it back. Each is a sidebar row whose text starts where the rows' marks start.
 * When the row that held keyboard focus goes (the last page shown, or the group folded back), focus
 * moves to the row that stays.
 */
export function MoreSessions({
  more,
  canShowLess,
  underProject,
  onShowMore,
  onShowLess
}: {
  /** How many Sessions Show more adds; 0 when every Session is listed. */
  more: number
  canShowLess: boolean
  /** Inside a project group: the text starts where the rows' harness marks start. */
  underProject?: boolean
  onShowMore: () => void
  onShowLess: () => void
}) {
  const moreRow = useRef<HTMLButtonElement>(null)
  const lessRow = useRef<HTMLButtonElement>(null)
  const handOff = useRef<'more' | 'less'>(undefined)
  useLayoutEffect(() => {
    const target = handOff.current
    handOff.current = undefined
    if (!target) return
    const active = document.activeElement
    if (active && active !== document.body) return
    ;(target === 'more' ? moreRow : lessRow).current?.focus({ preventScroll: true })
  })
  // Only a row that held focus passes it on, so a pointer click moves no focus.
  const handOffFrom = (event: MouseEvent<HTMLButtonElement>, target: 'more' | 'less') => {
    if (document.activeElement === event.currentTarget) handOff.current = target
  }
  const className = cn('h-control-md pr-2 text-row text-sidebar-secondary-foreground', underProject ? 'pl-8' : 'pl-2')
  return (
    <>
      {more > 0 ? (
        <RowButton
          ref={moreRow}
          variant="sidebar"
          data-slot="show-more-sessions"
          className={className}
          onClick={(event) => {
            handOffFrom(event, 'less')
            onShowMore()
          }}
        >
          {showMoreSessions(more)}
        </RowButton>
      ) : null}
      {canShowLess ? (
        <RowButton
          ref={lessRow}
          variant="sidebar"
          data-slot="show-less-sessions"
          className={className}
          onClick={(event) => {
            handOffFrom(event, 'more')
            onShowLess()
          }}
        >
          {sidebarLabels.showLess}
        </RowButton>
      ) : null}
    </>
  )
}
