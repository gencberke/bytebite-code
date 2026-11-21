import Markdown from 'react-markdown'
import remarkGfm from 'remark-gfm'

/** How many blocks render as one memoized group, so an update re-renders one group, not every block. */
export const MARKDOWN_BLOCK_GROUP = 64

/**
 * A message split into its top-level Markdown blocks, found by the same parser that
 * renders them. Blocks before `openStart` are final; the text from `openStart` on is
 * re-parsed when more arrives, because its last block can still change.
 */
export type MarkdownBlocks = {
  /** The text these blocks split. */
  source: string
  /**
   * The text has a construct whose meaning crosses blocks (a reference-style link or
   * footnote definition), so it renders as one document.
   */
  whole: boolean
  /** Final blocks, in order. Append-only: `sealedCount` says how many belong to this state. */
  sealed: string[]
  sealedCount: number
  /** Groups of `MARKDOWN_BLOCK_GROUP` final blocks, each the same array until the text is replaced. */
  groups: string[][]
  groupCount: number
  /** Where the blocks that can still change begin. */
  openStart: number
  /** The blocks from `openStart` on: the last block, and before it one whose end is not settled yet. */
  open: string[]
}

type MdastNode = {
  type: string
  position?: { start: { offset?: number } }
  children?: MdastNode[]
}
type Found = { offsets: number[]; crossing: boolean }

const crossingTypes = new Set(['definition', 'footnoteDefinition'])

/** Records where each top-level block starts and whether any node's meaning crosses blocks; renders nothing. */
function captureTopLevelBlocks(found: Found) {
  return (tree: MdastNode) => {
    const stack = [...(tree.children ?? [])]
    for (const child of tree.children ?? []) found.offsets.push(child.position?.start.offset ?? 0)
    while (stack.length && !found.crossing) {
      const node = stack.pop()!
      if (crossingTypes.has(node.type)) found.crossing = true
      if (node.children) stack.push(...node.children)
    }
    // Only the block structure is needed: skip building HTML and React elements.
    tree.children = []
  }
}

/** Line starts of the top-level blocks in `text`, from react-markdown's own parser (remark with GFM). */
function topLevelBlocks(text: string): Found {
  const found: Found = { offsets: [], crossing: false }
  Markdown({ children: text, remarkPlugins: [remarkGfm, [captureTopLevelBlocks, found]] })
  const starts: number[] = []
  for (const offset of found.offsets) {
    // A block starts at the beginning of its line, so it keeps its own indentation.
    const start = offset > 0 ? text.lastIndexOf('\n', offset - 1) + 1 : 0
    if (start !== starts.at(-1)) starts.push(start)
  }
  return { offsets: starts, crossing: found.crossing }
}

/** Appends to an array shared with earlier states, copying first if another state already extended it. */
function append<T>(array: T[], count: number, items: T[]) {
  const target = array.length === count ? array : array.slice(0, count)
  target.push(...items)
  return target
}

const empty: MarkdownBlocks = {
  source: '',
  whole: false,
  sealed: [],
  sealedCount: 0,
  groups: [],
  groupCount: 0,
  openStart: 0,
  open: ['']
}

/**
 * The blocks of `text`, continuing from `previous` when `text` extends its source: only
 * the text from the previous `openStart` is parsed again.
 *
 * A block boundary becomes final once the first line of the block after it is complete:
 * until then that line could still turn into something that joins the block before it
 * (`2` becoming the list item `2.`). Blocks once closed by a complete line never reopen.
 */
export function advanceMarkdownBlocks(previous: MarkdownBlocks | undefined, text: string): MarkdownBlocks {
  if (previous && previous.source === text) return previous
  const extending = previous !== undefined && text.startsWith(previous.source)
  if (extending && previous.whole) return { ...previous, source: text, open: [text] }
  const base = extending ? previous : { ...empty, sealed: [], groups: [] }
  const tail = text.slice(base.openStart)
  const found = topLevelBlocks(tail)
  if (found.crossing) return { ...empty, source: text, whole: true, open: [text] }

  const starts = found.offsets.map((offset) => base.openStart + offset)
  // Blank lines before the first block belong to it.
  if (starts.length) starts[0] = base.openStart
  else starts.push(base.openStart)
  // Every block but the last is followed by another, so its first line is complete.
  const last = starts.at(-1)!
  const lastSettled = text.indexOf('\n', last) !== -1
  const openFrom = lastSettled || starts.length === 1 ? starts.length - 1 : starts.length - 2
  const finished: string[] = []
  for (let index = 0; index < openFrom; index++) finished.push(text.slice(starts[index], starts[index + 1]))
  const open: string[] = []
  for (let index = openFrom; index < starts.length; index++) open.push(text.slice(starts[index], starts[index + 1]))

  const sealed = finished.length ? append(base.sealed, base.sealedCount, finished) : base.sealed
  const sealedCount = base.sealedCount + finished.length
  let groups = base.groups,
    groupCount = base.groupCount
  const fullGroups = Math.floor(sealedCount / MARKDOWN_BLOCK_GROUP)
  if (fullGroups > groupCount) {
    const added: string[][] = []
    for (let group = groupCount; group < fullGroups; group++)
      added.push(sealed.slice(group * MARKDOWN_BLOCK_GROUP, (group + 1) * MARKDOWN_BLOCK_GROUP))
    groups = append(groups, groupCount, added)
    groupCount = fullGroups
  }
  return { source: text, whole: false, sealed, sealedCount, groups, groupCount, openStart: starts[openFrom]!, open }
}

/**
 * The blocks to render, in groups of `MARKDOWN_BLOCK_GROUP` by position. Groups of final
 * blocks are the same arrays from update to update; only the last one or two are new.
 */
export function markdownBlockGroups(blocks: MarkdownBlocks): string[][] {
  if (blocks.whole) return [[blocks.source]]
  const settled = blocks.groups.slice(0, blocks.groupCount)
  const rest = blocks.sealed.slice(blocks.groupCount * MARKDOWN_BLOCK_GROUP, blocks.sealedCount).concat(blocks.open)
  for (let index = 0; index < rest.length; index += MARKDOWN_BLOCK_GROUP)
    settled.push(rest.slice(index, index + MARKDOWN_BLOCK_GROUP))
  return settled
}

/** Keep the mounted groups by position and recover the new tail's original source. */
export function splitMarkdownTail(groups: string[][], source: string, from: number) {
  const groupIndex = Math.floor(from / MARKDOWN_BLOCK_GROUP)
  const withinGroup = from % MARKDOWN_BLOCK_GROUP
  const prefix = groups.slice(0, groupIndex)
  if (withinGroup) prefix.push(groups[groupIndex]!.slice(0, withinGroup))

  let tailLength = 0
  for (let index = groupIndex; index < groups.length; index++) {
    const group = groups[index]!
    for (let block = index === groupIndex ? withinGroup : 0; block < group.length; block++)
      tailLength += group[block]!.length
  }
  return { prefix, tail: source.slice(source.length - tailLength) }
}
