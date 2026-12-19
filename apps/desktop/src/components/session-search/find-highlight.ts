import { createContext, useLayoutEffect } from 'react'
import { findRange } from './find-range'

export type FindMatch = { turnId: string; itemId: string; query: string; occurrence: number }
export type FindNavigation = FindMatch & { finish(found?: boolean): void }
export const FindSelection = createContext<FindMatch | undefined>(undefined)

/** The selected Item may still be paging in, unfolding, or streaming Markdown. Only
 * center it on explicit navigation. Later layout changes must not fight scrolling. */
export function useFindHighlight(
  scroller: { current: HTMLElement | null },
  match: FindMatch | undefined,
  navigation: FindNavigation | undefined,
  reveal: (range: Range) => void
) {
  useLayoutEffect(() => {
    const root = scroller.current
    if (!root || !match) return
    const selector = `[data-turn-id="${CSS.escape(match.turnId)}"] [data-item-id="${CSS.escape(match.itemId)}"] [data-slot="chat-markdown"]`
    let frame: number | undefined
    let hiddenPaint: ReturnType<typeof setTimeout> | undefined
    let visible = false
    let rendered: HTMLElement | null | undefined
    let stopped = false
    function paint() {
      frame = undefined
      hiddenPaint = undefined
      const markdown = root?.querySelector<HTMLElement>(selector)
      rendered = markdown
      const range = markdown && findRange(markdown, match!.query, match!.occurrence)
      if (!range) {
        CSS.highlights?.delete('session-match')
        return
      }
      if (CSS.highlights) CSS.highlights.set('session-match', new Highlight(range))
      if (navigation && !visible && range.getClientRects().length) {
        visible = true
        reveal(range)
        navigation.finish(true)
      }
    }
    function schedule() {
      if (stopped || frame !== undefined || hiddenPaint !== undefined) return
      // WebKit suspends animation frames for an occluded window. An explicit
      // jump must still resolve before the missing-target deadline.
      if (document.hidden) hiddenPaint = setTimeout(paint, 0)
      else frame = requestAnimationFrame(paint)
    }
    function visibilityChanged() {
      if (frame !== undefined) cancelAnimationFrame(frame)
      frame = undefined
      schedule()
    }
    const observer = new MutationObserver((changes) => {
      // Most mutations during a live Turn are unrelated to a settled search hit.
      if (
        changes.some(
          (change) =>
            !rendered?.isConnected ||
            rendered.contains(change.target) ||
            change.target.parentElement?.closest('[data-item-id]')?.getAttribute('data-item-id') === match.itemId
        )
      )
        schedule()
    })
    observer.observe(root, { childList: true, subtree: true, characterData: true })
    document.addEventListener('visibilitychange', visibilityChanged)
    schedule()
    const timeout = navigation
      ? setTimeout(() => {
          if (!visible) navigation.finish()
        }, 5000)
      : undefined
    return () => {
      stopped = true
      document.removeEventListener('visibilitychange', visibilityChanged)
      observer.disconnect()
      clearTimeout(timeout)
      clearTimeout(hiddenPaint)
      if (frame !== undefined) cancelAnimationFrame(frame)
      CSS.highlights?.delete('session-match')
    }
  }, [scroller, match, navigation, reveal])
}
