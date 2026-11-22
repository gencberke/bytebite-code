type Segment = { value: string; lines: number }

// In the output's tabular monospace face, changing only decimal digits preserves
// glyph advances and line-break opportunities. The actual strings stay in the DOM.
function sameWrap(a: string, b: string) {
  if (a === b) return true
  if (a.length !== b.length) return false
  for (let i = 0; i < a.length; i++) {
    const left = a.charCodeAt(i)
    const right = b.charCodeAt(i)
    if (left !== right && (left < 48 || left > 57 || right < 48 || right > 57)) return false
  }
  return true
}

/** A run with identical wrapping can share one real layout. */
export function repeatedOutputRun(segments: readonly Segment[]) {
  let run: { start: number; end: number } | undefined
  let start = 0
  for (let end = 1; end <= segments.length; end++) {
    const first = segments[start]!
    const next = segments[end]
    if (next && first.lines === next.lines && sameWrap(first.value, next.value)) continue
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
  // One scoped rule avoids attaching CSS state to every offscreen block on each reopen.
  const selector = ` > span:nth-child(n+${run.start + 2}):nth-child(-n+${run.end})`
  const sheet = pre.ownerDocument.createElement('style')
  sheet.textContent = `#${CSS.escape(pre.id)}${selector} { display: none; }`
  pre.ownerDocument.head.append(sheet)
  const display = representative.style.contentVisibility
  representative.style.contentVisibility = 'visible'
  let applied = false
  try {
    // One block fills the viewport, keeping the vertical scrollbar in place.
    const { width, height } = representative.getBoundingClientRect()
    const em = parseFloat(getComputedStyle(pre).fontSize)
    if (!(width > 0 && height > pre.clientHeight && em > 0 && representative.scrollWidth <= representative.clientWidth))
      return
    sheet.textContent = measuredRule(pre.id, width, em, selector, `${height}px`)
    applied = true
    return () => sheet.remove()
  } finally {
    representative.style.contentVisibility = display
    if (!applied) sheet.remove()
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
