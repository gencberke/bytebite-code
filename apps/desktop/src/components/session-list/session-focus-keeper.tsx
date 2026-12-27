import { useLayoutEffect, useRef, type FocusEvent, type ReactNode } from 'react'

export const sidebarRowId = (sessionId: string, otherComputer?: string) =>
  otherComputer ? `${otherComputer}/${sessionId}` : sessionId

const sessionSelector = '[data-session-row-id]'

/** The Session ID of a focused row or card surface, the first button inside its `data-session-row-id`. */
function focusedSession(target: EventTarget | null) {
  if (!(target instanceof HTMLElement)) return undefined
  const holder = target.closest<HTMLElement>(sessionSelector)
  return holder?.querySelector('[role="button"]') === target ? holder.dataset.sessionRowId : undefined
}

/**
 * Keeps keyboard focus on a Session whose row or card moved to another section. A move mounts the
 * card again in its new section, which drops focus to the page; the card's new place takes it back.
 * Focus the user moved away on purpose, elsewhere or to nothing, is left where it went.
 */
export function SessionFocusKeeper({ children }: { children: ReactNode }) {
  const container = useRef<HTMLDivElement>(null)
  const focused = useRef<string | undefined>(undefined)
  useLayoutEffect(() => {
    const id = focused.current
    const active = document.activeElement
    if (!id || (active && active !== document.body)) return
    const holder = [...(container.current?.querySelectorAll<HTMLElement>(sessionSelector) ?? [])].find(
      (node) => node.dataset.sessionRowId === id
    )
    holder?.querySelector<HTMLElement>('[role="button"]')?.focus({ preventScroll: true })
  })
  const onFocus = (event: FocusEvent) => {
    focused.current = focusedSession(event.target)
  }
  const onBlur = (event: FocusEvent) => {
    if (event.relatedTarget) {
      if (!container.current?.contains(event.relatedTarget as Node)) focused.current = undefined
      return
    }
    // Focus to nothing: a click on the page leaves the card in place, a move takes it out.
    const left = event.target
    queueMicrotask(() => {
      if (left.isConnected && focused.current === focusedSession(left)) focused.current = undefined
    })
  }
  return (
    <div ref={container} className="contents" onFocus={onFocus} onBlur={onBlur}>
      {children}
    </div>
  )
}

const sessionHolder = (id: string) =>
  [...document.querySelectorAll<HTMLElement>(sessionSelector)].find((holder) => holder.dataset.sessionRowId === id)

const sessionButton = (id: string) => sessionHolder(id)?.querySelector<HTMLElement>('[role="button"]')

const sessionMenuButton = (id: string) => sessionHolder(id)?.querySelector<HTMLElement>('[aria-haspopup="menu"]')

/**
 * Before a Session's row or card may leave the sidebar, such as on archive: the returned call, made
 * once it has gone, gives focus that fell to the page to the row that took its place, else the one
 * before it. Focus that went elsewhere stays there.
 */
export function rememberSessionNeighbors(id: string) {
  const holders = [...document.querySelectorAll<HTMLElement>(sessionSelector)]
  const index = holders.findIndex((holder) => holder.dataset.sessionRowId === id)
  const neighbors =
    index < 0
      ? []
      : [holders[index + 1], holders[index - 1]].flatMap((holder) =>
          holder?.dataset.sessionRowId && holder.dataset.sessionRowId !== id ? [holder.dataset.sessionRowId] : []
        )
  // The receipt may arrive before the membership event removes the row: wait a few frames for it.
  const settle = (frames: number) =>
    requestAnimationFrame(() => {
      if (sessionButton(id)) {
        if (frames > 0) settle(frames - 1)
        return
      }
      const active = document.activeElement
      if (active && active !== document.body && active.isConnected) return
      for (const neighbor of neighbors) {
        const button = sessionButton(neighbor)
        if (button) return button.focus({ preventScroll: true })
      }
    })
  return () => settle(30)
}

/**
 * Before a Session menu's action opens a dialog: the returned call gives focus back to the control
 * that opened the menu, else the Session's own row. The menu may still be closing when the dialog
 * opens, so the dialog cannot learn this from the focus it found.
 */
export function rememberMenuOpener(id: string) {
  const opener = document.querySelector<HTMLElement>('[aria-haspopup="menu"][aria-expanded="true"]')
  // The row's on-demand menu swaps its trigger back to a plain button once it closes.
  const fromRow = opener ? opener.closest<HTMLElement>(sessionSelector)?.dataset.sessionRowId === id : false
  return () => {
    const target = opener?.isConnected
      ? opener
      : fromRow
        ? (sessionMenuButton(id) ?? sessionButton(id))
        : sessionButton(id)
    target?.focus({ preventScroll: true })
  }
}
