type Segment = { value: string; lines: number }

/** An exact run can use one real layout for all its identical blocks. */
export function repeatedOutputRun(segments: readonly Segment[]) {
  let run: { start: number; end: number } | undefined
  let start = 0
  for (let end = 1; end <= segments.length; end++) {
    const first = segments[start]!
    if (first.value === segments[end]?.value) continue
    if (
      end - start >= 4 &&
      first.lines >= 256 &&
      (!run || end - start > run.end - run.start) &&
      !/[^ -~\r\n]|\r(?!\n)/.test(first.value)
    )
      run = { start, end }
    start = end
  }
  return run
}

/** Prepare repeated blocks before the surrounding transcript reads layout. */
export function deferRepeatedOutput(pre: HTMLPreElement, run: { start: number; end: number }) {
  if (!globalThis.CSS?.supports('content-visibility', 'auto')) return
  const representative = pre.children[run.start] as HTMLElement
  const duplicates = Array.from(pre.children).slice(run.start + 1, run.end) as HTMLElement[]
  // One complete block already fills the viewport, so the vertical scrollbar stays in place.
  const display = representative.style.contentVisibility
  representative.style.contentVisibility = 'visible'
  for (const node of duplicates) node.style.display = 'none'
  let layout: { width: number; height: number; em: number } | undefined
  try {
    const { width, height } = representative.getBoundingClientRect()
    const em = parseFloat(getComputedStyle(pre).fontSize)
    if (width > 0 && height > pre.clientHeight && em > 0 && representative.scrollWidth <= representative.clientWidth)
      layout = { width, height, em }
  } finally {
    representative.style.contentVisibility = display
    for (const node of duplicates) node.style.removeProperty('display')
  }
  if (!layout) return

  const { width, height, em } = layout
  const sheet = pre.ownerDocument.createElement('style')
  // Both the content width and font size must still match. The em interval allows
  // for CSS rounding of the ratio. This output uses the fixed system mono stack.
  sheet.textContent = measuredRule(
    pre.id,
    width,
    em,
    ' > [data-repeated-output-block]',
    'var(--repeated-output-height)'
  )
  for (const node of duplicates) node.dataset.repeatedOutputBlock = ''
  pre.style.setProperty('--repeated-output-height', `${height}px`)
  pre.ownerDocument.head.append(sheet)
  return () => {
    sheet.remove()
    pre.style.removeProperty('--repeated-output-height')
    for (const node of duplicates) delete node.dataset.repeatedOutputBlock
  }
}

function measuredRule(id: string, width: number, em: number, selector: string, height: string) {
  const lower = (width - 1 / 64) / em
  const upper = (width + 1 / 64) / em
  return `@container command-output (width: ${width}px) and (${lower}em <= width <= ${upper}em) {
    #${CSS.escape(id)}${selector} {
      content-visibility: auto;
      contain-intrinsic-block-size: ${height} !important;
    }
  }`
}

export type OutputLayoutKey = { view: object; id: string; revision: string; dropped: number }

type BlockLayout = {
  id: string
  revision: string
  dropped: number
  width: number
  em: number
  rootStyle: string | null
  heights: Float64Array
}

// One recently opened log per history view. Store geometry only, never text or elements.
const recent = new WeakMap<object, BlockLayout>()

/** Reopen unchanged, uniquely wrapped output using its exact first layout. */
export function rememberOutputLayout(pre: HTMLPreElement, key: OutputLayoutKey) {
  if (!globalThis.CSS?.supports('content-visibility', 'auto') || pre.children.length > 1024) return
  const root = pre.ownerDocument.documentElement
  const blocks = Array.from(pre.children) as HTMLElement[]
  const saved = recent.get(key.view)
  if (
    saved &&
    saved.id === key.id &&
    saved.revision === key.revision &&
    saved.dropped === key.dropped &&
    saved.rootStyle === root.getAttribute('style') &&
    saved.heights.length === blocks.length
  ) {
    const sheet = pre.ownerDocument.createElement('style')
    sheet.textContent = measuredRule(pre.id, saved.width, saved.em, ' > span', 'var(--output-block-height)')
    blocks.forEach((node, i) => node.style.setProperty('--output-block-height', `${saved.heights[i]}px`))
    pre.ownerDocument.head.append(sheet)
    return () => sheet.remove()
  }

  // Blocks already contained by the narrow/wide no-wrap rule need no geometry cache.
  if (!blocks.length || blocks.every((node) => getComputedStyle(node).contentVisibility === 'auto')) return
  const width = blocks[0]!.getBoundingClientRect().width
  const em = parseFloat(getComputedStyle(pre).fontSize)
  if (width <= 0 || em <= 0 || pre.scrollWidth > pre.clientWidth) return
  const heights = Float64Array.from(blocks, (block) => block.getBoundingClientRect().height)
  if (heights.some((height) => height <= 0)) return
  recent.set(key.view, {
    id: key.id,
    revision: key.revision,
    dropped: key.dropped,
    width,
    em,
    heights,
    rootStyle: root.getAttribute('style')
  })
}
