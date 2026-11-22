const LONG_REPLY_PARAGRAPHS = 128

function plainParagraph(element: Element): element is HTMLElement {
  // Fade runs change only opacity. Links and other inline elements lay out normally.
  return (
    element instanceof HTMLElement &&
    element.tagName === 'P' &&
    (!element.childElementCount || [...element.children].every((child) => child.matches('span[data-word]')))
  )
}

function typography(element: HTMLElement) {
  const { fontFamily, fontSize, lineHeight, letterSpacing } = getComputedStyle(element)
  return [fontFamily, fontSize, lineHeight, letterSpacing].join('\n')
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
  const root = markdown.ownerDocument.documentElement
  const rootStyle = root.getAttribute('style')
  const rootFont = root.dataset.font
  const originalTypography = typography(markdown)
  const paragraphs: { element: HTMLElement; text: string | null; height: number }[] = []
  for (const element of markdown.children) {
    if (!plainParagraph(element)) continue
    const height = element.getBoundingClientRect().height
    if (height) paragraphs.push({ element, text: element.textContent, height })
  }

  return () => {
    if (
      (rootStyle !== root.getAttribute('style') || rootFont !== root.dataset.font) &&
      typography(markdown) !== originalTypography
    )
      return
    const contained: HTMLElement[] = []
    for (const { element, text, height } of paragraphs) {
      // Terminal content may have replaced the last paragraph in this commit.
      if (element.parentNode !== markdown || element.textContent !== text || !plainParagraph(element)) continue
      element.style.containIntrinsicBlockSize = `auto ${height}px`
      element.style.contentVisibility = 'auto'
      contained.push(element)
    }
    if (!contained.length) return
    const stop = () => {
      size.disconnect()
      appearance.disconnect()
    }
    const restore = () => {
      stop()
      for (const element of contained) {
        element.style.removeProperty('contain-intrinsic-block-size')
        element.style.removeProperty('content-visibility')
      }
    }
    const size = new ResizeObserver(([entry]) => {
      if (entry && Math.abs(entry.contentRect.width - width) >= 0.5) restore()
    })
    const appearance = new MutationObserver(() => {
      if (typography(markdown) !== originalTypography) restore()
    })
    size.observe(markdown)
    appearance.observe(root, { attributeFilter: ['style', 'data-font'] })
    return stop
  }
}
