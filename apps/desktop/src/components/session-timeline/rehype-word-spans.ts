import type { Element, ElementContent, Root, RootContent } from 'hast'

const skipped = new Set(['code', 'pre'])

function wrapWords(value: string): ElementContent[] {
  return value
    .split(/(\s+)/)
    .filter((part) => part.length > 0)
    .map((part): ElementContent =>
      /^\s+$/.test(part)
        ? { type: 'text', value: part }
        : { type: 'element', tagName: 'span', properties: { dataWord: '' }, children: [{ type: 'text', value: part }] }
    )
}

function visit(node: Root | Element) {
  const children: (RootContent | ElementContent)[] = []
  for (const child of node.children) {
    if (child.type === 'text') {
      children.push(...wrapWords(child.value))
    } else {
      if (child.type === 'element' && !skipped.has(child.tagName)) visit(child)
      children.push(child)
    }
  }
  node.children = children as typeof node.children
}

/**
 * Wraps each word outside code in `<span data-word>`, so words that arrive while a reply
 * streams can fade in on their own. Spans already on screen keep their place and do not replay.
 */
export function rehypeWordSpans() {
  return (tree: Root) => visit(tree)
}
