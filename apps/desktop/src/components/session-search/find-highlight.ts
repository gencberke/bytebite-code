import { createContext, useLayoutEffect, useRef } from 'react'
import type { FindMatch, FindNavigation } from '@/lib/find-navigation'
import { findRange } from './find-range'

export const FindSelection = createContext<FindMatch | undefined>(undefined)

/** The selected Item may still be paging in, unfolding, or streaming Markdown. Only
 * center it on explicit navigation. Later layout changes must not fight scrolling. */
export function useFindHighlight(
  scroller: { current: HTMLElement | null },
  match: FindMatch | undefined,
  navigation: FindNavigation | undefined,
  reveal: (range: Range) => void
) {
  const latestNavigation = useRef(navigation)
  const latestReveal = useRef(reveal)
  const finishedNavigation = useRef<FindNavigation>(undefined)
  const repaint = useRef<(() => void) | undefined>(undefined)

  // Keep navigation completion from tearing down the active highlight for a frame.
  useLayoutEffect(() => {
    latestNavigation.current = navigation
    latestReveal.current = reveal
    if (navigation) repaint.current?.()
  }, [navigation, reveal])

  useLayoutEffect(() => {
    const root = scroller.current
    if (!root || !match) return
    const itemSelector = `[data-turn-id="${CSS.escape(match.turnId)}"] [data-item-id="${CSS.escape(match.itemId)}"]`
    let frame: number | undefined
    let hiddenPaint: ReturnType<typeof setTimeout> | undefined
    let rendered: HTMLElement | null | undefined
    let stopped = false
    function paint() {
      frame = undefined
      hiddenPaint = undefined
      const item = root?.querySelector<HTMLElement>(itemSelector)
      const markdown = item?.querySelector<HTMLElement>('[data-slot="chat-markdown"]')
      rendered = markdown
      const range = markdown && findRange(markdown, match!.query, match!.occurrence)
      if (!range) {
        CSS.highlights?.delete('session-match')
      } else if (CSS.highlights) {
        CSS.highlights.set('session-match', new Highlight(range))
      }
      const currentNavigation = latestNavigation.current
      if (!currentNavigation || finishedNavigation.current === currentNavigation) return
      const body = item?.querySelector<HTMLElement>('[data-find-body]')
      const failed = body?.dataset.findBody === 'failed'
      // The history can still hold a previous revision, or the reply can be
      // pacing its current text. Neither is evidence that this occurrence is absent.
      const currentBody =
        body?.dataset.findBody === 'ready' &&
        (body.dataset.findRevision === currentNavigation.textRevision ||
          Number(body.dataset.findSequence) > currentNavigation.sequence)
      const settled = currentBody && !item?.querySelector('[data-reply-pacing]')
      if (failed || (!range && settled)) {
        finishedNavigation.current = currentNavigation
        currentNavigation.finish(failed ? 'error' : false)
      } else if (currentBody && range?.getClientRects().length) {
        finishedNavigation.current = currentNavigation
        if (currentNavigation.finish(true) !== false) latestReveal.current(range)
      }
    }
    function waitingForNavigation() {
      const current = latestNavigation.current
      return !!current && finishedNavigation.current !== current
    }
    function schedule() {
      if (stopped || frame !== undefined || hiddenPaint !== undefined) return
      if (document.hidden) {
        // WebKit suspends animation frames for an occluded window. An explicit
        // jump still repaints when its content arrives; settled text waits.
        if (waitingForNavigation()) hiddenPaint = setTimeout(paint, 0)
      } else frame = requestAnimationFrame(paint)
    }
    function visibilityChanged() {
      if (frame !== undefined) cancelAnimationFrame(frame)
      frame = undefined
      if (hiddenPaint !== undefined) clearTimeout(hiddenPaint)
      hiddenPaint = undefined
      schedule()
    }
    const observer = new MutationObserver((changes) => {
      if (document.hidden && !waitingForNavigation()) return
      // Most mutations during a live Turn are unrelated to a settled search hit.
      if (
        changes.some(
          (change) =>
            (rendered && (!rendered.isConnected || rendered.contains(change.target))) ||
            (change.target instanceof Element ? change.target : change.target.parentElement)?.closest(itemSelector) ||
            [...change.addedNodes].some(
              (node) => node instanceof Element && (node.matches(itemSelector) || node.querySelector(itemSelector))
            )
        )
      )
        schedule()
    })
    observer.observe(root, {
      childList: true,
      subtree: true,
      characterData: true,
      attributes: true,
      attributeFilter: ['data-find-body', 'data-find-revision', 'data-find-sequence', 'data-reply-pacing']
    })
    document.addEventListener('visibilitychange', visibilityChanged)
    repaint.current = schedule
    schedule()
    return () => {
      stopped = true
      if (repaint.current === schedule) repaint.current = undefined
      document.removeEventListener('visibilitychange', visibilityChanged)
      observer.disconnect()
      clearTimeout(hiddenPaint)
      if (frame !== undefined) cancelAnimationFrame(frame)
      CSS.highlights?.delete('session-match')
    }
  }, [scroller, match])
}
