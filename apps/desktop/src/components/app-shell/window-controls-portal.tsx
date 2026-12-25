import { useSyncExternalStore, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
// Radix portals dialogs to the body, traps focus inside the last one and hides
// its siblings from screen readers. Keep the caption inside that same scope.
function topDialog() {
  const modal = document.querySelector('dialog:modal')
  const dialogs = (modal ?? document.body).querySelectorAll<HTMLElement>(':scope > [data-slot="dialog-content"]')
  return dialogs.item(dialogs.length - 1) ?? modal
}

function followDialogs(changed: () => void) {
  const observer = new MutationObserver(changed)
  // Expanded page previews are native dialogs already mounted in the timeline.
  function watch() {
    observer.disconnect()
    const modal = document.querySelector('dialog:modal')
    observer.observe(modal ?? document.body, { childList: true })
    changed()
  }
  watch()
  document.addEventListener('toggle', watch, true)
  return () => {
    observer.disconnect()
    document.removeEventListener('toggle', watch, true)
  }
}

function showCaption(node: HTMLDivElement | null) {
  // A manual popover escapes the dialog's transform and clipping without
  // changing its focus scope or adding another dismissible layer.
  node?.showPopover()
}

export function WindowControlsPortal({ children }: { children: ReactNode }) {
  const dialog = useSyncExternalStore(followDialogs, topDialog)
  return dialog
    ? createPortal(
        <div
          ref={showCaption}
          popover="manual"
          className="m-0 border-0 bg-transparent p-0"
          onPointerDown={(event) => event.stopPropagation()}
        >
          {children}
        </div>,
        dialog
      )
    : children
}
