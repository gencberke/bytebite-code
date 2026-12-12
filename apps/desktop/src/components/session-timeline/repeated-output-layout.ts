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
function deferRepeatedOutput(pre: HTMLPreElement, run: { start: number; end: number }, key?: OutputLayoutKey) {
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
    sheet.textContent = measuredRule(pre, width, em, selector, `${height}px`)
    if (key) storeLayout(pre, key, width, em, { selector, height })
    applied = true
    return () => sheet.remove()
  } finally {
    representative.style.contentVisibility = display
    if (!applied) sheet.remove()
  }
}

function measuredRule(pre: HTMLPreElement, width: number, em: number, selector: string, height: string) {
  const lower = (width - 1 / 64) / em
  const upper = (width + 1 / 64) / em
  // The face also changes tracking. Let an already-open log fall back to natural
  // layout when Settings changes the face without changing the code size.
  const font = pre.ownerDocument.documentElement.dataset.font
  const face = font === undefined ? ':not([data-font])' : `[data-font="${CSS.escape(font)}"]`
  return `@container command-output (width: ${width}px) and (${lower}em <= width <= ${upper}em) {
    :root${face} #${CSS.escape(pre.id)}${selector} {
      content-visibility: auto;
      contain-intrinsic-block-size: ${height} !important;
    }
  }`
}

export type OutputLayoutKey = { view: object; id: string; revision: string; dropped: number }

type Geometry = Float64Array | { selector: string; height: number }
type BlockLayout = Omit<OutputLayoutKey, 'view'> & {
  width: number
  em: number
  count: number
  rootStyle: string | null
  rootFont: string | undefined
  geometry: Geometry
}

// One recently opened log per history view. Store geometry only, never text or elements.
const recent = new WeakMap<object, BlockLayout>()
function storeLayout(
  pre: HTMLPreElement,
  { view, ...identity }: OutputLayoutKey,
  width: number,
  em: number,
  geometry: Geometry
) {
  recent.set(view, {
    ...identity,
    width,
    em,
    geometry,
    count: pre.childElementCount,
    rootStyle: pre.ownerDocument.documentElement.getAttribute('style'),
    rootFont: pre.ownerDocument.documentElement.dataset.font
  })
}

/** Reuse exact geometry before scanning the reopened text or reading any layout. */
export function prepareOutputLayout(pre: HTMLPreElement, segments: readonly Segment[], key?: OutputLayoutKey) {
  if (!globalThis.CSS?.supports('content-visibility', 'auto')) return
  const saved = key && recent.get(key.view)
  if (
    key &&
    saved &&
    saved.id === key.id &&
    saved.revision === key.revision &&
    saved.dropped === key.dropped &&
    saved.rootStyle === pre.ownerDocument.documentElement.getAttribute('style') &&
    saved.rootFont === pre.ownerDocument.documentElement.dataset.font &&
    saved.count === pre.childElementCount
  ) {
    const sheet = pre.ownerDocument.createElement('style')
    const { geometry } = saved
    if (geometry instanceof Float64Array) {
      sheet.textContent = measuredRule(pre, saved.width, saved.em, ' > span', 'var(--output-block-height)')
      geometry.forEach((height, i) =>
        (pre.children[i] as HTMLElement).style.setProperty('--output-block-height', `${height}px`)
      )
    } else {
      sheet.textContent = measuredRule(pre, saved.width, saved.em, geometry.selector, `${geometry.height}px`)
    }
    pre.ownerDocument.head.append(sheet)
    // The container rule falls back to natural layout at another width. Learn
    // that layout after the first size report, without forcing a synchronous
    // layout on a normal reopen or changing the output under the reader.
    const size = new ResizeObserver(([entry]) => {
      if (!entry || entry.contentRect.width <= 0) return
      size.disconnect()
      if (entry.contentRect.width !== saved.width && recent.get(key.view) === saved) {
        rememberNaturalLayout(pre, key)
      }
    })
    size.observe(pre)
    return () => {
      size.disconnect()
      sheet.remove()
    }
  }

  const run = repeatedOutputRun(segments)
  if (run) return deferRepeatedOutput(pre, run, key)
  if (key) rememberNaturalLayout(pre, key)
}

function rememberNaturalLayout(pre: HTMLPreElement, key: OutputLayoutKey) {
  if (pre.childElementCount > 1024) return
  const blocks = Array.from(pre.children) as HTMLElement[]
  // Blocks already contained by the narrow/wide no-wrap rule need no geometry cache.
  if (!blocks.length || blocks.every((node) => getComputedStyle(node).contentVisibility === 'auto')) return
  const width = blocks[0]!.getBoundingClientRect().width
  const em = parseFloat(getComputedStyle(pre).fontSize)
  if (width <= 0 || em <= 0 || pre.scrollWidth > pre.clientWidth) return
  const heights = Float64Array.from(blocks, (block) => block.getBoundingClientRect().height)
  if (heights.some((height) => height <= 0)) return
  storeLayout(pre, key, width, em, heights)
}
