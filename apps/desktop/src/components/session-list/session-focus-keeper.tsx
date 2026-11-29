import { useLayoutEffect, useRef, type FocusEvent, type ReactNode } from 'react'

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
