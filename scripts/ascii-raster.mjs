// Draws a posed silhouette (hammerhead-silhouette.mjs) in characters: the fill in a density ramp
// shaded by depth, the eyes as `o`, shapes cut out of the fill (`holes`), regions drawn at full
// ink (`dense`), and marks set beside the animal. A posed shape is { polygons, holes?, dense?, eyes }
// in world coordinates, y up, as pose() returns it.
// Used by the scripts that write the character drawings, such as hammerhead-sketches.mjs.

export function inside(polygon, x, y) {
  let hit = false
  for (let i = 0, j = polygon.length - 1; i < polygon.length; j = i++) {
    const [xi, yi] = polygon[i]
    const [xj, yj] = polygon[j]
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) hit = !hit
  }
  return hit
}

/** Filled where any polygon covers the point, unless a cut-out (`holes`) takes it away. */
const covered = (posed, x, y) =>
  posed.polygons.some((polygon) => inside(polygon, x, y)) && !(posed.holes ?? []).some((hole) => inside(hole, x, y))

// Ink from faint to dense. A character cell is about twice as tall as it is wide.
const ramp = ' .,:-=+*#%@'
const CELL_ASPECT = 0.5

/**
 * Renders a posed shape (world y up) into `cols` columns over the given world box, cropped to the
 * drawing. `marks` are short texts beside the animal ({ text, at: [x, y], offset: [columns, rows] }):
 * each starts at the cell under its world point, moved by its offset in cells (rows count down).
 */
export function ascii(posed, { box, cols, marks = [] }) {
  const [x0, y0, x1, y1] = box
  const cw = (x1 - x0) / cols
  const ch = cw / CELL_ASPECT
  const rows = Math.round((y1 - y0) / ch)
  const coverage = []
  const sub = [0.2, 0.5, 0.8]
  for (let r = 0; r < rows; r++) {
    const row = []
    for (let c = 0; c < cols; c++) {
      let hits = 0
      for (const u of sub) for (const v of sub) if (covered(posed, x0 + (c + u) * cw, y1 - (r + v) * ch)) hits++
      row.push(hits / 9)
    }
    coverage.push(row)
  }
  // Depth: distance to the nearest empty cell, in world units, so thick parts read as volume.
  const empty = []
  for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) if (coverage[r][c] < 0.5) empty.push([c * cw, r * ch])
  let maxDepth = 0
  const depth = coverage.map((row, r) =>
    row.map((value, c) => {
      if (value < 0.5) return 0
      let best = Infinity
      for (const [ex, ey] of empty) best = Math.min(best, (ex - c * cw) ** 2 + (ey - r * ch) ** 2)
      best = Math.sqrt(best)
      maxDepth = Math.max(maxDepth, best)
      return best
    })
  )
  const grid = coverage.map((row, r) =>
    row.map((value, c) => {
      const x = x0 + (c + 0.5) * cw
      const y = y1 - (r + 0.5) * ch
      if (posed.eyes.some((eye) => (eye.x - x) ** 2 + (eye.y - y) ** 2 < eye.r ** 2) && value > 0.3) return 'o'
      if (value < 0.12) return ' '
      // A dense region (a fin tip) is drawn at full ink, whatever its depth.
      const heavy = (posed.dense ?? []).some((region) => inside(region, x, y))
      const level = heavy ? value : value * (0.18 + 0.82 * (depth[r][c] / maxDepth) ** 0.6)
      return ramp[Math.max(1, Math.min(ramp.length - 1, Math.round(level * (ramp.length - 1))))]
    })
  )
  // Marks sit outside the animal, so the grid grows to take them in rather than shrinking it.
  // Rows and columns added above and to the left move every later mark with the drawing.
  let top = 0
  let left = 0
  for (const { text, at, offset = [0, 0] } of marks) {
    let r = Math.floor((y1 - at[1]) / ch) + offset[1] + top
    let c = Math.floor((at[0] - x0) / cw) + offset[0] + left
    for (; r < 0; r++, top++) grid.unshift([])
    while (r >= grid.length) grid.push([])
    if (c < 0) {
      for (const row of grid) row.unshift(...Array(-c).fill(' '))
      left -= c
      c = 0
    }
    const row = grid[r]
    while (row.length < c + text.length) row.push(' ')
    for (let k = 0; k < text.length; k++) row[c + k] = text[k]
  }
  const lines = grid.map((row) => row.join('').replace(/\s+$/, ''))
  while (lines.length && !lines[0]) lines.shift()
  while (lines.length && !lines.at(-1)) lines.pop()
  const indent = Math.min(...lines.filter(Boolean).map((line) => line.length - line.trimStart().length))
  return lines.map((line) => line.slice(indent)).join('\n')
}

/** The posed shape's bounds with a small margin. */
export function fit(posed, margin = 0.02) {
  const points = posed.polygons.flat()
  const xs = points.map((point) => point[0])
  const ys = points.map((point) => point[1])
  return [Math.min(...xs) - margin, Math.min(...ys) - margin, Math.max(...xs) + margin, Math.max(...ys) + margin]
}
