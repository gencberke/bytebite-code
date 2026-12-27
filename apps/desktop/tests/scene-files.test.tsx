import assert from 'node:assert/strict'
import test from 'node:test'
import { CellCanvas } from '../src/components/brand/cell-canvas'
import { figureBuffer, placeFigures } from '../src/components/brand/scene-cast'
import { readScene } from '../src/components/brand/scene-definition'
import { isPainted, pictureOf } from '../src/components/brand/scene-picture'
import { drawShapes } from '../src/components/brand/scene-shapes'
import { sceneOf, type SceneId } from '../src/components/brand/scenes'
import { frightOf, GREAT_SECONDS } from '../src/components/brand/worm-road/great-ship'

// The scenes behind New session are data files, or painted by the app: every one it offers can be
// drawn, and a wrong file is refused with the place that is wrong.

const offered: Record<SceneId, true> = {
  ocean: true,
  orbit: true,
  koiPond: true,
  meadow: true,
  migration: true,
  wormRoad: true
}

for (const id of Object.keys(offered) as SceneId[]) {
  const scene = sceneOf(id)
  if (isPainted(scene)) continue
  test(`${id} draws every shape and shows a figure at each of its moments`, () => {
    const { deepest } = drawShapes(scene.shapes)
    assert.ok(
      deepest.every((depth) => depth > 0),
      'no shape is empty'
    )
    const placed = figureBuffer(scene.cast)
    for (const moment of scene.moments) {
      placeFigures(scene.cast, moment, 1.3, placed)
      assert.ok(placed.every(Number.isFinite))
      const inView = scene.cast.some((figure, i) => {
        const [x = -1, y = -1] = placed.subarray(i * 12)
        return figure.ink === 1 && x > 0 && x < 1.3 && y > 0 && y < 1
      })
      assert.ok(inView, `its nearest figure is in view at ${moment} s`)
    }
  })
}

test('Worm Road paints its whole round in any window, with life along both edges at its moments', () => {
  const scene = sceneOf('wormRoad')
  const pictureAt = pictureOf(scene)
  // One picture follows a window that changes size, down to one too small for the scene.
  for (const [cols, rows] of [
    [334, 107],
    [467, 142],
    [120, 60],
    [12, 8]
  ] as const)
    for (let time = 0; time < 480; time += 4) {
      const cells = pictureAt(time, { cols, rows, aspect: 1.5 })
      assert.ok(cells instanceof CellCanvas)
      assert.deepEqual([cells.cols, cells.rows], [cols, rows])
    }
  // A conversation leaves room for about 60 columns at each side.
  const [cols, rows, margin] = [467, 142, 60]
  for (const moment of scene.moments) {
    const cells = pictureAt(moment, { cols, rows, aspect: 1.5 })
    assert.ok(cells instanceof CellCanvas)
    const figuresBetween = (first: number, end: number) => {
      let count = 0
      for (let cell = 0; cell < cols * rows; cell++) {
        const column = cell % cols
        if (column >= first && column < end && cells.pixels[cell * 4 + 1]! > 0 && cells.pixels[cell * 4 + 2]! > 200)
          count++
      }
      return count
    }
    assert.ok(figuresBetween(0, margin) > 100, `someone is at the left edge at ${moment} s`)
    assert.ok(figuresBetween(cols - margin, cols) > 100, `someone is at the right edge at ${moment} s`)
  }
})

test('under the great ship everyone clears the road, and walks all the way back to where they were', () => {
  for (const cols of [60, 120, 256, 467, 640])
    for (let id = 0; id < 40; id++) {
      const home = -30 + ((id * 37) % (cols + 60))
      const inView = (x: number) => x > -8 && x < cols + 8
      let last = frightOf(0, home, id, cols)
      assert.equal(last.mood, 'calm')
      for (let time = 0.125; time <= GREAT_SECONDS + 1; time += 0.125) {
        const now = frightOf(time, home, id, cols)
        if (time > 38 && time < 60) assert.equal(now.mood, 'gone', `${id} of ${cols} is away at ${time} s`)
        // Nobody jumps: a step is what they run in a frame, unless they are out of sight.
        const seen = [last, now].some(({ x, mood }) => mood !== 'gone' && inView(x))
        if (seen && last.mood !== 'gone' && now.mood !== 'gone')
          assert.ok(Math.abs(now.x - last.x) < 5, `${id} of ${cols} jumps at ${time} s`)
        if (seen && (last.mood === 'gone') !== (now.mood === 'gone')) assert.fail(`${id} of ${cols} pops at ${time} s`)
        last = now
      }
      assert.deepEqual([last.mood, last.x], ['calm', home])
    }
})

test('a wrong scene file is refused where it is wrong', () => {
  const figure = { shape: 'dot', length: 0.2, course: { kind: 'hover', at: [0.5, 0.5], period: 20 } }
  const good = { field: 'stars', moments: [0], shapes: { dot: [{ ellipse: [0.5, 0, 0.4, 0.4] }] }, cast: [figure] }
  assert.equal(readScene(good).cast.length, 1)
  const wrong: [object, RegExp][] = [
    [{ field: 'lava' }, /^Error: field must be one of water,/],
    [{ cast: [{ ...figure, shape: 'square' }] }, /cast\[0\]\.shape must be one of dot/],
    [{ cast: [{ ...figure, length: '0.2' }] }, /cast\[0\]\.length must be a number/],
    [{ cast: Array(25).fill(figure) }, /cast must be a list of 1 to 24/],
    [{ shapes: { dot: [{ circle: [0.5, 0, 1] }] } }, /shapes\.dot\[0\] must be one of polygon,/],
    [
      {
        shapes: {
          dot: [
            {
              line: [
                [0, 0],
                [9, 0]
              ],
              width: 0.1
            }
          ]
        }
      },
      /line\[1\] must be a number from -0\.1 to 1\.1/
    ]
  ]
  for (const [change, message] of wrong) assert.throws(() => readScene({ ...good, ...change }), message)
})

test('a cut empties what it covers and a tone only shades it', () => {
  const disc = { ellipse: [0.5, 0, 0.4, 0.4] }
  const middle = (parts: object[]) => {
    const scene = readScene({
      field: 'stars',
      moments: [0],
      shapes: { dot: parts },
      cast: [{ shape: 'dot', length: 0.2, course: { kind: 'hover', at: [0.5, 0.5], period: 20 } }]
    })
    const { pixels, width } = drawShapes(scene.shapes)
    const at = (64 * width + 64) * 4
    return { inside: pixels[at]! > 127, tone: pixels[at + 3] }
  }
  assert.deepEqual(middle([disc]), { inside: true, tone: 127 })
  assert.deepEqual(middle([disc, { ellipse: [0.5, 0, 0.1, 0.1], cut: true }]).inside, false)
  assert.deepEqual(middle([disc, { ellipse: [0.5, 0, 0.1, 0.1], tone: 2 }]), { inside: true, tone: 254 })
})

test('a painted frame fades once for both strips and restores the ink when the quiet zone moves', () => {
  const frame = pictureOf({
    characters: 5,
    ink: 1,
    moments: [0],
    layOut: (cols, rows) => (cells) => {
      for (let x = 0; x < cols; x++) for (let y = 0; y < rows; y++) cells.put(x, y, '*')
    }
  })
  const calm = { x: 10.5 / 11, y: 0.5, width: 4 / 11, height: 3 / 11, kept: 0 }
  const grid = { cols: 21, rows: 11, aspect: 21 / 11, calm }
  const ink = () => {
    const picture = frame(0, grid)
    assert.ok(picture instanceof CellCanvas)
    return [0, 6, 10, 14, 20].map((x) => picture.pixels[(5 * 21 + x) * 4 + 1]!)
  }
  const start = ink()
  assert.equal(start[0], 255)
  assert.equal(start[2], 0)
  assert.equal(start[4], 255)
  assert.ok(start[1]! > 0 && start[1]! < 255)
  assert.equal(start[1], start[3])
  assert.deepEqual(ink(), start)
  grid.calm = { ...grid.calm, x: 0 }
  assert.equal(ink()[2], 255)
  assert.equal(ink()[0], 0)
  grid.calm = { ...calm, kept: 0.7 }
  const behind = ink()
  assert.equal(behind[2], Math.floor(255 * 0.7), 'the reader kept most of the scene behind the text')
  assert.ok(behind[1]! > behind[2]! && behind[1]! < 255, 'and it still eases in from the edge')
})
