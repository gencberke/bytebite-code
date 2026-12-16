import assert from 'node:assert/strict'
import { mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { readFixturePair } from '../native/fixture-pair.mjs'

test('a parity pair needs both captured regions and an image from each side in each theme', async (t) => {
  const dir = await mkdtemp(join(tmpdir(), 'bytebite-code-native-pair-'))
  t.after(() => rm(dir, { recursive: true, force: true }))
  const pair = { id: 'mcp-approval', design: ['fixture', 'request'], app: ['pending', 'request'] }
  const themes = ['light', 'dark']
  const capture = { dir, rects: { window: { width: 1280 }, request: { x: 0, y: 0, width: 600, height: 200 } } }
  const captures = new Map([['fixture', capture]])
  await assert.rejects(readFixturePair(captures, pair, themes), /mcp-approval: missing app region request in pending/)
  captures.set('pending', { ...capture, rects: { ...capture.rects, request: { width: 600, height: 0 } } })
  await assert.rejects(readFixturePair(captures, pair, themes), /mcp-approval: missing app region request in pending/)

  captures.set('pending', capture)
  for (const name of ['fixture-light', 'fixture-dark', 'pending-light']) await writeFile(join(dir, `${name}.png`), name)
  await assert.rejects(
    readFixturePair(captures, pair, themes),
    /mcp-approval: could not read app image pending-dark.png/
  )
  await writeFile(join(dir, 'pending-dark.png'), '')
  await assert.rejects(readFixturePair(captures, pair, themes), /mcp-approval: empty app image pending-dark.png/)
  await writeFile(join(dir, 'pending-dark.png'), 'pending-dark')

  const images = await readFixturePair(captures, pair, themes)
  assert.deepEqual(
    [...images].map(([theme, sides]) => [theme, sides.map(({ data }) => Buffer.from(data, 'base64').toString())]),
    [
      ['light', ['fixture-light', 'pending-light']],
      ['dark', ['fixture-dark', 'pending-dark']]
    ]
  )
})
