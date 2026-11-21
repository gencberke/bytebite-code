const LONG_REPLY_PARAGRAPHS = 128

function plainParagraph(element: Element): element is HTMLElement {
  // Fade runs change only opacity. Links and other inline elements lay out normally.
  return (
    element instanceof HTMLElement &&
    element.tagName === 'P' &&
    (!element.childElementCount || [...element.children].every((child) => child.matches('span[data-word]')))
  )
}

/** Preserve measured line layout for plain paragraphs when WebKit rebuilds a moved reply. */
export function captureReplyParagraphLayout(host: HTMLElement) {
  const markdown = host.querySelector<HTMLElement>('[data-slot="chat-markdown"]')
  if (
    !markdown ||
    markdown.childElementCount < LONG_REPLY_PARAGRAPHS ||
    !globalThis.CSS?.supports('content-visibility', 'auto') ||
    typeof ResizeObserver !== 'function'
  )
    return

  const width = markdown.getBoundingClientRect().width
  if (!width) return
  const paragraphs: { element: HTMLElement; text: string | null; height: number }[] = []
  for (const element of markdown.children) {
    if (!plainParagraph(element)) continue
    const height = element.getBoundingClientRect().height
    if (height) paragraphs.push({ element, text: element.textContent, height })
  }

  return () => {
    const contained: HTMLElement[] = []
    for (const { element, text, height } of paragraphs) {
      // Terminal content may have replaced the last paragraph in this commit.
      if (element.parentNode !== markdown || element.textContent !== text || !plainParagraph(element)) continue
      element.style.containIntrinsicBlockSize = `auto ${height}px`
      element.style.contentVisibility = 'auto'
      contained.push(element)
    }
    if (!contained.length) return
    const observer = new ResizeObserver(([entry]) => {
      if (!entry || Math.abs(entry.contentRect.width - width) < 0.5) return
      observer.disconnect()
      for (const element of contained) {
        element.style.removeProperty('contain-intrinsic-block-size')
        element.style.removeProperty('content-visibility')
      }
    })
    observer.observe(markdown)
    return () => observer.disconnect()
  }
}
