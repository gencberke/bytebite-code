import assert from 'node:assert/strict'
import test from 'node:test'
import { figureBuffer, placeFigures } from '../src/components/brand/scene-cast'
import { readScene } from '../src/components/brand/scene-definition'
import { drawShapes } from '../src/components/brand/scene-shapes'
import { sceneOf, type SceneId } from '../src/components/brand/scenes'

// The scenes behind New session are data files: every one the app offers can be drawn, and a wrong
// file is refused with the place that is wrong.

const offered: Record<SceneId, true> = { ocean: true, orbit: true, koiPond: true, meadow: true, migration: true }

for (const id of Object.keys(offered) as SceneId[]) {
  test(`${id} draws every shape and shows a figure at each of its moments`, () => {
    const scene = sceneOf(id)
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
