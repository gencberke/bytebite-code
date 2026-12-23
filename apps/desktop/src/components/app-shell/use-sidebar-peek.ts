import { useLayoutEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react'

function editingOrUsingMenu(panel: HTMLElement) {
  return panel.querySelector('[data-state=open], input:focus')
}

/** Peeking never changes the saved window layout. Keep a dragged row connected until release. */
export function useSidebarPeek(enabled: boolean, defaultOpen = false) {
  const [state, setState] = useState<'closed' | 'open' | 'withdrawn'>(defaultOpen ? 'open' : 'closed')
  const panel = useRef<HTMLElement>(null)
  const open = enabled && state !== 'closed'
  useLayoutEffect(() => {
    const close = () => setState('closed')
    if (!enabled) close()
    if (!open) return
    const key = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented || event.isComposing) return
      if (panel.current?.closest('[data-dragging-tab]') || (panel.current && editingOrUsingMenu(panel.current))) return
      if (document.querySelector('[role="dialog"], [role="menu"], [data-slot="popover-content"]')) return
      // A hover leaves focus on the Composer. Do not cancel its edit or stop its Turn.
      event.preventDefault()
      event.stopPropagation()
      close()
    }
    const release = () => {
      if (state === 'withdrawn') close()
    }
    // A portalled menu can close with the pointer already outside the sidebar.
    const move = (event: PointerEvent) => {
      const element = panel.current
      if (!element || event.buttons || !(event.target instanceof Element) || element.contains(event.target)) return
      if (!event.target.closest('[data-radix-popper-content-wrapper]') && !editingOrUsingMenu(element)) close()
    }
    window.addEventListener('blur', close)
    window.addEventListener('keydown', key, true)
    window.addEventListener('pointerup', release)
    window.addEventListener('pointermove', move)
    window.addEventListener('pointercancel', close)
    return () => {
      window.removeEventListener('blur', close)
      window.removeEventListener('keydown', key, true)
      window.removeEventListener('pointerup', release)
      window.removeEventListener('pointermove', move)
      window.removeEventListener('pointercancel', close)
    }
  }, [enabled, open, state])

  return {
    panel,
    open,
    withdrawn: open && state === 'withdrawn',
    enter(event: ReactPointerEvent) {
      if (event.pointerType !== 'touch' && !event.buttons && !event.currentTarget.closest('[data-dragging-tab]'))
        setState('open')
    },
    leave(event: ReactPointerEvent<HTMLElement>) {
      if (editingOrUsingMenu(event.currentTarget)) return
      setState(event.buttons ? 'withdrawn' : 'closed')
    }
  }
}
