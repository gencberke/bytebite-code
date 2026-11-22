import type { ReactElement } from 'react'
import { advanceMarkdownBlocks, MARKDOWN_BLOCK_GROUP, type MarkdownBlocks } from './markdown-blocks'

type Section = { blocks: string[]; markup: ReactElement }
export type CoveredMarkdown = { blocks?: MarkdownBlocks; sections: Map<number, Section> }

/** Prepare only unseen, final blocks. Keep each section inside its usual React group. */
export function prepareCoveredMarkdown(
  previous: CoveredMarkdown | undefined,
  visible: MarkdownBlocks,
  source: string,
  render: (text: string) => ReactElement
): CoveredMarkdown | undefined {
  const pending = previous?.blocks
  const base =
    pending && pending.source.length >= visible.source.length && source.startsWith(pending.source) ? pending : visible
  if (base.source === source) return previous
  // A growing single paragraph or fence still has to be scanned as a unit.
  const extendsBase = source.startsWith(base.source)
  if (extendsBase && source.length - base.source.length < (base.source.length - base.openStart) / 2) return previous
  const blocks = advanceMarkdownBlocks(base, source)
  if (blocks.whole) return { blocks, sections: new Map() }
  const sections =
    previous && source.startsWith(pending?.source ?? visible.source) ? previous.sections : new Map<number, Section>()
  const visibleCount =
    visible.source && source.startsWith(visible.source) ? visible.sealedCount + visible.open.length : 0
  let start = Math.max(visibleCount, extendsBase ? base.sealedCount : 0)
  while (start < blocks.sealedCount) {
    const end = Math.min(blocks.sealedCount, start + MARKDOWN_BLOCK_GROUP - (start % MARKDOWN_BLOCK_GROUP))
    const section = blocks.sealed.slice(start, end)
    sections.set(start, { blocks: section, markup: render(section.join('')) })
    start = end
  }
  return { blocks, sections }
}
