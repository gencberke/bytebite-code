import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFile, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'
import { settledSample } from './layout-settling.mjs'
import {
  ready,
  peer,
  position,
  stable,
  transport,
  release,
  finishTransport,
  exactCopy,
  historyMetrics
} from './paged-history.mjs'

const MIB = 1024 * 1024
function source(size, name) {
  const line = `${name} fixed output `.padEnd(127, '.') + '\n'
  const body = Buffer.alloc(size)
  const pattern = Buffer.from(line)
  for (let offset = 0; offset < size; offset += pattern.length)
    pattern.copy(body, offset, 0, Math.min(pattern.length, size - offset))
  Buffer.from(`PRESSURE_${name}_🙂_BEGIN\n`).copy(body)
  return body
}
const digest = (bytes) => createHash('sha256').update(bytes).digest('hex')
const rowSelector = (id) => `[data-item-id="${id}"] [data-slot="tool-line"]`

/** Position the real output and record the visible comparison regions. */
async function captureOutput(app, id, name, status) {
  const position = async () => {
    const placed = await app.browser.execute((id) => {
      const outer = document.querySelector('[data-slot="history-scroll"]')
      const row = document.querySelector(`[data-item-id="${id}"] [data-slot="tool-line"]`)
      const pre = row?.querySelector('pre.max-h-64')
      if (!outer || !row || !pre) return false
      pre.scrollTop = 0
      outer.scrollTop += row.getBoundingClientRect().top - outer.getBoundingClientRect().top - 8
      outer.dispatchEvent(new Event('scroll'))
      return true
    }, id)
    if (!placed) return null
    // Measure the regions once their layout has settled, not after a fixed number of frames.
    const settled = await settledSample(
      app.browser,
      `${name}: output comparison regions`,
      (id) => {
        const outer = document.querySelector('[data-slot="history-scroll"]')
        const row = document.querySelector(`[data-item-id="${id}"] [data-slot="tool-line"]`)
        const pre = row?.querySelector('pre.max-h-64')
        if (!outer || !row || !pre) return null
        const rect = (node) => {
          if (!node) return null
          const box = node.getBoundingClientRect()
          return {
            top: box.top,
            bottom: box.bottom,
            left: box.left,
            right: box.right,
            width: box.width,
            height: box.height
          }
        }
        return {
          row: rect(row),
          pre: rect(pre),
          copy: rect(row.querySelector('button[aria-label="Copy output"],button[aria-label="Copied"]')),
          copyDisabled: row.querySelector('button[aria-label="Copy output"],button[aria-label="Copied"]')?.disabled,
          status: rect(row.querySelector('[data-slot="history-content"]')),
          statusText: row.querySelector('[data-slot="history-content"]')?.textContent ?? '',
          innerTop: pre.scrollTop,
          viewport: rect(outer),
          window: { width: innerWidth, height: innerHeight }
        }
      },
      [id]
    )
    return settled.value
  }
  const inside = (rects, box) =>
    box &&
    box.top >= rects.viewport.top &&
    box.bottom <= rects.viewport.bottom &&
    box.left >= rects.viewport.left &&
    box.right <= rects.viewport.right
  let attempts = 0
  const rects = await until(async () => {
    const current = await position()
    attempts++
    // A pending visible page can still hydrate above this row. Navigation is
    // capture setup; verify the actual regions after that layout has settled.
    return current?.row &&
      inside(current, current.copy) &&
      inside(current, current.pre) &&
      (!status || inside(current, current.status))
      ? current
      : false
  }, `${name}: output comparison regions visible`)
  app.result.pressureCaptureAttempts ??= {}
  app.result.pressureCaptureAttempts[name] = attempts
  assert.ok(rects?.row && rects.pre && rects.copy, `${name}: B output and Copy exist`)
  assert.ok(
    inside(rects, rects.copy) && inside(rects, rects.pre),
    `${name}: B output and Copy are inside the history viewport`
  )
  assert.equal(rects.innerTop, 0, `${name}: output begins at its retained marker`)
  if (status) {
    assert.ok(inside(rects, rects.status), `${name}: status is inside the history viewport`)
    assert.ok(rects.statusText.includes(status), `${name}: expected ${status} status`)
    assert.equal(rects.copyDisabled, true, `${name}: previous output cannot be copied as current`)
  } else {
    assert.equal(rects.status, null, `${name}: ready output has no status`)
    assert.equal(rects.copyDisabled, false, `${name}: ready output can be copied`)
  }
  app.result.pressureRects ??= {}
  app.result.pressureRects[name] = rects
  await app.appearance(name)
  return rects
}

/**
 * Collapse an output the way a reader does: bring its header to the top of the
 * view, then press it where it is. The driver's own click first centres its
 * target. When only the two outputs are resident, centring A's header lands on
 * the very top of the conversation, the earlier Items load under the user
 * message, and both outputs are pushed out and released before B is captured.
 * The driver's click is `element.click()` after that scroll, so this differs
 * from it only by not moving the reader.
 */
async function collapseInPlace(app, id) {
  const selector = `${rowSelector(id)} button[aria-expanded="true"]`
  // Recorded so a result shows which case ran: with earlier Items released, the
  // header is close enough to the top for a centring click to reach it.
  app.result.pressureCollapse = await app.browser.execute((selector) => {
    const outer = document.querySelector('[data-slot="history-scroll"]')
    const button = document.querySelector(selector)
    return {
      residentItems: outer.querySelectorAll('[data-item-id]').length,
      headerFromContentTop: Math.round(
        button.getBoundingClientRect().top - outer.getBoundingClientRect().top + outer.scrollTop
      ),
      viewHeight: outer.clientHeight
    }
  }, selector)
  const placed = await until(async () => {
    const move = await app.browser.execute((selector) => {
      const outer = document.querySelector('[data-slot="history-scroll"]')
      const button = document.querySelector(selector)
      if (!outer || !button) return null
      const row = button.closest('[data-slot="tool-line"]')
      const move = row.getBoundingClientRect().top - outer.getBoundingClientRect().top - 8
      if (Math.abs(move) > 1) {
        outer.scrollTop += move
        outer.dispatchEvent(new Event('scroll'))
      }
      return move
    }, selector)
    if (move === null || Math.abs(move) > 1) return false
    // The header must stay put once settled: an earlier page arriving above would move it.
    const settled = await settledSample(
      app.browser,
      'output header position',
      (selector) => {
        const outer = document.querySelector('[data-slot="history-scroll"]')
        const button = document.querySelector(selector)
        if (!outer || !button) return null
        const box = button.getBoundingClientRect(),
          view = outer.getBoundingClientRect()
        const row = button.closest('[data-slot="tool-line"]')
        return {
          move: row.getBoundingClientRect().top - view.top - 8,
          inside: box.top >= view.top && box.bottom <= view.bottom
        }
      },
      [selector]
    )
    return settled.value !== null && Math.abs(settled.value.move) <= 1 && settled.value.inside
  }, 'output header rests inside the history view')
  assert.equal(placed, true)
  await app.browser.execute((selector) => document.querySelector(selector).click(), selector)
  await until(async () => !(await app.browser.$(selector).isExisting()), 'output collapsed where the reader pressed it')
}

async function comparisonWindow(app, id) {
  await app.browser.setWindowSize(1032, 650)
  for (let attempt = 0; attempt < 3; attempt++) {
    const width = await app.browser.$(rowSelector(id)).getSize('width')
    if (Math.abs(width - 688) <= 1) break
    const window = await app.browser.getWindowSize()
    await app.browser.setWindowSize(Math.round(window.width + 688 - width), window.height)
  }
  const width = await app.browser.$(rowSelector(id)).getSize('width')
  assert.ok(Math.abs(width - 688) <= 1, `actual ToolLine width ${width} matches the 688 px fixture`)
  app.result.comparisonWindow = await app.browser.getWindowSize()
  app.result.comparisonViewport = await app.browser.execute(() => ({ width: innerWidth, height: innerHeight }))
}

/** PH5/PH6: two full live outputs through actual lag, pressure, Retry and Stop. */
export async function historyPressure(app) {
  // Keep both inner outputs open while placing A outside the live-end threshold.
  // At a tall viewport these two capped panes can fit almost entirely on screen.
  await app.browser.setWindowSize(1280, 650)
  app.result.viewport = await app.browser.execute(() => ({ width: innerWidth, height: innerHeight }))
  const a = source(8 * MIB, 'A')
  const b = source(7 * MIB, 'B')
  const more = source((3 * MIB) / 2, 'MORE')
  app.result.pressureSources = [a, b, more].map((bytes) => ({ bytes: bytes.length, sha256: digest(bytes) }))
  await Promise.all([
    writeFile(join(app.workspace, 'pressure-a.txt'), a),
    writeFile(join(app.workspace, 'pressure-b.txt'), b.subarray(0, -1024)),
    writeFile(join(app.workspace, 'pressure-tail.txt'), b.subarray(-1024)),
    writeFile(join(app.workspace, 'pressure-more.txt'), more)
  ])
  await app.setup()
  await app.gate('pressure-output')
  await app.send('Keep both pressure command outputs open while reading and recovering.')
  await until(
    async () => (await peer(app)).some((event) => event.stage === 'pressure-source-emitted'),
    'both real command streams emitted',
    90000
  )
  await app.partial()
  await app.expandWork()
  const ids = await until(async () => {
    const found = await app.browser.execute(() => {
      const lines = [...document.querySelectorAll('[data-slot="tool-line"]')]
      const id = (title) =>
        lines.find((line) => line.textContent.includes(title))?.closest('[data-item-id]')?.dataset.itemId
      return { a: id('scripts/pressure-a.sh'), b: id('scripts/pressure-b.sh') }
    })
    return found.a && found.b ? found : false
  }, 'both actual pressure command headers')
  await transport(app, 'read_history_text', 'B fixed output ')
  try {
    for (const id of [ids.a, ids.b]) {
      const button = app.browser.$(`${rowSelector(id)} button[aria-expanded]`)
      if ((await button.getAttribute('aria-expanded')) === 'false') await button.click()
    }
    await until(
      async () => (await app.browser.execute(() => window.__pagedAcceptance.held)) > 0,
      'the first live B page is in flight'
    )
    await app.gate('pressure-tail')
    await until(
      async () =>
        app.browser.execute(
          (id, size) => {
            const output = window.__BYTEBITE_CODE_HISTORY_METRICS__().displayed?.activeOutputs.find((o) => o.id === id)
            return output?.byteLength === String(size)
          },
          ids.b,
          b.length
        ),
      'the B append reached the renderer before releasing its first page'
    )
    const earlyCopy = app.browser.$(`${rowSelector(ids.b)} button[aria-label="Copy output"]`)
    assert.ok(!(await earlyCopy.isExisting()) || !(await earlyCopy.isEnabled()), 'an incomplete B cannot be copied')
    await release(app)
    await until(
      async () =>
        await app.browser.execute(
          (ids, sizes) => {
            const pre = (id) => document.querySelector(`[data-item-id="${id}"] [data-slot="tool-line"] pre.max-h-64`)
            return (
              new TextEncoder().encode(pre(ids.a)?.textContent ?? '').length === sizes.a &&
              new TextEncoder().encode(pre(ids.b)?.textContent ?? '').length === sizes.b
            )
          },
          ids,
          { a: a.length, b: b.length }
        ),
      'both complete live bodies are displayed',
      90000
    )
    await ready(app)
    const beforeMetrics = await historyMetrics(app, 'pressure-two-ready')
    assert.ok(beforeMetrics.bytes >= 15 * MIB, 'both actual bodies are charged to the shared cache')
    await exactCopy(app, app.browser.$(`${rowSelector(ids.a)} button[aria-label="Copy output"]`), a.toString('utf8'))
    await exactCopy(app, app.browser.$(`${rowSelector(ids.b)} button[aria-label="Copy output"]`), b.toString('utf8'))
    const refs = await app.browser.execute(() => {
      const reads = window.__pagedAcceptance.reads.filter((r) => r.command === 'read_history_text')
      const find = (name) => reads.findLast((r) => r.text?.includes(`${name} fixed output `))?.textRef
      const b = find('B')
      const starts = reads.filter((r) => r.textRef?.id === b?.id).map((r) => r.startByte)
      return { a: find('A'), b, starts, count: window.__pagedAcceptance.reads.length }
    })
    assert.ok(refs.a?.id && refs.b?.id && refs.a.id !== refs.b.id, 'both exact read references observed')
    assert.equal(refs.starts[0], '512', 'skip the inline preview')
    assert.equal(new Set(refs.starts).size, refs.starts.length, 'an append did not restart the first B page')
    app.result.assertions.push(
      'A live 7 MiB command read advanced across a delayed page and an intervening append. Copy was exact and every page offset was read once.'
    )
    await app.browser.execute((ids) => {
      const row = (id) => document.querySelector(`[data-item-id="${id}"] [data-slot="tool-line"]`)
      const outer = document.querySelector('[data-slot="history-scroll"]')
      window.__pressureA = row(ids.a).querySelector('pre.max-h-64')
      window.__pressureB = row(ids.b).querySelector('pre.max-h-64')
      window.__pressureA.scrollTop = 160
      window.__pressureB.scrollTop = 240
      outer.scrollTop +=
        row(ids.a).closest('[data-item-id]').getBoundingClientRect().top - outer.getBoundingClientRect().top + 8
      outer.dispatchEvent(new Event('scroll'))
    }, ids)
    const before = await position(app)
    assert.equal(before.id, ids.a, 'reader is anchored at output A')
    app.result.pressureReading = await app.browser.execute(() => {
      const outer = document.querySelector('[data-slot="history-scroll"]')
      return { top: outer.scrollTop, remaining: outer.scrollHeight - outer.scrollTop - outer.clientHeight }
    })
    assert.ok(app.result.pressureReading.remaining > 48, 'reader is away from the live following threshold')
    const inner = await app.browser.execute(() => ({
      a: window.__pressureA.scrollTop,
      b: window.__pressureB.scrollTop
    }))
    assert.ok(inner.a > 0 && inner.b > 0, 'both inner outputs have a reading position')
    await stable(app, before)
    await writeFile(join(app.control, 'pause-renderer-events'), 'pause\n')
    // Wake the real idle receiver before waiting for its next-loop pause.
    await app.gate('burst')
    await until(async () => {
      try {
        return (await readFile(join(app.control, 'renderer-paused'), 'utf8')).includes('paused')
      } catch {
        return false
      }
    }, 'real renderer receiver paused')
    await until(
      async () => (await peer(app)).some((event) => event.stage === 'burst-emitted'),
      'real 600-fragment provider burst'
    )
    await rm(join(app.control, 'pause-renderer-events'))
    await until(async () => {
      try {
        return (await readFile(join(app.control, 'renderer-resync.jsonl'), 'utf8')).includes('resyncRequired')
      } catch {
        return false
      }
    }, 'real host receiver lag forces resync')
    await until(
      async () =>
        await app.browser.execute(
          () =>
            window.__pagedAcceptance.reads.some((r) => r.command === 'connect') &&
            !window.__BYTEBITE_CODE_HISTORY_METRICS__().frozen
        ),
      'real replacement renderer reconnected',
      90000
    )
    await ready(app)
    await stable(app, before)
    const after = await app.browser.execute(
      (ids, inner) => {
        const output = (id) => document.querySelector(`[data-item-id="${id}"] [data-slot="tool-line"] pre.max-h-64`)
        return {
          sameA: window.__pressureA === output(ids.a),
          sameB: window.__pressureB === output(ids.b),
          a: output(ids.a)?.scrollTop,
          b: output(ids.b)?.scrollTop,
          expected: inner
        }
      },
      ids,
      inner
    )
    assert.ok(after.sameA && after.sameB, `both open output nodes remain mounted: ${JSON.stringify(after)}`)
    assert.equal(after.a, inner.a)
    assert.equal(after.b, inner.b)
    const rereads = await app.browser.execute(
      (refs) =>
        window.__pagedAcceptance.reads
          .slice(refs.count)
          .filter(
            (r) =>
              r.command === 'read_history_text' &&
              [refs.a, refs.b].some((ref) => r.textRef?.id === ref.id && r.textRef?.revision === ref.revision)
          ),
      refs
    )
    assert.deepEqual(rereads, [], 'unchanged full bodies are transferred without new text reads')
    await historyMetrics(app, 'pressure-resynced')
    await app.appearance('pressure-resynced')

    await app.gate('pressure-more')
    await until(
      async () => (await peer(app)).some((event) => event.stage === 'pressure-more-emitted'),
      'extra real B output emitted',
      90000
    )
    await until(
      async () =>
        await app.browser.execute((id) => {
          const output = window
            .__BYTEBITE_CODE_HISTORY_METRICS__()
            .displayed?.activeOutputs.find((output) => output.id === id)
          return output?.byteLength === '8388608' && output.droppedBytes === 524288
        }, ids.b),
      'actual retained B descriptor processed the final trim',
      90000
    )
    const bRow = app.browser.$(rowSelector(ids.b))
    await until(
      async () => {
        const status = bRow.$('[data-slot="history-content"]')
        return (await status.isExisting()) && (await status.getText()).includes('Retry')
      },
      'B reports local retained-window failure while both bodies remain open',
      90000
    )
    const stale = await app.browser.executeAsync((id, done) => {
      const line = document.querySelector(`[data-item-id="${id}"] [data-slot="tool-line"]`)
      const pre = line?.querySelector('pre.max-h-64')
      if (!pre) return done(null)
      const content = pre.textContent
      const marker = content.match(/^\[Output truncated: (\d+) bytes dropped\]\n/)
      const body = marker ? content.slice(marker[0].length) : content
      const bytes = new TextEncoder().encode(content)
      crypto.subtle.digest('SHA-256', bytes).then((hash) =>
        done({
          digest: [...new Uint8Array(hash)].map((n) => n.toString(16).padStart(2, '0')).join(''),
          bodyBytes: new TextEncoder().encode(body).length,
          dropped: marker ? Number(marker[1]) : 0,
          marker: marker?.[0] ?? '',
          status: line.querySelector('[data-slot="history-content"]')?.textContent
        })
      )
    }, ids.b)
    assert.ok(stale && stale.bodyBytes >= b.length, 'previous complete validated B remains visible')
    const all = Buffer.concat([b, more])
    const expectedPrevious = Buffer.concat([
      Buffer.from(stale.marker),
      all.subarray(stale.dropped, stale.dropped + stale.bodyBytes)
    ])
    assert.equal(
      stale.digest,
      digest(expectedPrevious),
      'loss marker and displayed body describe the same accepted revision'
    )
    const copy = bRow.$('button[aria-label="Copy output"]')
    assert.ok(!(await copy.isExisting()) || !(await copy.isEnabled()), 'stale output cannot be copied as current')
    await historyMetrics(app, 'pressure-honest-failure')
    await bRow.scrollIntoView({ block: 'center' })
    app.result.pressureAnimations = await app.browser.execute(() =>
      document.getAnimations().map((animation) => ({
        state: animation.playState,
        infinite: animation.effect?.getTiming().iterations === Infinity,
        duration: animation.effect?.getTiming().duration,
        target: animation.effect?.target?.getAttribute('class')
      }))
    )
    await captureOutput(app, ids.b, 'pressure-retained-retry', 'Retry')
    await comparisonWindow(app, ids.b)
    await captureOutput(app, ids.b, 'pressure-retained-retry-matched', 'Retry')
    await app.browser.setWindowSize(760, 650)
    await captureOutput(app, ids.b, 'pressure-retained-retry-narrow', 'Retry')
    await app.browser.setWindowSize(app.result.comparisonWindow.width, app.result.comparisonWindow.height)
    await collapseInPlace(app, ids.a)
    await app.browser.execute((id) => window.__pagedAcceptance.arm('read_history_text', id), refs.b.id)
    await bRow.$('[data-slot="history-content"]').$('button=Retry').click()
    await until(
      async () => (await app.browser.execute(() => window.__pagedAcceptance.held)) > 0,
      'real B retry response held',
      90000
    )
    await captureOutput(app, ids.b, 'pressure-refreshing-matched', 'Loading content…')
    await release(app)
    const dropped = all.length - 8 * MIB
    const expected = `[Output truncated: ${dropped} bytes dropped]\n` + all.subarray(dropped).toString('utf8')
    await until(
      async () => {
        const status = bRow.$('[data-slot="history-content"]')
        if (await status.isExisting()) return false
        return await bRow.$('button[aria-label="Copy output"]').isEnabled()
      },
      'B retry completes after A is released',
      90000
    )
    await exactCopy(app, bRow.$('button[aria-label="Copy output"]'), expected)
    await historyMetrics(app, 'pressure-retry-ready')
    await captureOutput(app, ids.b, 'pressure-retry-ready-matched')
    await app.browser.setWindowSize(1280, 650)
    await captureOutput(app, ids.b, 'pressure-retry-ready')
    await app.browser.setWindowSize(760, 650)
    app.result.narrowViewport = await app.browser.execute(() => ({ width: innerWidth, height: innerHeight }))
    await bRow.$('pre.max-h-64').scrollIntoView({ block: 'center' })
    await until(
      async () =>
        await app.browser.execute((id) => {
          const row = document.querySelector(`[data-item-id="${id}"] [data-slot="tool-line"]`)
          const pre = row?.querySelector('pre.max-h-64')?.getBoundingClientRect()
          const copy = row
            ?.querySelector('button[aria-label="Copy output"],button[aria-label="Copied"]')
            ?.getBoundingClientRect()
          const viewport = document.querySelector('[data-slot="history-scroll"]').getBoundingClientRect()
          return (
            pre &&
            copy &&
            pre.bottom > viewport.top &&
            pre.top < viewport.bottom &&
            copy.top >= viewport.top &&
            copy.bottom <= viewport.bottom
          )
        }, ids.b),
      'narrow ready output and Copy are actually visible'
    )
    await captureOutput(app, ids.b, 'pressure-retry-narrow')
    await app.browser.$('button[aria-label="Stop the agent"]').click()
    await app.gate('interrupt-terminal')
    await app.terminal('interrupted', { expand: false })
    assert.equal(await app.browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), false)
    app.result.assertions.push(
      'Two full live outputs survive actual host lag with both inner nodes and positions intact, without rereads; genuine shared-budget pressure reports an honest prior body and disabled Copy, then Retry after release restores the exact capped tail and dropped-byte notice; Stop remains usable.'
    )
  } finally {
    await rm(join(app.control, 'pause-renderer-events'), { force: true })
    await finishTransport(app)
  }
}

/** Matched fixture captures run after resource sampling and restore the application URL. */
export async function historyPressureFixtures(app) {
  const browser = app.browser
  const originalUrl = await browser.getUrl()
  const originalWindow = await browser.getWindowSize()
  const comparison = app.result.comparisonWindow
  assert.ok(comparison && app.result.comparisonViewport, 'core pressure capture established a comparison viewport')
  app.result.pressureFixtureNote =
    'Pending fixture output is fixed sample text and differs from the real pressure source; these captures do not establish owner-approved exact pixels.'
  app.result.pressureFixtureRects = {}
  try {
    await browser.setWindowSize(comparison.width, comparison.height)
    for (const [state, label, status] of [
      ['commandOutputRetainedRetry', 'retained-retry', 'Retry'],
      ['commandOutputRefreshing', 'refreshing', 'Loading content…'],
      ['commandOutputRetainedReady', 'retained-ready', '']
    ]) {
      const url = new URL('/fixtures.html', originalUrl)
      url.search = new URLSearchParams({
        file: 'components/session-timeline/command-output',
        state,
        bare: '1',
        motion: 'reduced'
      }).toString()
      await browser.url(url.href)
      await browser.$('[data-fixture-state="ready"] [data-fixture-root]').waitForExist({ timeout: 15000 })
      const rects = await until(
        async () =>
          await browser.execute((status) => {
            const row = document.querySelector('[data-fixture-root] [data-slot="tool-line"]')
            const pre = row?.querySelector('pre.max-h-64')
            const copy = row?.querySelector('button[aria-label="Copy output"]')
            const statusNode = row?.querySelector('[data-slot="history-content"]')
            if (!row || !pre || !copy || !pre.textContent.includes('Previously loaded output line 20')) return null
            if (status && !statusNode?.textContent.includes(status)) return null
            if (!status && statusNode) return null
            pre.scrollTop = 0
            const rect = (node) => {
              if (!node) return null
              const box = node.getBoundingClientRect()
              return {
                top: box.top,
                bottom: box.bottom,
                left: box.left,
                right: box.right,
                width: box.width,
                height: box.height
              }
            }
            return {
              row: rect(row),
              pre: rect(pre),
              copy: rect(copy),
              status: rect(statusNode),
              disabled: copy.disabled,
              innerTop: pre.scrollTop,
              viewport: { width: innerWidth, height: innerHeight }
            }
          }, status),
        `fixture ${state} rendered`
      )
      assert.ok(Math.abs(rects.row.width - 688) <= 1, `${state}: 688 px ToolLine`)
      assert.deepEqual(rects.viewport, app.result.comparisonViewport, `${state}: same inner viewport as native`)
      assert.equal(rects.innerTop, 0)
      assert.equal(rects.disabled, !!status)
      for (const rect of [rects.pre, rects.copy, ...(status ? [rects.status] : [])])
        assert.ok(
          rect &&
            rect.top >= 0 &&
            rect.bottom <= rects.viewport.height &&
            rect.left >= 0 &&
            rect.right <= rects.viewport.width,
          `${state}: comparison regions are visible`
        )
      app.result.pressureFixtureRects[state] = rects
      await app.appearance(`pressure-fixture-${label}`)
    }
  } finally {
    await browser.setWindowSize(originalWindow.width, originalWindow.height)
    await browser.url(originalUrl)
    await browser.$('[data-engine-ready="true"]').waitForExist({ timeout: 15000 })
  }
}
