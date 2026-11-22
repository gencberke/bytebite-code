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
  const lower = (width - 1 / 64) / em
  const upper = (width + 1 / 64) / em
  sheet.textContent = `@container command-output (width: ${width}px) and (${lower}em <= width <= ${upper}em) {
    #${CSS.escape(pre.id)} > [data-repeated-output-block] {
      content-visibility: auto;
      contain-intrinsic-block-size: var(--repeated-output-height) !important;
    }
  }`
  for (const node of duplicates) node.dataset.repeatedOutputBlock = ''
  pre.style.setProperty('--repeated-output-height', `${height}px`)
  pre.ownerDocument.head.append(sheet)
  return () => {
    sheet.remove()
    pre.style.removeProperty('--repeated-output-height')
    for (const node of duplicates) delete node.dataset.repeatedOutputBlock
  }
}
