import { useEffect, useRef } from 'react'
import { matchesShortcut, type ShortcutId } from './shortcuts'

/**
 * Calls the handler of the first shortcut a key press matches. The screen that owns the
 * actions decides which shortcuts it handles; a key another element already handled is left alone.
 */
export function useShortcuts(handlers: Partial<Record<ShortcutId, () => void>>, enabled = true) {
  const current = useRef(handlers)
  current.current = handlers

  useEffect(() => {
    if (!enabled) return
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing) return
      // Host confirmations and local dialogs can open independently of the screen's own state.
      if (event.target instanceof HTMLElement && event.target.closest('[data-slot="dialog-content"]')) return
      for (const [id, handler] of Object.entries(current.current) as [ShortcutId, (() => void) | undefined][]) {
        if (handler && matchesShortcut(event, id)) {
          if (
            document.querySelector(
              '[data-slot="dropdown-menu-content"], [data-slot="popover-content"], [data-slot="context-menu-content"], [role="menu"]'
            )
          )
            return
          event.preventDefault()
          handler()
          return
        }
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [enabled])
}
