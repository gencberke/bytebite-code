// Design (pending proposal, GEN-289; not approved, not wired into the app): the floating layout.
import {
  createContext,
  useContext,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
  type RefObject
} from 'react'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { tasksLabel } from '@/components/session-inspector/session-inspector'
import { BackgroundTaskMark } from '@/components/session-timeline/background-task-row'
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
/** The detail column's cards (`w-68`). */
const DETAIL = 272

/**
 * Where the middle of the window bar sits. `window`: centered on the window, between ends of equal
 * width, for the one Session's title. `conversation`: over the conversation's column, from the
 * sidebar card's edge to the detail column's or side panel's, so it follows the sidebar's width;
 * the tab strip sits there (GEN-290).
 */
export type FloatingTitlePlacement = 'window' | 'conversation'

function limit({ min, max }: { min: number; max: number }, available: number) {
  return Math.max(min, Math.min(max, available))
}

type Quiet = RefObject<HTMLElement | null>

/** Lets the New session canvas hand the shell the area its scene keeps quiet around. */
const SceneQuiet = createContext<(quiet: Quiet | undefined) => void>(() => undefined)

/**
 * The New session canvas on the shell's backdrop (`NewSessionLaunch`'s `backdrop`): it draws no
 * scene of its own, and the shell's scene keeps quiet around its greeting and composer and moves
 * while it shows (owner, 2026-12-03: the art moves only on New session).
 */
export function ShellSceneQuiet({ quiet }: { quiet: Quiet }) {
  const setQuiet = useContext(SceneQuiet)
  // Before paint, so the scrim and the still scene never show for a frame on New session.
  useLayoutEffect(() => {
    setQuiet(quiet)
    return () => setQuiet(undefined)
  }, [quiet, setQuiet])
  return null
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
  /** New session in a tab beside the current one, as + on the window bar (the tab strip's own +). */
  onNewTab?: () => void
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
  /** The list's width to start from (208 to 440); fixtures show the narrowest and widest. */
  initialListWidth?: number
  /** Where the bar's middle (`title`) sits; centered on the window by default. */
  titlePlacement?: FloatingTitlePlacement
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
  onNewTab,
  title,
  titlebarActions,
  children,
  detail,
  sidePanel,
  covered = false,
  sceneMoment,
  initialListWidth = LIST.initial,
  titlePlacement = 'window',
  className
}: FloatingShellProps) {
  const body = useRef<HTMLDivElement>(null)
  const reading = useRef<HTMLDivElement>(null)
  const [bodyWidth, setBodyWidth] = useState<number>()
  const [preferredListWidth, setListWidth] = useState(initialListWidth)
  const [preferredPanelWidth, setPanelWidth] = useState(SIDE_PANEL.initial)
  // While the New session canvas shows, it hands over what the scene keeps quiet around, the scrim
  // gives way so the art shows around its greeting, and the scene moves. Behind a Session the
  // scene is a still picture, quiet around the reading column.
  const [canvasQuiet, setCanvasQuiet] = useState<Quiet>()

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

  // The same available space sizes the cards and bounds their separators, as in AppShell. The
  // detail column has a fixed width, so it is counted as the side panel's narrowest is.
  const space = (bodyWidth ?? Infinity) - CONVERSATION_MIN - RAIL - GAP * 4
  const trailingMin = sidePanel ? SIDE_PANEL.min : detail ? DETAIL : 0
  const listWidth = sidebarCollapsed ? 0 : Math.min(preferredListWidth, limit(LIST, space - trailingMin))
  const panelMax = limit(SIDE_PANEL, space - listWidth)
  const panelWidth = sidePanel ? Math.min(preferredPanelWidth, panelMax) : 0
  const listMax = limit(LIST, space - (sidePanel ? panelWidth : trailingMin))
  // Over the conversation, the bar's ends are as wide as the columns beside it (never narrower than
  // their own controls), so the middle starts and ends with the conversation's column.
  const overConversation = titlePlacement === 'conversation'
  const leadingWidth = overConversation ? RAIL + listWidth + GAP : undefined
  const trailingWidth = overConversation ? (sidePanel ? panelWidth : detail ? DETAIL : 0) + GAP : undefined

  return (
    <div
      data-slot="floating-shell"
      data-frame="floating"
      data-composer-glass
      data-covered={covered || undefined}
      className={cn('relative isolate flex h-full min-h-0 flex-col overflow-hidden text-sidebar-foreground', className)}
    >
      <FloatingBackdrop moving={!!canvasQuiet && !covered} quiet={canvasQuiet ?? reading} moment={sceneMoment} />

      {/*
        Centered on the window, the bar's two ends share the width they leave equally (`flex-1
        basis-0`, never narrower than their controls). Over the conversation, the middle takes the
        room between the columns beside it.
      */}
      <header
        data-tauri-drag-region
        data-title-placement={titlePlacement}
        className="relative flex h-bar shrink-0 items-center px-2"
      >
        <div
          data-tauri-drag-region
          style={{ width: leadingWidth }}
          className={cn(
            'flex min-w-max items-center gap-0.5 pr-1',
            titlePlacement === 'window' ? 'flex-1 basis-0' : 'shrink-0'
          )}
        >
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
          {onNewTab ? (
            <IconButton label="New session tab" onClick={onNewTab} className="text-sidebar-secondary-foreground">
              <PlusIcon />
            </IconButton>
          ) : null}
        </div>
        <div
          data-tauri-drag-region
          className={cn(
            'flex h-full min-w-0 items-center',
            titlePlacement === 'window' ? 'shrink justify-center' : 'flex-1'
          )}
        >
          {title}
        </div>
        <div
          data-tauri-drag-region
          style={{ width: trailingWidth }}
          className={cn(
            'flex min-w-max items-center justify-end gap-0.5 pl-1',
            titlePlacement === 'window' ? 'flex-1 basis-0' : 'shrink-0'
          )}
        >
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
          {canvasQuiet ? null : (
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
          <SceneQuiet.Provider value={setCanvasQuiet}>{children}</SceneQuiet.Provider>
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

/**
 * Shows or hides the detail column, at the window bar's end. While a background task runs it
 * carries the ring and the count, as the Session popover's trigger does in today's shell, so the
 * state shows while the column is hidden. While the side panel has the column's place, the
 * Session popover's own trigger stands here instead.
 */
export function DetailToggle({
  open,
  onOpenChange,
  running = 0
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  /** The Session's background tasks that have not ended. */
  running?: number
}) {
  const action = open ? 'Hide session details' : 'Show session details'
  return (
    <IconButton
      label={running ? `${action}, ${tasksLabel(running)}` : action}
      tooltip={action}
      aria-pressed={open}
      onClick={() => onOpenChange(!open)}
      className={cn('text-muted-foreground', running && 'w-auto gap-1.5 px-2 tabular-nums')}
    >
      {running ? (
        <>
          <BackgroundTaskMark />
          <span aria-hidden="true">{running}</span>
        </>
      ) : (
        <InfoIcon />
      )}
    </IconButton>
  )
}
