// Design (pending, GEN-289): the rail set into the floating layout's sidebar card.
import type { ComponentProps, ReactNode } from 'react'
import { BrandMark, type BrandMarkTone } from '@/components/brand/brand-mark'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuLabel,
  ContextMenuRadioGroup,
  ContextMenuRadioItem,
  ContextMenuTrigger
} from '@/components/ui/context-menu'
import { IconButton } from '@/components/ui/icon-button'
import { FilterIcon, FoldersIcon } from '@/components/ui/icons'
import { cn } from '@/lib/class-names'
import { activityOrders, type ActivityOrder, type SidebarView } from './sidebar-view-toggle'

type SidebarRailProps = {
  /** Under the mark: the view switch (`RailViewSwitch`), then Search (`RailButton`). */
  children: ReactNode
  /** The rail's foot: the status icons stacked (`RailStatus`), then Settings. */
  foot?: ReactNode
  /** The app's mark: bright (the icon's own contrast, the default) or quiet; an open choice. */
  brandTone?: BrandMarkTone
  className?: string
}

/**
 * The narrow first tier of the sidebar, after the reference's two-tier sidebar but set into the
 * card rather than floating beside it (owner, GEN-289): a recessed strip at the card's leading
 * side, one tone step darker than the list. The app's mark leads; the destinations (Projects,
 * Activity) and Search follow as icons; the status readouts and Settings sit at its foot. New
 * session is not repeated here: the list's header and the window bar's + carry it, and the +
 * stays while the list is folded away and the rail is the whole sidebar.
 */
export function SidebarRail({ children, foot, brandTone, className }: SidebarRailProps) {
  return (
    <nav
      aria-label="Sidebar"
      data-slot="sidebar-rail"
      className={cn('flex w-12 shrink-0 flex-col items-center gap-1 py-2 surface-recess', className)}
    >
      <div className="flex h-control-md items-center">
        <BrandMark tone={brandTone} />
      </div>
      <div className="mt-2 flex flex-col items-center gap-1">{children}</div>
      {foot ? <div className="mt-auto flex flex-col items-center gap-1">{foot}</div> : null}
    </nav>
  )
}

/** An icon on the rail: the toolbar step, its tooltip to the right, in the sidebar's secondary text. */
export function RailButton({ className, ...props }: ComponentProps<typeof IconButton>) {
  return (
    <IconButton
      size="sm"
      side="right"
      className={cn('text-sidebar-secondary-foreground hover:text-sidebar-foreground', className)}
      {...props}
    />
  )
}

type RailViewSwitchProps = {
  view: SidebarView
  onViewChange: (view: SidebarView) => void
  activityOrder?: ActivityOrder
  /** Right-click on Activity chooses its order; choosing one also shows Activity in it. */
  onActivityOrderChange?: (order: ActivityOrder) => void
}

/**
 * Projects and Activity as two destinations on the rail, in place of the list's view toggle. The
 * one showing carries the current wash; ⌘1 and ⌘2 switch as before, and Activity keeps its
 * right-click menu for the order.
 */
export function RailViewSwitch({
  view,
  onViewChange,
  activityOrder = 'attention',
  onActivityOrderChange
}: RailViewSwitchProps) {
  const activity = (
    <RailButton
      label="Activity"
      hint={<ShortcutHint id="activity-view" />}
      aria-pressed={view === 'activity'}
      onClick={() => onViewChange('activity')}
    >
      <FilterIcon />
    </RailButton>
  )
  return (
    <>
      <RailButton
        label="Projects"
        hint={<ShortcutHint id="projects-view" />}
        aria-pressed={view === 'projects'}
        onClick={() => onViewChange('projects')}
      >
        <FoldersIcon />
      </RailButton>
      {onActivityOrderChange ? (
        <ContextMenu modal={false}>
          <ContextMenuTrigger asChild>{activity}</ContextMenuTrigger>
          <ContextMenuContent className="min-w-44">
            <ContextMenuLabel>Activity order</ContextMenuLabel>
            <ContextMenuRadioGroup
              value={activityOrder}
              onValueChange={(value) => onActivityOrderChange(value as ActivityOrder)}
            >
              {activityOrders.map((order) => (
                <ContextMenuRadioItem key={order.value} value={order.value}>
                  {order.label}
                </ContextMenuRadioItem>
              ))}
            </ContextMenuRadioGroup>
          </ContextMenuContent>
        </ContextMenu>
      ) : (
        activity
      )}
    </>
  )
}

/** The status bar's readouts stacked on the rail's foot: provider updates, usage, keep awake. */
export function RailStatus({ children }: { children: ReactNode }) {
  return (
    <div data-slot="rail-status" className="flex flex-col items-center gap-1 text-sidebar-secondary-foreground">
      {children}
    </div>
  )
}
