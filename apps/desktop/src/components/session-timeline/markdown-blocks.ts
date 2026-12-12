import Markdown, { type Components, type UrlTransform } from 'react-markdown'
import remarkGfm from 'remark-gfm'
import remarkParse from 'remark-parse'
import { unified } from 'unified'
import type { ReactElement } from 'react'

/** How many blocks render as one memoized group, so an update re-renders one group, not every block. */
export const MARKDOWN_BLOCK_GROUP = 64
// Parser configuration is immutable. Each parse makes a fresh tree for one tail.
const boundaryParser = unified().use(remarkParse).use(remarkGfm).freeze()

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
  /** The opening line and absence of a closing line have already been checked. */
  openFence?: { bodyStart: number; closing: RegExp; hasNul: boolean }
  /** The last open block, already parsed while finding its boundary. */
  preparedBlock?: PreparedMarkdownBlock
  /** Every single-node block parsed in the latest tail update, keyed by global block index. */
  preparedBlocks?: ReadonlyMap<number, PreparedMarkdownBlock>
  /** The previously unmounted terminal blocks, rendered by the boundary parse. */
  terminalTail?: { firstBlock: number; markup: ReactElement }
}

type MdastNode = {
  type: string
  value?: string
  position?: { start: { offset?: number } }
  children?: MdastNode[]
}
/** A block's node from the boundary parse, ready to render without parsing its text again. */
export type PreparedMarkdownBlock = { index: number; node: MdastNode }
type Found = {
  offsets: number[]
  crossing: boolean
  renderedTail: boolean
  blocks: (MdastNode | undefined)[]
}
type TailRender = { firstBlock: number; components: Components; urlTransform: UrlTransform }

const crossingTypes = new Set(['definition', 'footnoteDefinition'])
const openFencePattern = /^(?:\r?\n)*(`{3,}|~{3,})[^\r\n]*\r?\n/

/** Capture block boundaries and keep only an eligible terminal tail for the HTML pass. */
function captureTopLevelBlocks(found: Found, text: string, firstBlock?: number) {
  return (tree: MdastNode) => {
    const children = tree.children ?? []
    const stack = text.includes('[') ? [...children] : []
    let firstTailNode: number | undefined
    for (const [index, child] of children.entries()) {
      const offset = child.position?.start.offset ?? 0
      // Keep a block's indentation along with its source.
      const start = offset > 0 ? text.lastIndexOf('\n', offset - 1) + 1 : 0
      if (start === found.offsets.at(-1)) {
        // Several nodes sharing a line still belong to one source slice.
        found.blocks[found.offsets.length - 1] = undefined
        continue
      }
      if (found.offsets.length === firstBlock) firstTailNode = index
      found.offsets.push(start)
      found.blocks.push(child)
    }
    while (stack.length && !found.crossing) {
      const node = stack.pop()!
      if (crossingTypes.has(node.type)) found.crossing = true
      if (node.children) stack.push(...node.children)
    }
    found.renderedTail =
      !found.crossing &&
      firstBlock !== undefined &&
      firstTailNode !== undefined &&
      found.offsets.length > firstBlock + 1
    // Ordinary updates need only the boundaries. Existing terminal blocks keep their own DOM owners.
    tree.children = found.renderedTail ? children.slice(firstTailNode) : []
  }
}

/** Line starts of the top-level blocks in `text`, from react-markdown's own parser (remark with GFM). */
function topLevelBlocks(text: string, tail?: TailRender) {
  const found: Found = { offsets: [], crossing: false, renderedTail: false, blocks: [] }
  if (!tail) {
    const tree = boundaryParser.parse(text)
    captureTopLevelBlocks(found, text)(tree)
    return { ...found, markup: undefined }
  }
  const markup = Markdown({
    children: text,
    remarkPlugins: [remarkGfm, [captureTopLevelBlocks, found, text, tail?.firstBlock]],
    components: tail?.components,
    urlTransform: tail?.urlTransform
  })
  return { ...found, markup: found.renderedTail ? markup : undefined }
}

/**
 * Extending an unclosed top-level fenced code block cannot open a new block or introduce a
 * crossing definition until a matching closing fence line arrives. Updating its MDAST node
 * directly avoids re-tokenizing the entire fence. Recheck the last line because a fragment
 * can finish a closing fence that started in the previous fragment.
 */
function extendUnclosedCodeBlock(base: MarkdownBlocks, text: string): MarkdownBlocks | undefined {
  if (base.open.length !== 1 || base.preparedBlock?.node.type !== 'code') return undefined
  const prevTail = base.open[0]!
  let openFence = base.openFence
  if (!openFence) {
    const match = openFencePattern.exec(prevTail)
    if (!match) return undefined
    const fence = match[1]!
    const closing = new RegExp(`^[ ]{0,3}${fence[0]}{${fence.length},}[ \\t]*$`, 'm')
    const bodyStart = match[0].length
    if (closing.test(prevTail.slice(bodyStart))) return undefined
    openFence = { bodyStart, closing, hasNul: false }
  }
  const tail = text.slice(base.openStart)
  const checkFrom = Math.max(openFence.bodyStart, prevTail.lastIndexOf('\n') + 1)
  if (openFence.closing.test(tail.slice(checkFrom))) return undefined
  // Keep ordinary code a slice. If NUL appeared, the previous normalized
  // prefix has the same length in code units. Revisit its withheld line
  // ending so a split CRLF can become interior text.
  if (!openFence.hasNul && tail.includes('\u0000', base.openFence ? prevTail.length : openFence.bodyStart))
    openFence = { ...openFence, hasNul: true }
  const end = tail.length - (tail.endsWith('\r\n') ? 2 : tail.endsWith('\n') || tail.endsWith('\r') ? 1 : 0)
  const prefix = base.openFence ? (base.preparedBlock.node.value ?? '') : ''
  const value = openFence.hasNul
    ? prefix + tail.slice(openFence.bodyStart + prefix.length, end).replaceAll('\u0000', '\uFFFD')
    : tail.slice(openFence.bodyStart, end)
  const preparedBlock: PreparedMarkdownBlock = {
    index: base.preparedBlock.index,
    node: { ...base.preparedBlock.node, value }
  }
  return {
    ...base,
    source: text,
    open: [tail],
    openFence,
    preparedBlock,
    preparedBlocks: new Map([[preparedBlock.index, preparedBlock]]),
    terminalTail: undefined
  }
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
export function advanceMarkdownBlocks(
  previous: MarkdownBlocks | undefined,
  text: string,
  terminal?: TailRender
): MarkdownBlocks {
  if (previous && previous.source === text) return previous
  const extending = previous !== undefined && text.startsWith(previous.source)
  if (extending && previous.whole) return { ...previous, source: text, open: [text] }
  if (extending && !terminal) {
    const extended = extendUnclosedCodeBlock(previous, text)
    if (extended) return extended
  }
  const base = extending ? previous : { ...empty, sealed: [], groups: [] }
  const tail = text.slice(base.openStart)
  const found = topLevelBlocks(
    tail,
    terminal && terminal.firstBlock >= base.sealedCount
      ? { ...terminal, firstBlock: terminal.firstBlock - base.sealedCount }
      : undefined
  )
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
  let preparedBlocks: Map<number, PreparedMarkdownBlock> | undefined
  if (!found.renderedTail && found.blocks.length) {
    for (let index = 0; index < found.blocks.length; index++) {
      const node = found.blocks[index]
      if (!node) continue
      preparedBlocks ??= new Map()
      const blockIndex = base.sealedCount + index
      preparedBlocks.set(blockIndex, { index: blockIndex, node })
    }
  }
  const preparedBlock = preparedBlocks?.get(base.sealedCount + starts.length - 1)
  return {
    source: text,
    whole: false,
    sealed,
    sealedCount,
    groups,
    groupCount,
    openStart: starts[openFrom]!,
    open,
    preparedBlock,
    preparedBlocks,
    terminalTail: terminal && found.markup ? { firstBlock: terminal.firstBlock, markup: found.markup } : undefined
  }
}

/** Give react-markdown the parsed block while keeping its usual HTML pass and URL handling. */
export function restoreParsedMarkdownBlock(block: PreparedMarkdownBlock) {
  return (tree: MdastNode) => {
    tree.children = [block.node]
  }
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
