// Design (pending proposal, GEN-289; not approved, not wired into the app): the floating layout.
import { useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from 'react'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { IconButton } from '@/components/ui/icon-button'
import { InfoIcon, PlusIcon, SidebarFloatingLeftIcon } from '@/components/ui/icons'
import { cn } from '@/lib/class-names'
import { FloatingBackdrop } from './floating-backdrop'
import { PanelResizeHandle } from './panel-resize-handle'
import { WindowControlsInset } from './window-controls-inset'

const LIST = { initial: 256, min: 208, max: 440 }
const SIDE_PANEL = { initial: 480, min: 320, max: 900 }
/** The rail's width (`w-12`), which stays when the list folds away. */
const RAIL = 48
/** Room the conversation keeps between the cards: its composer still fits at this width. */
const CONVERSATION_MIN = 240
/** The 8px between the cards and from the window's edges (`gap-2`, `px-2`). */
const GAP = 8

function limit({ min, max }: { min: number; max: number }, available: number) {
  return Math.max(min, Math.min(max, available))
}

type FloatingShellProps = {
  /** The sidebar's first tier, set into the card's leading side (`SidebarRail`). */
  rail: ReactNode
  /** The sidebar's second tier (`SidebarListColumn`); folded away while the sidebar is collapsed. */
  list: ReactNode
  sidebarCollapsed: boolean
  onSidebarCollapsedChange: (collapsed: boolean) => void
  /** Back and Forward, after the sidebar toggle (`NavigationButtons`). */
  navigation?: ReactNode
  /** New session on the window bar, as +. */
  onNewSession?: () => void
  /** The middle of the window bar: the Session's title (`WindowTitle`) or the tab strip. */
  title?: ReactNode
  /** The window bar's end: the Session's actions and the detail toggle (`DetailToggle`). */
  titlebarActions?: ReactNode
  /** The conversation, the New session draft or the landing; it sits on the backdrop itself. */
  children: ReactNode
  /** A column of small floating cards on the right (`FloatingCard`), top-aligned. */
  detail?: ReactNode
  /** A larger floating card for Changes or Files; it takes the detail column's place while open. */
  sidePanel?: ReactNode
  /** A modal covers the shell (Settings, a dialog, a preview): the scene rests. */
  covered?: boolean
  /** Which of the ocean scene's moments the backdrop shows; fixtures fix one. */
  sceneMoment?: number
  /**
   * What the scene keeps quiet around instead of the reading column, such as the New session
   * greeting and its composer; the scrim gives way too, so the art shows around them.
   */
  quiet?: RefObject<HTMLElement | null>
  /** The list's width to start from (208 to 440); fixtures show the narrowest and widest. */
  initialListWidth?: number
  className?: string
}

/**
 * The floating layout, after the owner's reference (GEN-289): the ocean scene fills the window,
 * and the sidebar, the detail cards, the side panel and the composer float on it as cards. The
 * window bar is transparent and drags the window: traffic lights, the sidebar toggle, Back and
 * Forward and New session at its start; the Session's title or its tabs in the middle; its
 * actions at the end. The sidebar is one card in two tiers, a rail set into its leading side and
 * the list beside it; collapsed, only the rail remains. The conversation needs no surface: it
 * reads on a soft scrim of the backdrop's tone. Everything this frame re-skins in the composites
 * it hosts is scoped under its `data-frame="floating"` (main.css).
 */
export function FloatingShell({
  rail,
  list,
  sidebarCollapsed,
  onSidebarCollapsedChange,
  navigation,
  onNewSession,
  title,
  titlebarActions,
  children,
  detail,
  sidePanel,
  covered = false,
  sceneMoment,
  quiet,
  initialListWidth = LIST.initial,
  className
}: FloatingShellProps) {
  const body = useRef<HTMLDivElement>(null)
  const reading = useRef<HTMLDivElement>(null)
  const [bodyWidth, setBodyWidth] = useState<number>()
  const [preferredListWidth, setListWidth] = useState(initialListWidth)
  const [preferredPanelWidth, setPanelWidth] = useState(SIDE_PANEL.initial)

  useLayoutEffect(() => {
    const element = body.current
    if (!element) return
    const measure = () => setBodyWidth(element.clientWidth || undefined)
    measure()
    if (typeof ResizeObserver === 'undefined') return
    const observer = new ResizeObserver(measure)
    observer.observe(element)
    return () => observer.disconnect()
  }, [])

  // The same available space sizes the cards and bounds their separators, as in AppShell.
  const space = (bodyWidth ?? Infinity) - CONVERSATION_MIN - RAIL - GAP * 4
  const listWidth = sidebarCollapsed
    ? 0
    : Math.min(preferredListWidth, limit(LIST, space - (sidePanel ? SIDE_PANEL.min : 0)))
  const panelMax = limit(SIDE_PANEL, space - listWidth)
  const panelWidth = sidePanel ? Math.min(preferredPanelWidth, panelMax) : 0
  const listMax = limit(LIST, space - panelWidth)

  return (
    <div
      data-slot="floating-shell"
      data-frame="floating"
      data-composer-glass
      data-covered={covered || undefined}
      className={cn('relative isolate flex h-full min-h-0 flex-col overflow-hidden text-sidebar-foreground', className)}
    >
      <FloatingBackdrop moving={!covered} quiet={quiet ?? reading} moment={sceneMoment} />

      {/*
        The bar's two ends share the width they leave equally (`flex-1 basis-0`, never narrower
        than their controls), so the title or the tab strip sits in the middle of the window.
      */}
      <header data-tauri-drag-region className="relative flex h-bar shrink-0 items-center gap-1 px-2">
        <div data-tauri-drag-region className="flex min-w-max flex-1 basis-0 items-center gap-0.5">
          <WindowControlsInset />
          <IconButton
            label={sidebarCollapsed ? 'Show sidebar' : 'Hide sidebar'}
            hint={<ShortcutHint id="toggle-sidebar" />}
            aria-expanded={!sidebarCollapsed}
            onClick={() => onSidebarCollapsedChange(!sidebarCollapsed)}
            className="text-sidebar-secondary-foreground"
          >
            <SidebarFloatingLeftIcon />
          </IconButton>
          {navigation}
          {onNewSession ? (
            <IconButton
              label="New session"
              hint={<ShortcutHint id="new-session" />}
              onClick={onNewSession}
              className="text-sidebar-secondary-foreground"
            >
              <PlusIcon />
            </IconButton>
          ) : null}
        </div>
        <div data-tauri-drag-region className="flex h-full min-w-0 shrink items-center justify-center">
          {title}
        </div>
        <div data-tauri-drag-region className="flex min-w-max flex-1 basis-0 items-center justify-end gap-0.5">
          {titlebarActions}
        </div>
      </header>

      <div ref={body} className="relative flex min-h-0 flex-1 gap-2 px-2 pb-2">
        <div className="relative flex shrink-0">
          <aside
            aria-label="Sessions"
            data-slot="floating-sidebar"
            style={sidebarCollapsed ? undefined : { width: RAIL + listWidth }}
            className="flex min-h-0 overflow-hidden surface-float"
          >
            {rail}
            {sidebarCollapsed ? null : list}
          </aside>
          {sidebarCollapsed ? null : (
            <PanelResizeHandle
              edge="right"
              label="Resize sidebar"
              width={listWidth}
              min={LIST.min}
              max={listMax}
              onWidthChange={setListWidth}
            />
          )}
        </div>

        <main data-slot="floating-center" className="relative isolate flex min-w-0 flex-1 flex-col text-foreground">
          {quiet ? null : (
            <>
              {/* The reading column's quiet: the scene calms behind it and the scrim lays its tone over it. */}
              <div aria-hidden="true" className="pointer-events-none -z-10 floating-scrim" />
              <div
                ref={reading}
                aria-hidden="true"
                className="pointer-events-none absolute inset-x-0 top-0 bottom-24 mx-auto max-w-(--chat-content-max-width)"
              />
            </>
          )}
          {children}
        </main>

        {sidePanel ? (
          <div className="relative flex shrink-0">
            <PanelResizeHandle
              edge="left"
              label="Resize panel"
              width={panelWidth}
              min={SIDE_PANEL.min}
              max={panelMax}
              onWidthChange={setPanelWidth}
            />
            <aside
              data-slot="floating-side-panel"
              style={{ width: panelWidth }}
              className="flex min-h-0 flex-col overflow-hidden text-foreground surface-float"
            >
              {sidePanel}
            </aside>
          </div>
        ) : detail ? (
          // The column scrolls when its cards outgrow the window. Its scroll box reaches past the
          // cards' edges (negative margin, equal padding) so their shadows are not cut, and keeps
          // room at its foot for the last card's shadow.
          <aside
            aria-label="Session details"
            data-slot="floating-detail"
            className="-mr-2 -mb-2 -ml-3 flex w-73 shrink-0 flex-col gap-2 overflow-y-auto overscroll-contain pr-2 pb-8 pl-3 text-foreground"
          >
            {detail}
          </aside>
        ) : null}
      </div>
    </div>
  )
}

/** Shows or hides the detail column, at the window bar's end. */
export function DetailToggle({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
  return (
    <IconButton
      label={open ? 'Hide session details' : 'Show session details'}
      aria-pressed={open}
      onClick={() => onOpenChange(!open)}
      className="text-muted-foreground"
    >
      <InfoIcon />
    </IconButton>
  )
}
