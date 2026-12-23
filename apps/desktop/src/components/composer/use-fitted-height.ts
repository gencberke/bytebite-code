import { useLayoutEffect, type RefObject } from 'react'

// An empty draft keeps one line: WebKit counts a wrapping placeholder in the scroll height.
function fitHeight(element: HTMLTextAreaElement) {
  element.style.height = 'auto'
  if (element.value) element.style.height = `${element.scrollHeight}px`
}

/**
 * Grow a text box with its text; a max height on the element makes it scroll from there. Measured
 * in JS because `field-sizing: content` is not available in every WebKit that Tauri may use.
 */
export function useFittedHeight(textarea: RefObject<HTMLTextAreaElement | null>, text: string) {
  useLayoutEffect(() => {
    if (textarea.current) fitHeight(textarea.current)
  }, [textarea, text])

  // A panel can change wrapping without changing the text.
  useLayoutEffect(() => {
    const element = textarea.current
    if (!element || typeof ResizeObserver === 'undefined') return
    let width = element.clientWidth
    const observer = new ResizeObserver(() => {
      if (width === element.clientWidth) return
      width = element.clientWidth
      fitHeight(element)
    })
    observer.observe(element)
    return () => observer.disconnect()
  }, [textarea])
}
