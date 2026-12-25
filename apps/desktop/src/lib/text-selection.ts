import { matchesShortcut } from './shortcuts'

/** WebKit can start a selection over another pane before the drag threshold is crossed. */
export function guardDragSelection(signal: AbortSignal) {
  window.addEventListener('selectstart', (event) => event.preventDefault(), { capture: true, signal })
}

// Prefer the innermost reading surface. A Session can have unloaded history on both sides.
const readingSurface = 'pre, [data-slot="chat-markdown"], [data-slot="file-lines"], [data-slot="diff-lines"]'

/** A selection in non-editable content normally sends keys to the document body. */
export function selectReadingText(event: KeyboardEvent, shell: HTMLElement) {
  if (event.defaultPrevented || event.isComposing || !matchesShortcut(event, 'select-reading-text')) return
  const target = event.target
  if (
    !(target instanceof HTMLElement) ||
    target.isContentEditable ||
    target.closest('input, textarea, select, [role="textbox"]')
  )
    return
  const selection = shell.ownerDocument.getSelection()
  const node = selection?.anchorNode
  if (!selection || !node) return
  const anchor = node instanceof Element ? node : node.parentElement
  // Pierre renders code and line numbers as siblings inside a shadow root.
  // Some WebViews report the boundary just outside that root instead of a text node.
  const root = node.getRootNode()
  const host = root instanceof ShadowRoot ? root.host : node.childNodes[selection.anchorOffset]
  const code = host instanceof Element && host.matches('diffs-container') ? host : null
  const surface = code ? code.shadowRoot?.querySelector('[data-content]') : anchor?.closest(readingSurface)
  const owner = code ?? surface
  if (!surface || !owner || !shell.contains(owner) || owner.closest('[inert], [aria-hidden="true"]')) return
  // A control, editor or overlay elsewhere can still have a stale document selection behind it.
  if (target !== shell.ownerDocument.body && !target.contains(owner) && !owner.contains(target)) return
  event.preventDefault()
  // Ending after a final paragraph makes WebKit append a newline that isn't in the message.
  const last = surface.lastElementChild
  const end = last?.matches('p') && last === surface.lastChild ? last : surface
  selection.setBaseAndExtent(surface, 0, end, end.childNodes.length)
}
