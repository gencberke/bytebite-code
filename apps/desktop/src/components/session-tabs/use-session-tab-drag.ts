import { useLayoutEffect, useRef, useState } from 'react'

import { sessionReferenceDrop } from '@/components/composer/session-reference'
import { paneRects, placeInLayout, type Direction, type Layout, type Placement } from './session-layout'

type PlaceTab = (id: string, drop: Placement, fromSidebar: boolean) => void

/** Nearest normalized edge, so a wide or tall pane still offers all four halves. */
function direction(box: DOMRect, e: PointerEvent): Direction {
  const x = (e.clientX - box.left) / box.width
  const y = (e.clientY - box.top) / box.height
  if (Math.min(x, 1 - x) < Math.min(y, 1 - y)) return x < 0.5 ? 'left' : 'right'
  return y < 0.5 ? 'top' : 'bottom'
}

/** Keep the gesture inside the window. Native file drops belong to the desktop host. */
export function useSessionTabDrag(single: string, layout: Layout, place?: PlaceTab) {
  const [shell, setShell] = useState<HTMLDivElement | null>(null)
  const latest = useRef({ single, layout, place })
  useLayoutEffect(() => {
    latest.current = { single, layout, place }
  })
  useLayoutEffect(() => {
    if (!shell) return
    let cancel: (() => void) | undefined
    const start = (event: PointerEvent) => {
      if (
        !latest.current.place ||
        event.button !== 0 ||
        event.ctrlKey ||
        !event.isPrimary ||
        event.pointerType === 'touch'
      )
        return
      if (!(event.target instanceof Element)) return
      const tab = event.target.closest<HTMLElement>('[data-tab-handle]')
      const row = event.target.closest<HTMLElement>('[data-session-row-id]')
      const source = tab ?? row
      const id = tab?.dataset.tabHandle ?? row?.dataset.sessionRowId
      if (
        !source ||
        !id ||
        (tab ? !shell.contains(tab) : event.target.closest('button,input,textarea,a,[contenteditable]'))
      )
        return
      cancel?.()
      const controller = new AbortController()
      const options = { signal: controller.signal, capture: true }
      let active = false
      let cancelled = false
      let marker: HTMLElement | undefined
      const clear = () => {
        marker?.removeAttribute('data-insert')
        marker?.removeAttribute('data-split-preview')
        marker?.removeAttribute('data-reference-drop')
        marker?.style.removeProperty('--split-inset')
        marker = undefined
      }
      const target = (e: PointerEvent): Placement | { insert: () => void } | undefined => {
        clear()
        const hit = document.elementFromPoint(e.clientX, e.clientY)
        if (!hit || !shell.contains(hit) || !latest.current.place) return
        const group = hit.closest<HTMLElement>('[data-session-pane]')
        const pane = group?.dataset.sessionPane ?? latest.current.single
        const strip = hit.closest<HTMLElement>('[data-tab-strip]')
        const nav = strip?.querySelector('nav')
        if (!nav) {
          const composer = hit.closest<HTMLElement>('[data-slot="composer"]')
          if (composer) {
            if (tab) return
            const insert = sessionReferenceDrop(composer, id)
            if (!insert) return
            marker = composer
            marker.setAttribute('data-reference-drop', '')
            return { insert }
          }
          const area =
            hit.closest<HTMLElement>('[data-slot="session-conversation"]') ??
            (!group && !shell.querySelector('[data-session-pane]')
              ? hit.closest<HTMLElement>('[data-slot="app-panel"] main')
              : null)
          if (!area || !shell.querySelector('[data-tab-strip]')) return
          const drop = { pane, direction: direction(area.getBoundingClientRect(), e) }
          // The source pane can disappear, or two can already be open. Preview where the Session lands.
          const proposed = placeInLayout(latest.current.layout, id, drop, 'preview', !tab)
          if (proposed === latest.current.layout) return
          const landing = paneRects(proposed).find((p) => p.tabs.ids.includes(id))
          if (!landing) return
          const { key, rect } = landing
          marker = group?.closest<HTMLElement>('[data-slot="pane-layout"]') ?? area
          const { top, left, width, height } = rect
          marker.style.setProperty('--split-inset', `${top}% ${100 - left - width}% ${100 - top - height}% ${left}%`)
          marker.setAttribute('data-split-preview', key === 'preview' ? drop.direction : 'pane')
          return drop
        }
        const box = nav.getBoundingClientRect()
        if (e.clientX < box.left + 20) nav.scrollLeft -= 16
        if (e.clientX > box.right - 20) nav.scrollLeft += 16
        const tabs = [...nav.querySelectorAll<HTMLElement>('[data-tab-id]')].filter((t) => t.dataset.tabId !== id)
        const before = tabs.find((t) => {
          const rect = t.getBoundingClientRect()
          return e.clientX < rect.left + rect.width / 2
        })
        marker = before ?? tabs.at(-1)
        marker?.setAttribute('data-insert', before ? 'before' : 'after')
        return { pane, before: before?.dataset.tabId }
      }
      const finish = () => {
        controller.abort()
        cancel = undefined
        clear()
        if (!active) return
        shell.removeAttribute('data-dragging-tab')
        source.removeAttribute('data-tab-dragging')
        // WebKit may synthesize a click on the captured row after pointerup.
        const block = (e: MouseEvent) => {
          if (e.detail && e.target instanceof Node && source.contains(e.target)) {
            e.preventDefault()
            e.stopPropagation()
          }
        }
        window.addEventListener('click', block, true)
        setTimeout(() => window.removeEventListener('click', block, true), 0)
      }
      cancel = finish
      window.addEventListener(
        'pointermove',
        (e) => {
          if (e.pointerId !== event.pointerId || cancelled) return
          if (!e.buttons) return finish()
          if (!active) {
            if (Math.hypot(e.clientX - event.clientX, e.clientY - event.clientY) < 5) return
            if (tab && !source.isConnected) return finish()
            shell.setAttribute('data-dragging-tab', '')
            source.setAttribute('data-tab-dragging', '')
            active = true
          }
          target(e)
        },
        options
      )
      window.addEventListener(
        'pointerup',
        (e) => {
          if (e.pointerId !== event.pointerId) return
          const drop = active && !cancelled && (!tab || source.isConnected) && target(e)
          finish()
          if (!drop) return
          if ('insert' in drop) drop.insert()
          else latest.current.place?.(id, drop, !tab)
        },
        options
      )
      window.addEventListener(
        'pointercancel',
        (e) => {
          if (e.pointerId === event.pointerId) finish()
        },
        options
      )
      window.addEventListener(
        'keydown',
        (e) => {
          if (e.key !== 'Escape' || !active) return
          e.preventDefault()
          e.stopPropagation()
          // Keep listening until release so a click generated after Escape cannot select the source.
          cancelled = true
          clear()
          source.removeAttribute('data-tab-dragging')
          shell.removeAttribute('data-dragging-tab')
        },
        options
      )
      window.addEventListener('blur', finish, { signal: controller.signal })
    }
    shell.addEventListener('pointerdown', start)
    return () => {
      cancel?.()
      shell.removeEventListener('pointerdown', start)
    }
  }, [shell])
  return setShell
}
