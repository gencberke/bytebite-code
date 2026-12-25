import assert from 'node:assert/strict'
import { isDeepStrictEqual } from 'node:util'
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { crc32, deflateSync } from 'node:zlib'
import { until } from './codex-app.mjs'
import { MeasuredApp } from './measurement-app.mjs'
import { applyMeasuredAppearance, appearanceEnvironment } from './measurement-appearance.mjs'
import { macCounters } from './measurement-macos.mjs'
import { focusAtLaunch, power, sampleWindow, watchFocus, windowMetrics } from './measurement-window-phases.mjs'
import { drag } from './multi-session.mjs'

// Reproducible RGB noise keeps the files large on the wire as well as after decode.
// One exceeds the inactive window budget when base64-encoded, one fits.
function png(width, height) {
  const chunk = (type, bytes) => {
    const buffer = Buffer.alloc(12 + bytes.length)
    buffer.writeUInt32BE(bytes.length)
    buffer.write(type, 4)
    bytes.copy(buffer, 8)
    buffer.writeUInt32BE(crc32(buffer.subarray(4, -4)), buffer.length - 4)
    return buffer
  }
  const header = Buffer.alloc(13)
  header.writeUInt32BE(width)
  header.writeUInt32BE(height, 4)
  header.set([8, 2], 8)
  const stride = width * 3 + 1
  const pixels = Buffer.alloc(stride * height)
  let seed = width
  for (let i = 0; i < pixels.length; i++) {
    if (!(i % stride)) continue
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0
    pixels[i] = seed >>> 24
  }
  return Buffer.concat([
    Buffer.from('89504e470d0a1a0a', 'hex'),
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(pixels, { level: 0 })),
    chunk('IEND', Buffer.alloc(0))
  ])
}

export async function imagePanes({ service, binary, root, fixtures, index }) {
  const workspace = await fixtures.workspace('image-panes-' + index)
  const files = [
    { name: 'large.png', width: 1536, height: 1024 },
    { name: 'small.png', width: 512, height: 512 }
  ]
  for (const file of files) {
    const bytes = png(file.width, file.height)
    await writeFile(join(workspace, file.name), bytes)
    file.bytes = bytes.length
  }
  const sample = await macCounters(root)
  const app = new MeasuredApp({ service, binary, root, id: 'image-panes-' + index, workspace })
  Object.assign(app.environment, appearanceEnvironment())
  focusAtLaunch(app, root, binary)
  return app.measure(async () => {
    const { browser } = app
    const ids = app.firstLook
    await app.setup()
    const appearance = await applyMeasuredAppearance(app, {
      translucency: 'max',
      motion: 'full',
      mode: 'dark',
      windowSize: '1280x850'
    })
    await app.gate('continue')
    const sessions = []
    for (const file of files) {
      if (sessions.length) await app.newSession()
      await app.send('Inspect ' + file.name)
      await until(async () => (await app.state()) === 'completed', 'scripted Turn completed', 45000)
      sessions.push((await app.identity()).session)
    }
    assert.ok(sessions[0] && sessions[1] && sessions[0] !== sessions[1])
    await drag(app, `[data-session-row-id="${sessions[0]}"] [role="button"]`, '[data-slot="app-panel"] main', 0.93, 0.4)
    const pane = (i) => browser.$(`[data-session-pane]:has([data-session-id="${sessions[i]}"])`)
    const toggle = async (i, action) => {
      const button = pane(i).$(`button[aria-label="${action} side panel"]`)
      await button.waitForDisplayed()
      await button.click()
    }
    for (let i = 0; i < files.length; i++) {
      await toggle(i, 'Show')
      const chooser = pane(i).$('[data-slot="panel-open-page"]')
      await chooser.waitForDisplayed()
      await chooser.$('button*=Files').click()
      await pane(i).$('[role="tree"]').waitForDisplayed()
    }
    const powerSource = power()
    assert.ok(powerSource)
    const phases = []
    await watchFocus(browser)
    const images = async () =>
      browser.execute(() =>
        Array.from(document.querySelectorAll('[data-slot="file-viewer"] img'), (image) => [
          image.alt,
          image.naturalWidth,
          image.naturalHeight
        ]).sort()
      )
    const decoded = files.map(({ name, width, height }) => [name, width, height]).sort()
    const phase = async (name, ms, body, visible) => {
      const measured = await sampleWindow(sample, ids, name, ms, body)
      const state = await images()
      assert.deepEqual(state, visible ? decoded : [])
      assert.ok(await browser.execute(() => document.hasFocus() && !document.hidden && !window.__measureFocusLost))
      assert.equal(power(), powerSource)
      const sources = await browser.execute(() =>
        Array.from(document.querySelectorAll('[data-slot="file-viewer"] img'), (image) => ({
          name: image.alt,
          protocol: image.src.slice(0, image.src.indexOf(':') + 1),
          characters: image.src.length
        }))
      )
      phases.push({ ...measured, state, sources })
    }
    await phase('idle', 5000, async () => {}, false)
    for (let round = 1; round <= 3; round++) {
      await phase(
        'open' + round,
        5000,
        async () => {
          for (let i = 0; i < files.length; i++) {
            if (round > 1) await toggle(i, 'Show')
            else await pane(i).$(`[role="treeitem"][title="${files[i].name}"]`).click()
          }
          await until(async () => isDeepStrictEqual(await images(), decoded), 'both PNGs decoded')
        },
        true
      )
      await phase(
        'close' + round,
        4000,
        async () => {
          for (let i = 0; i < files.length; i++) await toggle(i, 'Hide')
        },
        false
      )
    }
    await phase('recovery30', 30000, async () => {}, false)
    await phase('recovery60', 30000, async () => {}, false)
    const reads = await browser.execute(() =>
      window.__measure.reads.filter((read) => read.command === 'read_workspace_file')
    )
    assert.ok(reads.length >= 2)
    const metrics = windowMetrics(phases)
    for (const phase of phases) {
      if (phase.name.startsWith('open')) metrics[phase.name + '.untilDecodedMs'] = phase.activeEnd - phase.start
    }
    return {
      metrics: { ...metrics, fileReads: reads.length },
      raw: { appearance, ids, files, phases, reads, powerSource }
    }
  })
}
