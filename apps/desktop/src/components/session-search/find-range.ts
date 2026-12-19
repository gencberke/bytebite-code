/** Map a non-overlapping occurrence to rendered text without changing React-owned markup.
 * Inline formatting can split a hit. A block boundary cannot be part of a hit. */
export function findRange(markdown: HTMLElement, query: string, occurrence: number) {
  if (!query.trim()) return
  const pattern = query
    .replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
    .replace(/['‘’]/g, "['‘’]")
    .replace(/ +/g, '[^\\S\\r\\n]+')
  const search = new RegExp(pattern, 'giu')
  const document = markdown.ownerDocument
  const filter = document.defaultView!.NodeFilter
  const walker = document.createTreeWalker(markdown, filter.SHOW_ELEMENT | filter.SHOW_TEXT)
  let owner: Element | null = null
  let text = ''
  let nodes: { node: Text; start: number }[] = []
  function match() {
    search.lastIndex = 0
    for (let hit = search.exec(text); hit; hit = search.exec(text)) {
      if (occurrence-- > 0) continue
      const first = nodes.findLast((part) => part.start <= hit.index)!
      const last = nodes.findLast((part) => part.start < search.lastIndex)!
      const range = document.createRange()
      range.setStart(first.node, hit.index - first.start)
      range.setEnd(last.node, search.lastIndex - last.start)
      return range
    }
  }
  for (let child = walker.nextNode(); child; child = walker.nextNode()) {
    if (child.nodeType === 1) {
      if ((child as Element).matches('br,hr,[data-slot="chat-image"],[data-slot="chat-image-fallback"]')) owner = null
      continue
    }
    const node = child as Text
    const parent = node.parentElement
    if (
      !parent ||
      !node.length ||
      parent.closest('button:not([data-slot="chat-file-link"]),[aria-hidden="true"],[data-slot="chat-image-fallback"]')
    )
      continue
    if (parent.closest('[data-slot="chat-code-block"]') && !parent.closest('pre')) continue
    const block = parent.closest('p,pre,li,h1,h2,h3,h4,h5,h6,td,th,blockquote') ?? markdown
    if (block !== owner) {
      const range = match()
      if (range) return range
      owner = block
      text = ''
      nodes = []
    }
    nodes.push({ node, start: text.length })
    // Soft breaks in prose render as spaces. Code line endings stay hard
    // boundaries. One-for-one replacement preserves DOM range offsets.
    text += block.tagName === 'PRE' ? node.data : node.data.replace(/[\r\n]/g, ' ')
  }
  return match()
}
