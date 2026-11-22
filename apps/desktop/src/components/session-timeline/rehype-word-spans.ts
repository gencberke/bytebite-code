import type { Element, ElementContent, Root, RootContent, Text } from 'hast'

const skipped = new Set(['code', 'pre'])

/**
 * Where each run of newly arrived text starts, as offsets into the Markdown source. Text before
 * the first start has finished fading and stays plain; each later run gets its own spans.
 */
export type ArrivedRuns = { starts: readonly number[] }

const fadingSpan = (value: string): ElementContent => ({
  type: 'element',
  tagName: 'span',
  properties: { dataWord: '' },
  children: [{ type: 'text', value }]
})

function firstRunAfter(starts: readonly number[], offset: number) {
  let low = 0
  let high = starts.length
  while (low < high) {
    const middle = Math.floor((low + high) / 2)
    if (starts[middle]! <= offset) low = middle + 1
    else high = middle
  }
  return low
}

/** Splits a text node where runs start; whitespace-only parts stay plain text. */
function wrapRuns(node: Text, starts: readonly number[]): ElementContent[] {
  const start = node.position?.start.offset
  const end = node.position?.end.offset
  const value = node.value
  // Escapes and entities make source and text lengths differ: such a node fades as one part.
  const exact = start !== undefined && end !== undefined && end - start === value.length
  if (end !== undefined && end <= starts[0]!) return [node]
  const parts: { value: string; from: number }[] = []
  if (exact) {
    let from = 0
    for (let index = firstRunAfter(starts, start); index < starts.length; index++) {
      const cut = starts[index]!
      if (cut >= end) break
      parts.push({ value: value.slice(from, cut - start), from: start + from })
      from = cut - start
    }
    parts.push({ value: value.slice(from), from: start + from })
  } else parts.push({ value, from: start ?? Number.MAX_SAFE_INTEGER })
  return parts
    .filter((part) => part.value.length > 0)
    .map((part): ElementContent =>
      part.from < starts[0]! || /^\s+$/.test(part.value) ? { type: 'text', value: part.value } : fadingSpan(part.value)
    )
}

function visit(node: Root | Element, starts: readonly number[]) {
  const children: (RootContent | ElementContent)[] = []
  for (const child of node.children) {
    if (child.type === 'text') {
      children.push(...wrapRuns(child, starts))
    } else {
      if (child.type === 'element' && !skipped.has(child.tagName)) visit(child, starts)
      children.push(child)
    }
  }
  node.children = children as typeof node.children
}

/**
 * Wraps each run of streamed text that arrived together, outside code, in `<span data-word>`,
 * so it fades in on its own. Text that arrived in one update starts fading at the same moment,
 * so one span per run looks the same as one per word while animating far fewer elements.
 * Spans already on screen keep their place and do not replay.
 */
export function rehypeWordSpans(runs: ArrivedRuns, offset = 0) {
  const starts = offset ? runs.starts.map((start) => start + offset) : runs.starts
  return (tree: Root) => {
    if (starts.length) visit(tree, starts)
  }
}
