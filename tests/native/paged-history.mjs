import assert from 'node:assert/strict'
import { readClipboard, readClipboardText, writeClipboard } from './os-clipboard.mjs'
import { randomUUID } from 'node:crypto'
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { revealSessions, until } from './codex-app.mjs'
import { copyFileDiff } from './file-diff.mjs'
import { crash, inspect, passiveStartup, currentHistorySchema } from './durable-history.mjs'
import { gateRead, releaseRead, clearRead } from './history-read-retry.mjs'
import { settledSample } from './layout-settling.mjs'

const scroll = '[data-slot="history-scroll"]'
export { ready, peer, position, stable, transport, release, finishTransport, exactCopy }
const card = '[data-slot="file-change-card"][data-file-path$="paging.txt"]'
const ready = (app) =>
  until(async () => !(await app.browser.$$('[data-slot="history-content"]')).length, 'all mounted content loaded')
const lastStatus = async (app) => (await app.browser.$$('[data-turn-status]')).at(-1).getAttribute('data-turn-status')
const peer = async (app) => (await readFile(join(app.control, 'peer.jsonl'), 'utf8')).trim().split('\n').map(JSON.parse)
const traffic = async (app) =>
  (await app.records())
    .filter(
      (r) =>
        r.direction === 'out' &&
        [
          'initialize',
          'model/list',
          'account/read',
          'config/read',
          'thread/start',
          'thread/resume',
          'turn/start'
        ].includes(r.message.method)
    )
    .map((r) => r.message.method)

async function completed(app, prompt) {
  const before = (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/start').length
  await app.send(prompt)
  await until(
    async () =>
      (await lastStatus(app)) === 'completed' &&
      (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/start').length ===
        before + 1,
    'completed UI Turn',
    45000
  )
}

async function saved(app, id) {
  await app.newSession()
  await app.browser.$(`[data-session-row-id="${id}"] [role="button"]`).click()
  // At least the latest three: older Turns load by themselves while the view is not filled (GEN-159).
  await until(async () => (await app.browser.$$('[data-turn-status]')).length >= 3, 'latest three saved Turns')
  await ready(app)
}

export async function historyMetrics(app, label) {
  const value = await app.browser.execute(() => ({
    ...window.__BYTEBITE_CODE_HISTORY_METRICS__(),
    nodes: document.querySelectorAll('[data-slot="history-scroll"] *').length,
    mountedItems: document.querySelectorAll('[data-slot="history-scroll"] [data-item-id]').length,
    top: document.querySelector('[data-slot="history-scroll"]')?.scrollTop
  }))
  assert.ok(value.bytes <= 16 * 1024 * 1024 && value.entries <= 1000, 'actual shared historical cache stays bounded')
  assert.ok(value.pendingReads <= 4)
  assert.ok((value.constructionSlots ?? 0) <= 1, 'at most one bounded replacement is under construction')
  app.result.historyMetrics ??= []
  app.result.historyMetrics.push({ label, ...value })
  return value
}

async function position(app, top, selector = '[data-item-id]') {
  return app.browser.execute(
    (top, selector) => {
      const el = document.querySelector('[data-slot="history-scroll"]')
      if (top !== null) {
        el.scrollTop = top
        el.dispatchEvent(new Event('scroll'))
      }
      const edge = el.getBoundingClientRect().top
      const item = [...el.querySelectorAll(selector)].find((r) => {
        const box = r.getBoundingClientRect()
        return box.height > 0 && box.bottom > edge && box.top < el.getBoundingClientRect().bottom
      })
      return { id: item?.dataset.itemId, offset: item ? item.getBoundingClientRect().top - edge : null }
    },
    top ?? null,
    selector
  )
}

/** The reading anchor settles back at its offset; a frame before ResizeObserver can still show it moving. */
async function stable(app, expected) {
  const settled = await settledSample(
    app.browser,
    `reading anchor ${expected.id}`,
    (id) => {
      const el = document.querySelector('[data-slot="history-scroll"]')
      const row = [...el.querySelectorAll('[data-item-id]')].find((r) => r.dataset.itemId === id)
      return row ? row.getBoundingClientRect().top - el.getBoundingClientRect().top : null
    },
    [expected.id]
  )
  const record = { expected, offset: settled.value, samples: settled.samples, settledAfterMs: settled.elapsedMs }
  app.result.anchors ??= []
  app.result.anchors.push(record)
  assert.ok(
    settled.value !== null && Math.abs(settled.value - expected.offset) <= 2,
    `anchor ${JSON.stringify(record)}`
  )
}

/** Finish the wheel's own movement before measuring layout-induced movement. */
async function settledScroll(app) {
  return settledSample(
    app.browser,
    'history scroll position (reader movement stops)',
    () => document.querySelector('[data-slot="history-scroll"]').scrollTop,
    [],
    // Four unchanged frame-to-frame steps, as before; no anchor offset is decided here.
    { frames: 5, quietMs: 50 }
  )
}

// Only scheduling changes: actual requests and unmodified responses remain real.
async function transport(app, gateCommand, match = '') {
  await app.browser.execute(
    (gateCommand, match) => {
      const original = window.fetch
      const commands = ['read_session_history', 'read_turn_items', 'read_history_text', 'read_item_changes', 'connect']
      const urls = new Map(commands.map((c) => [window.__TAURI_INTERNALS__.convertFileSrc(c, 'ipc'), c]))
      let release
      const gate = new Promise((r) => {
        release = r
      })
      const state = { original, release, gate, gateCommand, match, held: 0, released: false, reads: [] }
      state.arm = (command, text = '') => {
        state.gateCommand = command
        state.match = text
        state.held = 0
        state.released = false
        state.gate = new Promise((resolve) => {
          state.release = resolve
        })
      }
      window.__pagedAcceptance = state
      window.fetch = async function (...args) {
        const response = await original.apply(this, args)
        const command = urls.get(String(args[0]))
        if (command) {
          const data = await response.clone().json()
          const encoded = JSON.stringify(data)
          state.reads.push({
            command,
            bytes: new TextEncoder().encode(encoded).length,
            sequence: data.sequence,
            parentId: data.parentId,
            hasOlder: data.hasOlder,
            hasNewer: data.hasNewer,
            entries: data.entries?.map((r) => ({ id: r.id, position: r.position })),
            textRef: data.textRef,
            startByte: data.startByte,
            text: typeof data.text === 'string' ? data.text.slice(0, 150) : undefined
          })
          if (command === state.gateCommand && (!state.match || encoded.includes(state.match)) && !state.released) {
            state.held++
            await state.gate
          }
        }
        return response
      }
    },
    gateCommand,
    match
  )
}

async function release(app) {
  await app.browser.execute(() => {
    window.__pagedAcceptance.released = true
    window.__pagedAcceptance.release()
  })
}
async function finishTransport(app) {
  app.result.layoutTrace = await app.browser.execute(() => window.__BYTEBITE_CODE_SCROLL_TRACE__)
  const result = await app.browser.execute(() => {
    const s = window.__pagedAcceptance
    s.release()
    window.fetch = s.original
    delete window.__pagedAcceptance
    return { held: s.held, reads: s.reads }
  })
  app.result.transport ??= []
  app.result.transport.push(result)
  return result
}

async function exactCopy(app, button, expected) {
  const options = { maxBuffer: 32 * 1024 * 1024 }
  const previous = readClipboard(options)
  try {
    await button.scrollIntoView({ block: 'center' })
    await button.click()
    await until(async () => (await button.getAttribute('aria-label')) === 'Copied', 'copy confirmation')
    assert.equal(readClipboardText(options), expected)
  } finally {
    writeClipboard(previous, options)
  }
}

async function diffAtEnd(app, revision) {
  await until(async () => {
    const probe = await app.browser.executeAsync((revision, done) => {
      const body = document.querySelector('[data-slot="file-change-card"] [data-slot="diff-lines"]')
      const viewport = body?.firstElementChild
      if (!viewport) return done({ found: false })
      viewport.scrollTop = viewport.scrollHeight
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          const rows = [
            ...(body.querySelector('diffs-container')?.shadowRoot?.querySelectorAll('[data-line]') ?? [])
          ].map((r) => r.textContent)
          done({
            found: rows.some((r) => r.includes(`revision ${revision}`)),
            top: viewport.scrollTop,
            height: viewport.clientHeight,
            total: viewport.scrollHeight,
            rows: rows.slice(-3)
          })
        })
      )
    }, revision)
    app.result.diffViewport = probe
    return probe.found
  }, `Pierre revision ${revision} at the end`)
}

/** PH4: one mounted provider card, two revisions and a genuinely stale response. */
export async function historyDiffRevisions(app) {
  await app.setup()
  await app.gate('live-diff')
  await app.send('Keep this real file-change card open while its diff changes.')
  await app.partial()
  await app.expandWork()
  await ready(app)
  await app.browser.$(`${card} button[aria-expanded="false"]`).click()
  await diffAtEnd(app, 0)
  await app.browser.execute(() => {
    window.__originalPagingCard = document.querySelector('[data-slot="file-change-card"][data-file-path$="paging.txt"]')
  })
  await app.appearance('diff-revision-zero')
  await transport(app, 'read_item_changes', 'revision 1')
  try {
    await app.gate('diff-next')
    await until(
      async () => (await app.browser.execute(() => window.__pagedAcceptance.held)) > 0,
      'real revision-one response held'
    )
    app.result.cardWhilePending = await app.browser.execute(() => ({
      same:
        window.__originalPagingCard ===
        document.querySelector('[data-slot="file-change-card"][data-file-path$="paging.txt"]'),
      expanded: document
        .querySelector('[data-slot="file-change-card"][data-file-path$="paging.txt"] button[aria-expanded]')
        ?.getAttribute('aria-expanded')
    }))
    await app.appearance('diff-revision-one-pending')
    assert.equal(app.result.cardWhilePending.same, true, 'accepted card stays mounted while its new page is pending')
    assert.equal(app.result.cardWhilePending.expanded, 'true')
    await app.gate('diff-last')
    await diffAtEnd(app, 2)
    await release(app)
    await ready(app)
    assert.equal(
      await app.browser.execute(
        () =>
          window.__originalPagingCard ===
          document.querySelector('[data-slot="file-change-card"][data-file-path$="paging.txt"]')
      ),
      true,
      'same card survives all revisions'
    )
    assert.equal(await app.browser.$(`${card} button[aria-expanded]`).getAttribute('aria-expanded'), 'true')
    const expected = Array.from({ length: 180 }, (_, i) => `-old ${i}\n+revision 2 row ${i} 🙂`).join('\n')
    await copyFileDiff(app, 0, expected)
    await app.appearance('diff-revision-two')
    await historyMetrics(app, 'revised-card')
  } finally {
    await finishTransport(app)
  }
  await app.gate('continue')
  await app.terminal('completed')
  app.result.assertions.push(
    'Same expanded Pierre card survives delayed file descriptors and two real provider replacements; late revision one cannot overwrite two; whole newest diff copies exactly.'
  )
}

/** PH4/PH5/PH6: real host receiver lag, bounded reconnection and current approval. */
export async function historyResync(app) {
  await app.setup()
  await app.gate('continue')
  for (let i = 0; i < 5; i++)
    await completed(app, `Saved history message ${i}. ` + 'Keep the reading position. '.repeat(30))
  const id = (await app.identity()).session
  await saved(app, id)
  await rm(join(app.control, 'continue'))
  const command = `python3 - <<'PY'
${'print("Inspect saved history 🙂")\n'.repeat(32)}# END_OF_FULL_SUBJECT
PY`
  await writeFile(join(app.workspace, 'paging-approval-command.txt'), command)
  await app.send('Request approval while I read older saved history.')
  await until(async () => (await lastStatus(app)) === 'working', 'current work before its approval')
  await position(app, 0)
  // The top edge reads the older Turns by itself; content readiness alone can pass before that read lands.
  await until(
    async () => !(await app.browser.$$('[data-slot="history-edge"]')).length,
    'older saved Turns read to the start'
  )
  await ready(app)
  const before = await position(app, 20)
  const beforeTraffic = await traffic(app)
  await transport(app, 'read_history_text')
  try {
    await writeFile(join(app.control, 'pause-renderer-events'), 'pause\n')
    await app.gate('burst')
    await until(async () => {
      try {
        return (await readFile(join(app.control, 'renderer-paused'), 'utf8')).includes('paused')
      } catch {
        return false
      }
    }, 'real host receiver paused')
    await app.gate('paging-approval')
    await until(
      async () => (await peer(app)).some((r) => r.stage === 'burst-emitted'),
      '600 real provider fragments emitted'
    )
    await until(
      async () => (await peer(app)).some((r) => r.stage === 'approval'),
      'real approval emitted during receiver lag'
    )
    await rm(join(app.control, 'pause-renderer-events'))
    await until(async () => {
      try {
        return (
          JSON.parse((await readFile(join(app.control, 'renderer-resync.jsonl'), 'utf8')).trim().split('\n').at(-1))
            .dropped > 0
        )
      } catch {
        return false
      }
    }, 'real broadcast Lagged emitted resyncRequired')
    await until(
      async () => await app.browser.execute(() => window.__pagedAcceptance.reads.some((r) => r.command === 'connect')),
      'real reconnect snapshot'
    )
    await release(app)
    await ready(app)
    await stable(app, before)
    const approval = app.browser.$('[aria-label="Approval request"]')
    assert.ok(
      (await approval.getText()).includes('END_OF_FULL_SUBJECT'),
      'full current subject survives bounded resync'
    )
    assert.equal((await app.browser.$$('[aria-label="Approval request"]')).length, 1)
    assert.deepEqual(await traffic(app), beforeTraffic, 'resync and history reads create no provider/version traffic')
    await app.appearance('resynced-old-reading-approval')
    await approval.$('button[aria-label="Run once"]').click()
    await until(
      async () => (await peer(app)).filter((r) => r.stage === 'answer').length === 1,
      'one native approval answer'
    )
    await app.gate('resolution')
    await until(
      async () => !(await app.browser.$('[aria-label="Approval request"]').isExisting()),
      'resolved approval is no longer actionable'
    )
    await historyMetrics(app, 'resynced')
  } finally {
    await rm(join(app.control, 'pause-renderer-events'), { force: true })
    await finishTransport(app)
  }
  await app.gate('continue')
  await until(async () => (await lastStatus(app)) === 'completed', 'current Turn completed')
  for (const flag of ['continue', 'resolution', 'paging-approval', 'burst'])
    await rm(join(app.control, flag), { force: true })
  await app.send('A same-conversation follow-up after gap recovery')
  await until(
    async () =>
      (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/start').length === 7,
    'one same-conversation follow-up'
  )
  await app.browser.$('button[aria-label="Stop the agent"]').waitForEnabled()
  await app.browser.$('button[aria-label="Stop the agent"]').click()
  await app.gate('interrupt-terminal')
  await until(
    async () =>
      (await app.browser.execute(() => window.__BYTEBITE_CODE_HISTORY_METRICS__())).controlStatus === 'interrupted' &&
      (await app.browser.$('button[aria-label="Send"]').isExisting()),
    'Stop targets current Turn while old history stays visible'
  )
  assert.equal(await app.browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), false)
  const turn = (await app.browser.$$('[data-turn-status="completed"]')).at(-1)
  const bar = turn.$('[data-slot="turn-line"]')
  assert.equal(await bar.getAttribute('aria-expanded'), 'false')
  const receipt = turn.$('[data-slot="request-receipt"]')
  assert.equal(await receipt.isExisting(), false, 'the completed Turn folds its approval')
  await bar.scrollIntoView({ block: 'center' })
  await app.appearance('approval-folded')
  await bar.click()
  await receipt.waitForDisplayed()
  await receipt.scrollIntoView({ block: 'center' })
  await app.appearance('approval-preview')
  const toggle = receipt.$('button[aria-expanded]')
  assert.equal(await toggle.getAttribute('aria-expanded'), 'false')
  const folded = (await receipt.getSize()).height
  assert.ok(folded < 160, 'a long approval leaves a compact receipt')
  assert.match(await receipt.getText(), /Run once/)
  await toggle.click()
  assert.equal(await toggle.getAttribute('aria-expanded'), 'true')
  assert.equal(await receipt.$('pre').getProperty('textContent'), command)
  assert.ok((await receipt.getSize()).height > folded)
  await app.appearance('approval-full')
  await toggle.click()
  assert.equal((await receipt.getSize()).height, folded)
  assert.equal((await peer(app)).filter((r) => r.stage === 'answer').length, 1)
  const origin = await app.browser.getUrl()
  try {
    await app.browser.url(
      new URL(
        '/fixtures.html?file=components/session-requests/request-timeline&state=longApprovalReceipt&bare=1&motion=reduced',
        origin
      ).href
    )
    await app.browser.$('[data-fixture-state="ready"]').waitForExist()
    const disclosure = app.browser.$('[data-slot="request-receipt"] button[aria-expanded]')
    await disclosure.waitForDisplayed()
    await app.appearance('approval-preview-fixture')
    await disclosure.click()
    await app.appearance('approval-full-fixture')
  } finally {
    await app.browser.url(origin)
    await app.browser.$('[data-engine-ready="true"]').waitForExist()
  }
  app.result.assertions.push(
    'Actual host broadcast lag emits resyncRequired; a real reconnect restores the old reading anchor/current full approval; answer once, no extra provider probes/resume, and current follow-up Stop remain correct.'
  )
}

/**
 * The tracked browse store, written by the production HistoryStore, rebuilt as
 * this case's store. Its long Turn's Item identities are read in stored order
 * before the app opens it.
 */
export async function prepareLargeHistory(app) {
  await mkdir(app.dataDir, { recursive: true })
  const db = new DatabaseSync(join(app.dataDir, 'history.sqlite3'))
  try {
    db.exec(await readFile(resolve('tests/fixtures/paged-history/browse-v8.sql'), 'utf8'))
    app.largeHistory = {
      orderedItemIds: db
        .prepare("SELECT id FROM paging_items WHERE session_id='session-1' AND turn_id='turn-4' ORDER BY position")
        .all()
        .map((row) => row.id)
    }
  } finally {
    db.close()
  }
}

/** PH1/PH2/PH3: real 41-Session startup and nested bounded traversal. */
export async function historyTraversal(app) {
  await until(async () => {
    await revealSessions(app.browser)
    return (await app.browser.$$('[data-session-row-id]')).length === 41
  }, '41 real saved Session summaries')
  await passiveStartup(app, [])
  const baseline = await traffic(app)
  await transport(app)
  try {
    await app.browser.$('[data-session-row-id="session-1"] [role="button"]').click()
    await until(async () => (await app.browser.$$('[data-turn-status]')).length === 3, 'bounded long-Session selection')
    await ready(app)
    const turn = app.browser.$('[data-turn-id="turn-4"]')
    await turn.$('[data-slot="turn-line"][aria-expanded="false"]').click()
    await ready(app)
    await historyMetrics(app, 'huge-turn-first-page')
    const expected = app.largeHistory.orderedItemIds
    const boundary = () =>
      app.browser.execute(() =>
        window
          .__BYTEBITE_CODE_HISTORY_METRICS__()
          .displayed.collections.find((p) => p.kind === 'items:all' && p.parentId === 'turn-4')
      )
    for (let traversal = 0; traversal < 2; traversal++) {
      for (const direction of ['after', 'before']) {
        for (let page = 0; page < 50; page++) {
          const edge = await boundary()
          if (!(direction === 'after' ? edge.hasNewer : edge.hasOlder)) break
          const reads = await app.browser.execute(
            () =>
              window.__pagedAcceptance.reads.filter((r) => r.command === 'read_turn_items' && r.parentId === 'turn-4')
                .length
          )
          const fence = traversal === 0 && page === 0
          if (fence) await app.browser.execute(() => window.__pagedAcceptance.arm('read_turn_items'))
          await app.browser.executeAsync((direction, done) => {
            const scroller = document.querySelector('[data-slot="history-scroll"]')
            const entries = [
              ...document.querySelectorAll('[data-turn-id="turn-4"] [data-slot="turn-line"] + div [data-item-id]')
            ].filter((e) => e.getBoundingClientRect().height > 0)
            const target = direction === 'after' ? entries.at(-1) : entries[0]
            const box = target.getBoundingClientRect(),
              view = scroller.getBoundingClientRect()
            scroller.scrollTop += direction === 'after' ? box.bottom - view.bottom + 80 : box.top - view.top - 80
            requestAnimationFrame(() =>
              requestAnimationFrame(() => {
                // A wheel at a reached edge exercises the real nested edge listener.
                scroller.dispatchEvent(
                  new WheelEvent('wheel', { deltaY: direction === 'after' ? 100 : -100, bubbles: true })
                )
                done()
              })
            )
          }, direction)
          let anchor
          if (fence) {
            await until(
              async () => (await app.browser.execute(() => window.__pagedAcceptance.held)) > 0,
              'unmodified nested page held'
            )
            await settledScroll(app)
            // GEN-107 holds the visible work entry below a nested prepend. The
            // Turn's opening message can also be visible, above the insertion.
            anchor =
              direction === 'before'
                ? await position(app, undefined, '[data-turn-id="turn-4"] [data-slot="turn-line"] + div [data-item-id]')
                : await position(app)
            assert.ok(anchor.id && expected.includes(anchor.id), 'the held page has a visible stored Item')
            await release(app)
          }
          await until(
            async () =>
              (await app.browser.execute(
                () =>
                  window.__pagedAcceptance.reads.filter(
                    (r) => r.command === 'read_turn_items' && r.parentId === 'turn-4'
                  ).length
              )) > reads,
            'next real nested page'
          )
          await ready(app)
          if (anchor) await stable(app, anchor)
          else await settledScroll(app)
          const ids = await app.browser.execute(() =>
            [...document.querySelectorAll('[data-slot="history-scroll"] [data-item-id]')].map((r) => r.dataset.itemId)
          )
          assert.equal(new Set(ids).size, ids.length, 'mounted Items have no duplicate identity')
          await historyMetrics(app, `traverse-${traversal}-${direction}-${page}`)
          if (page === 49) assert.fail('nested traversal did not reach its real boundary')
        }
      }
    }
    const pages = await app.browser.execute(() =>
      window.__pagedAcceptance.reads.filter((r) => r.command === 'read_turn_items' && r.parentId === 'turn-4')
    )
    const seen = new Set(pages.flatMap((p) => p.entries.map((r) => r.id)))
    assert.deepEqual([...seen].sort(), [...expected].sort(), 'all 2122 actual Item identities are reachable')
    for (const page of pages) {
      assert.ok(page.bytes <= 256 * 1024 && page.entries.length <= 100)
      assert.equal(new Set(page.entries.map((r) => r.id)).size, page.entries.length)
      assert.ok(page.entries.every((row, i) => i === 0 || row.position > page.entries[i - 1].position))
    }
    assert.deepEqual(await traffic(app), baseline, 'reading saved history causes zero additional provider traffic')
    await app.appearance('huge-turn-nested')
    await app.newSession()
    await until(
      async () => (await historyMetrics(app, 'draft-released')).bytes === 0,
      'history cache released after selecting draft'
    )
    app.result.reachedItemCount = seen.size
  } finally {
    await finishTransport(app)
  }
  app.result.assertions.push(
    'Real 41-Session/2122-Item prepared store opens bounded latest/nested pages with no provider traffic; repeated scrolling stays within cache/node budgets and leaving releases the cache.'
  )
}

/** A lagged receiver misses the archive event. The next active list alone cannot prove deletion. */
export async function historyArchiveGap(app) {
  await app.setup()
  await app.gate('continue')
  await completed(app, 'Archive me during the next reconnect')
  const id = (await app.identity()).session
  const dispatch = async (kind) => {
    const [receipt] = await app.browser.execute(
      async (command) => [await window.__TAURI_INTERNALS__.invoke('dispatch', { command })],
      { kind, commandId: randomUUID(), sessionId: id }
    )
    assert.equal(receipt.accepted, true, receipt.error)
  }
  const draft = 'Keep this unsent draft through restore 🙂'
  const field = () => app.browser.$('textarea[aria-label="Message"]')
  const row = () => app.browser.$(`[data-session-row-id="${id}"]`)
  await rm(join(app.control, 'continue'))
  await app.newSession()
  await app.send('Stream in the background')
  await until(async () => (await lastStatus(app)) === 'working', 'second Session streaming')
  const other = (await app.identity()).session
  await app.selectSession(id)
  await field().setValue(draft)
  const pause = join(app.control, 'pause-renderer-events')
  await writeFile(pause, 'pause\n')
  try {
    await app.gate('burst')
    await until(
      async () => (await readFile(join(app.control, 'renderer-paused'), 'utf8').catch(() => '')).includes('paused'),
      'receiver paused before archive'
    )
    await dispatch('archiveSession')
    assert.equal(await row().isExisting(), true)
    assert.equal(await field().getValue(), draft)
    await until(async () => (await peer(app)).some((r) => r.stage === 'burst-emitted'), 'real event backlog')
    await app.gate('continue')
    await until(
      () =>
        app.browser.execute(
          async (sessionId) =>
            (await window.__TAURI_INTERNALS__.invoke('read_session_control', { sessionId })).latestTurn.status ===
            'completed',
          other
        ),
      'host consumed the complete burst while the receiver was paused'
    )
  } finally {
    await rm(pause, { force: true })
  }
  await until(async () => !(await row().isExisting()), 'reconnect leaves the archived Session')
  const gap = JSON.parse((await readFile(join(app.control, 'renderer-resync.jsonl'), 'utf8')).trim().split('\n').at(-1))
  assert.ok(gap.dropped > 0)
  assert.equal(await field().getValue(), '', 'the new draft stays separate')
  await until(
    async () => (await app.browser.execute(() => window.__BYTEBITE_CODE_HISTORY_METRICS__().pendingReads)) === 0,
    'archive confirmation settled'
  )
  await dispatch('restoreSession')
  await row().waitForDisplayed()
  await app.selectSession(id)
  assert.equal(await field().getValue(), draft)
  app.result.assertions.push(`Archived across a gap of ${gap.dropped} events. Restored exactly the owning draft.`)
}

// The embedded WebDriver sends no pointerdown. Exercise the window's pointer listeners
// at actual WebKit layout coordinates, including cancellation and both origins.
async function tabGestures(app, a, b) {
  const ids = () =>
    app.browser.execute(() => [...document.querySelectorAll('[data-tab-id]')].map((t) => t.dataset.tabId))
  const drag = (selector, before, cancel = false) =>
    app.browser.execute(
      (selector, before, cancel) => {
        const source = document.querySelector(selector)
        const start = source.getBoundingClientRect()
        const tabs = document.querySelectorAll('[data-tab-id]')
        const end = (before ? tabs[0] : tabs[tabs.length - 1]).getBoundingClientRect()
        const send = (type, x, y) =>
          source.dispatchEvent(
            new PointerEvent(type, {
              bubbles: true,
              pointerId: 1,
              pointerType: 'mouse',
              isPrimary: true,
              button: 0,
              buttons: type === 'pointerup' ? 0 : 1,
              clientX: x,
              clientY: y
            })
          )
        send('pointerdown', start.left + 8, start.top + 8)
        const x = before ? end.left + 4 : end.right - 4
        send('pointermove', x, end.top + 8)
        if (cancel) window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
        send('pointerup', x, end.top + 8)
        source.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 }))
      },
      selector,
      before,
      cancel
    )
  const row = `[data-session-row-id="${a}"] [role="button"]`
  const selection = await app.browser.execute((selector) => {
    const style = (node) => getComputedStyle(node).webkitUserSelect || getComputedStyle(node).userSelect
    return [style(document.querySelector(selector)), style(document.querySelector('[data-slot="user-message"]'))]
  }, row)
  assert.equal(selection[0], 'none', 'sidebar labels cannot be swept into a text selection')
  assert.notEqual(selection[1], 'none', 'messages are still selectable')
  await drag(row, false, true)
  assert.deepEqual(await ids(), [b])
  await drag(row, false)
  await until(async () => (await ids()).length === 2, 'sidebar drop opens another tab')
  assert.deepEqual(await ids(), [b, a])
  await until(async () => await app.browser.$(`[data-session-id="${a}"]`).isExisting(), 'dropped Session shown')
  await ready(app)
  await drag(`[data-tab-id="${a}"] button`, true)
  assert.deepEqual(await ids(), [a, b])
  await drag(`[data-tab-id="${b}"] button`, true, true)
  assert.deepEqual(await ids(), [a, b])
  assert.equal((await app.identity()).session, a)
  const opened = await settledSample(app.browser, 'dropped Session rests at the latest reply', () => {
    const node = document.querySelector('[data-slot="history-scroll"]')
    return node.scrollHeight - node.clientHeight - node.scrollTop
  })
  assert.ok(opened.value <= 1, `opening without reader input stays at the end, distance ${opened.value}`)
  await app.appearance('session-dropped-and-reordered')
  await transport(app, 'read_history_text', b)
  try {
    await app.browser.execute((id) => {
      const sample = () => {
        const row = document.querySelector(`[data-session-id="${id}"]`)
        if (row?.querySelector('[data-slot="history-content"]')) {
          window.__pagedAcceptance.firstPendingVisibility = getComputedStyle(row).visibility
        } else if (window.__pagedAcceptance && !window.__pagedAcceptance.released) requestAnimationFrame(sample)
      }
      document.querySelector(`[data-tab-id="${id}"] button`).click()
      requestAnimationFrame(sample)
    }, b)
    await until(async () => await app.browser.execute(() => window.__pagedAcceptance.held > 0), 'saved message held')
    await until(
      async () => await app.browser.execute(() => window.__pagedAcceptance.firstPendingVisibility),
      'first pending frame'
    )
    assert.equal(
      await app.browser.execute(() => window.__pagedAcceptance.firstPendingVisibility),
      'hidden',
      'partial first frame suppressed'
    )
    await until(
      async () =>
        await app.browser.execute(() => {
          const node = document.querySelector('[data-slot="history-content"]')
          return node && getComputedStyle(node).visibility === 'visible'
        }),
      'slow body read becomes visible'
    )
    await release(app)
    await ready(app)
  } finally {
    await finishTransport(app)
  }
  app.result.assertions.push(
    'Sidebar drop, cancellation, tab ordering and saved transcript reveal pass with DOM pointer events in WebKit'
  )
}

/** PH5/PH7: unmodified late IPC cannot cross selection, draft or deletion. */
export async function historySelection(app) {
  await app.setup()
  await app.gate('continue')
  const large = 'SOURCE_A complete saved text 🙂. '.repeat(400)
  for (const text of [large, 'A second', 'A third', 'A fourth']) await completed(app, text)
  const a = (await app.identity()).session
  await app.newSession()
  const sentinel = 'Other Session sentinel. '.repeat(48).trim()
  await completed(app, sentinel)
  const b = (await app.identity()).session
  const baseline = await traffic(app)
  await tabGestures(app, a, b)
  const holdBody = async () => {
    // Gate the body read before opening the Session: since GEN-159 the older Turn with the
    // large body loads by itself when the latest three fit in the view.
    await transport(app, 'read_history_text', a)
    await app.newSession()
    await app.browser.$(`[data-session-row-id="${a}"] [role="button"]`).click()
    await until(async () => (await app.browser.$$('[data-turn-status]')).length >= 3, 'latest saved Turns')
    await position(app, 0)
    await until(
      async () => (await app.browser.execute(() => window.__pagedAcceptance.held)) > 0,
      'real old Session body held'
    )
  }
  const assertB = async () => {
    await until(async () => await app.browser.$(`[data-session-id="${b}"]`).isExisting(), 'other Session visible')
    await ready(app)
    assert.equal(await app.browser.$(`[data-session-id="${a}"]`).isExisting(), false)
    assert.ok((await app.browser.$(scroll).getText()).includes(sentinel))
    assert.ok(!(await app.browser.$(scroll).getText()).includes('SOURCE_A'))
  }
  await holdBody()
  try {
    await app.browser.$(`[data-session-row-id="${b}"] [role="button"]`).click()
    await release(app)
    await assertB()
    await historyMetrics(app, 'late-body-after-selection')
  } finally {
    await finishTransport(app)
  }
  await transport(app, 'read_session_history', a)
  try {
    await app.browser.$(`[data-session-row-id="${a}"] [role="button"]`).click()
    await until(
      async () => (await app.browser.execute(() => window.__pagedAcceptance.held)) > 0,
      'real old Session page held'
    )
    await app.browser.$(`[data-session-row-id="${b}"] [role="button"]`).click()
    await release(app)
    await assertB()
  } finally {
    await finishTransport(app)
  }
  await holdBody()
  try {
    await app.newSession()
    await app.browser.$('textarea[aria-label="Message"]').setValue('Keep this draft')
    await release(app)
    await until(
      async () => (await app.browser.execute(() => window.__BYTEBITE_CODE_HISTORY_METRICS__())).pendingReads === 0,
      'retired reads settle'
    )
    assert.equal((await app.browser.$$('[data-turn-status]')).length, 0)
    assert.equal(await app.browser.$('textarea[aria-label="Message"]').getValue(), 'Keep this draft')
    assert.equal((await historyMetrics(app, 'late-body-after-draft')).bytes, 0)
  } finally {
    await finishTransport(app)
  }
  await holdBody()
  try {
    await app.browser.$(`[data-session-row-id="${a}"] button[aria-label^="Session actions:"]`).click()
    await app.browser.keys('ArrowDown')
    await app.browser.$('//*[@role="menuitem" and normalize-space(.)="Delete…"]').click()
    await app.browser.$('[role="dialog"]').$('button=Delete').click()
    await until(
      async () => !(await app.browser.$(`[data-session-row-id="${a}"]`).isExisting()),
      'actual Session deletion'
    )
    await release(app)
    await until(
      async () => (await app.browser.execute(() => window.__BYTEBITE_CODE_HISTORY_METRICS__())).pendingReads === 0,
      'deleted Session read settles'
    )
    assert.equal((await app.browser.$$('[data-turn-status]')).length, 0)
    assert.ok(!inspect(app).history.sessions.some((s) => s.id === a))
    await historyMetrics(app, 'late-body-after-delete')
    await app.appearance('deleted-no-resurrection')
  } finally {
    await finishTransport(app)
  }
  assert.deepEqual(await traffic(app), baseline, 'navigation and deletion cause zero provider traffic')
  await app.close()
  const beforeRestart = await app.records()
  await app.open()
  await passiveStartup(app, beforeRestart)
  assert.equal(await app.browser.$(`[data-session-row-id="${a}"]`).isExisting(), false)
  await app.selectSession(b)
  await ready(app)
  await exactCopy(app, app.browser.$('[data-slot="user-message"] button[aria-label="Copy message"]'), sentinel)
  app.result.assertions.push(
    'Real delayed page/body responses cannot cross Session selection, overwrite a new draft or resurrect a deleted Session; deletion persists after restart, remaining text copies exactly, no provider traffic from history actions.'
  )
}

/** GEN-107: the visible row above the page boundary must not displace the reader's row below it. */
async function prependInView(app, command, selector, label) {
  await gateRead(app, command)
  try {
    const before = await app.browser.execute((selector) => {
      const scroller = document.querySelector('[data-slot="history-scroll"]')
      const first = scroller.querySelector(selector)
      const offset = () => first.getBoundingClientRect().top - scroller.getBoundingClientRect().top
      window.__readingRow = first
      scroller.scrollTop += offset() - 96
      const start = offset()
      scroller.dispatchEvent(new Event('scroll'))
      scroller.dispatchEvent(new WheelEvent('wheel', { deltaY: -80, bubbles: true }))
      return start
    }, selector)
    assert.ok(before > 30 && before < 300, 'the page boundary is inside the viewport')
    await until(() => app.browser.execute(() => window.__historyReadRetry.held > 0), 'older page held')
    await settledScroll(app)
    const read = () =>
      app.browser.execute((selector) => {
        const scroller = document.querySelector('[data-slot="history-scroll"]')
        const row = window.__readingRow
        return {
          present: row.isConnected,
          earlier: scroller.querySelector(selector) !== row,
          offset: row.getBoundingClientRect().top - scroller.getBoundingClientRect().top
        }
      }, selector)
    const waiting = await read()
    await app.appearance(label + '-before')
    await releaseRead(app)
    await until(async () => (await read()).earlier, 'a preceding row has arrived')
    await ready(app)
    await settledScroll(app)
    const after = await read()
    app.result[label] = { before, waiting, after }
    await app.appearance(label + '-after')
    assert.ok(
      waiting.present && Math.abs(waiting.offset - before) <= 2,
      'the loading row preserves the reading position'
    )
    assert.ok(after.earlier && after.present, 'earlier rows and the original reader row remain mounted')
    assert.ok(Math.abs(after.offset - before) <= 2, 'the visible row below the insertion keeps its offset')
  } finally {
    await clearRead(app)
    await app.browser.execute(() => {
      delete window.__readingRow
    })
  }
}

/** PH2/PH5: resync around an older nested call, keeping its open output viewport. */
export async function historyNestedResync(app) {
  await app.setup()
  await app.gate('many-items')
  await app.send('Read an older call in a huge active Turn during actual resync.')
  await until(
    async () =>
      (await peer(app)).filter((r) => r.stage === 'sent' && r.value.method === 'item/completed').length >= 350,
    '350 real completed calls'
  )
  await app.expandWork()
  await ready(app)
  await until(
    async () => {
      await app.expandWork()
      return app.browser.execute(() =>
        [...document.querySelectorAll('[data-slot="tool-line"]')].some((row) =>
          row.textContent.includes('history-part-0349.sh')
        )
      )
    },
    'all completed calls projected at the latest nested edge',
    45000
  )
  await transport(app)
  try {
    const shows = (part) =>
      app.browser.execute(
        (part) =>
          [...document.querySelectorAll('[data-slot="tool-line"]')].some((r) =>
            r.textContent.includes(`history-part-${part}.sh`)
          ),
        part
      )
    // With the previous row held in place each earlier page moves the edge
    // away again. Continue upward, as the reader does, to reach the first call.
    await settledScroll(app)
    await prependInView(app, 'read_turn_items', '[data-slot="tool-line"]', 'earlier-calls')
    for (let i = 0; i < 5 && !(await shows('0000')); i++) {
      await position(app, 0)
      await ready(app)
      await settledScroll(app)
    }
    await until(() => shows('0000'), 'the open run read back to its first call', 45000)
    await ready(app)
    const itemReadCount = () =>
      app.browser.execute(
        () => window.__pagedAcceptance.reads.filter(({ command }) => command === 'read_turn_items').length
      )
    const readsBefore = await itemReadCount()
    const startedAt = performance.now()
    // Near the loaded end the live view can follow while another page lands. Read the
    // settled viewport before choosing a direction, and give an upward wheel intent
    // before moving so layout restores a reading anchor instead of following the end.
    const id = await until(
      async () => {
        await settledScroll(app)
        return app.browser.execute(() => {
          const el = document.querySelector('[data-slot="history-scroll"]')
          const box = el.getBoundingClientRect()
          const rows = [...el.querySelectorAll('[data-slot="tool-line"]')].flatMap((row) => {
            const match = /history-part-(\d{4})\.sh/.exec(row.textContent)
            return match ? [{ row, part: Number(match[1]) }] : []
          })
          if (!rows.length) return null
          const visible = rows.filter(({ row }) => {
            const rect = row.getBoundingClientRect()
            return rect.bottom > box.top && rect.top < box.bottom
          })
          const target = visible.find(({ part }) => part === 180)
          if (target) return target.row.closest('[data-item-id]')?.dataset.itemId
          const direction = (visible[0] ?? rows[0]).part > 180 ? -1 : 1
          const deltaY = direction * (el.clientHeight / 2)
          const wheel = () => el.dispatchEvent(new WheelEvent('wheel', { deltaY, bubbles: true }))
          if (direction < 0) wheel()
          el.scrollTop += deltaY
          el.dispatchEvent(new Event('scroll'))
          if (direction > 0) wheel()
          return null
        })
      },
      'older call 180 is reachable outside the latest 100',
      45000
    ).finally(async () => {
      app.result.nestedCallNavigation = {
        elapsedMs: Math.round(performance.now() - startedAt),
        itemReads: (await itemReadCount()) - readsBefore
      }
    })
    const line = app.browser.$(`[data-item-id="${id}"] [data-slot="tool-line"]`)
    await line.$('button[aria-expanded="false"]').click()
    await ready(app)
    await line.scrollIntoView({ block: 'start' })
    await app.browser.execute((id) => {
      const row = document.querySelector(`[data-item-id="${id}"]`)
      const outer = document.querySelector('[data-slot="history-scroll"]')
      // Round up, so a fractional layout cannot leave the row above overlapping the top edge.
      outer.scrollTop += Math.ceil(row.getBoundingClientRect().top - outer.getBoundingClientRect().top)
      const pre = row.querySelector('pre.max-h-64')
      pre.scrollTop = 160
      window.__nestedOutput = pre
    }, id)
    const before = await position(app)
    assert.equal(before.id, id)
    const inner = await app.browser.execute(() => window.__nestedOutput.scrollTop)
    await app.appearance('nested-reading-before-resync')
    await stable(app, before)
    await gateRead(app, 'read_turn_items')
    await writeFile(join(app.control, 'pause-renderer-events'), 'pause\n')
    await app.gate('burst')
    await until(async () => {
      try {
        return (await readFile(join(app.control, 'renderer-paused'), 'utf8')).includes('paused')
      } catch {
        return false
      }
    }, 'actual receiver pause')
    await until(async () => (await peer(app)).some((r) => r.stage === 'burst-emitted'), 'actual live burst')
    await rm(join(app.control, 'pause-renderer-events'))
    await until(async () => {
      try {
        return (await readFile(join(app.control, 'renderer-resync.jsonl'), 'utf8')).includes('resyncRequired')
      } catch {
        return false
      }
    }, 'actual nested resyncRequired')
    let db
    try {
      await until(
        async () => (await app.browser.execute(() => window.__historyReadRetry.held)) > 0,
        'replacement anchor read held'
      )
      db = new DatabaseSync(join(app.dataDir, 'history.sqlite3'))
      db.exec('BEGIN EXCLUSIVE')
      await releaseRead(app)
      const retry = app.browser.$('[data-slot="session-view"] > div:last-child [data-slot="history-content"] button')
      await retry.waitForDisplayed({ timeout: 15000 })
      assert.match(
        await app.browser.$('[data-slot="session-view"] > div:last-child [data-slot="history-content"]').getText(),
        /temporarily busy/
      )
      assert.equal(await app.browser.execute(() => window.__BYTEBITE_CODE_HISTORY_METRICS__().frozen), true)
      assert.equal(
        await app.browser.execute(
          () => window.__nestedOutput === document.querySelector('[data-slot="history-scroll"] pre.max-h-64')
        ),
        true
      )
      assert.equal(await app.browser.execute(() => window.__nestedOutput.scrollTop), inner)
      await stable(app, before)
      await app.appearance('nested-resync-failed')
      db.exec('ROLLBACK')
      db.close()
      db = undefined
      await clearRead(app)
      await retry.click()
      app.result.assertions.push(
        'A real nested resync read failure keeps the open output node, inner scroll and reading anchor; visible Retry replaces it only after the anchor is ready'
      )
    } finally {
      if (db) {
        db.exec('ROLLBACK')
        db.close()
      }
      if (await app.browser.execute(() => !!window.__historyReadRetry)) await clearRead(app)
    }
    await until(
      async () =>
        (await app.browser.execute(() => window.__pagedAcceptance.reads.some((r) => r.command === 'connect'))) &&
        (await app.browser.execute(() => !window.__BYTEBITE_CODE_HISTORY_METRICS__().frozen)),
      'replacement nested view ready'
    )
    await ready(app)
    await stable(app, before)
    assert.equal(
      await app.browser.execute(
        () => window.__nestedOutput === document.querySelector('[data-slot="history-scroll"] pre.max-h-64')
      ),
      true,
      'same output node survives frozen replacement'
    )
    assert.equal(
      await app.browser.execute(() => window.__nestedOutput.scrollTop),
      inner,
      'nested output scroll preserved'
    )
    await historyMetrics(app, 'nested-resynced')
    await app.appearance('nested-reading-after-resync')
    await stable(app, before)
    assert.equal(await app.browser.execute(() => window.__nestedOutput.scrollTop), inner)
    await exactCopy(
      app,
      app.browser.$(`[data-item-id="${id}"] button[aria-label="Copy output"]`),
      'CALL 0180 retained output 🙂\n'.repeat(40)
    )
  } finally {
    await rm(join(app.control, 'pause-renderer-events'), { force: true })
    await finishTransport(app)
  }
  await app.browser.$('button[aria-label="Stop the agent"]').click()
  await app.gate('interrupt-terminal')
  app.result.assertions.push(
    'Actual lag/resync reopens around a non-latest nested call, keeping the same expanded output node, inner scroll, outer Item offset and complete output copy while live assistant fragments arrive.'
  )
}

export async function historyFilePages(app) {
  await app.setup()
  await app.gate('live-diff')
  await app.gate('many-files')
  await app.send('Keep an open file on a later file page while its revision changes.')
  await app.partial()
  await app.expandWork()
  const files = app.browser.$('button*=281 files')
  await files.waitForDisplayed()
  if ((await files.getAttribute('aria-expanded')) === 'false') await files.click()
  await ready(app)
  const selector = '[data-slot="file-change-card"][data-file-path$="paging-0180.txt"]'
  const fileRange = () =>
    app.browser.execute((selector) => {
      const positions = [...document.querySelectorAll('[data-slot="file-change-card"]')].flatMap((row) => {
        const match = row.getAttribute('data-file-path')?.match(/paging-(\d+)\.txt$/)
        return match ? [Number(match[1])] : []
      })
      return {
        present: !!document.querySelector(selector),
        first: positions[0],
        last: positions.at(-1)
      }
    }, selector)
  app.result.filePageNavigation = []
  // Reach the last file to release at least one page above the reader.
  for (let i = 0; i < 5; i++) {
    await settledScroll(app)
    const range = await fileRange()
    if (range.last === 279 && range.first > 0) break
    await position(app, 1e8)
    await until(async () => {
      const next = await fileRange()
      return next.first !== range.first || next.last !== range.last
    }, 'advance to a later descriptor page')
    await ready(app)
  }
  assert.ok((await fileRange()).first > 0, 'earlier files are nonresident')
  await prependInView(app, 'read_item_changes', '[data-slot="file-change-card"]', 'earlier-files')
  for (let i = 0; i < 8; i++) {
    await settledScroll(app)
    const range = await fileRange()
    if (range.present) break
    // Following the loaded end may already have reached a later page. Browse
    // back through the real edge rather than assuming the target is ahead.
    assert.ok(Number.isFinite(range.first) && Number.isFinite(range.last), 'actual file range is mounted')
    const direction = range.first > 180 ? -1 : 1
    app.result.filePageNavigation.push({ ...range, direction })
    await app.browser.executeAsync((direction, done) => {
      const scroller = document.querySelector('[data-slot="history-scroll"]')
      const cards = [...document.querySelectorAll('[data-slot="file-change-card"]')]
      const target = direction > 0 ? cards.at(-1) : cards[0]
      const box = target.getBoundingClientRect(),
        view = scroller.getBoundingClientRect()
      scroller.scrollTop += direction > 0 ? box.bottom - view.bottom + 80 : box.top - view.top - 96
      scroller.dispatchEvent(new Event('scroll'))
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          scroller.dispatchEvent(new WheelEvent('wheel', { deltaY: direction * 100, bubbles: true }))
          done()
        })
      )
    }, direction)
    await until(async () => {
      const next = await fileRange()
      return next.present || next.first !== range.first || next.last !== range.last
    }, 'next actual file descriptor page')
    await ready(app)
  }
  // Keep the layout trace with the result: a failure here is about where the
  // reader ended up, which the range list alone does not explain.
  app.result.filePageTrace = await app.browser.execute(() => window.__BYTEBITE_CODE_SCROLL_TRACE__)
  assert.equal((await fileRange()).present, true, 'file 180 is reachable through actual descriptor pages')
  await settledScroll(app)
  const open = app.browser.$(`${selector} button[aria-expanded]`)
  await open.click()
  await until(
    async () =>
      await app.browser.execute(
        (selector) =>
          [
            ...(document
              .querySelector(selector)
              ?.querySelector('diffs-container')
              ?.shadowRoot?.querySelectorAll('[data-line]') ?? [])
          ].some((line) => line.textContent.includes('revision 0 file 180')),
        selector
      ),
    'initial later-file diff is rendered before choosing the reading position'
  )
  await settledScroll(app)
  await app.browser.execute((selector) => {
    const scroller = document.querySelector('[data-slot="history-scroll"]')
    const row = document.querySelector(selector)
    // Leave space above this late-page file so this position is genuinely away
    // from the loaded live edge rather than clamping to its bottom.
    scroller.scrollTop += row.getBoundingClientRect().top - scroller.getBoundingClientRect().top - 240
    scroller.dispatchEvent(new Event('scroll'))
    window.__laterFile = row
    window.__laterPosition = {
      top: scroller.scrollTop,
      height: scroller.scrollHeight,
      client: scroller.clientHeight,
      offset: row.getBoundingClientRect().top - scroller.getBoundingClientRect().top
    }
  }, selector)
  const offset = await app.browser.execute(
    (selector) =>
      document.querySelector(selector).getBoundingClientRect().top -
      document.querySelector('[data-slot="history-scroll"]').getBoundingClientRect().top,
    selector
  )
  await historyMetrics(app, 'later-file-reading-before-update')
  assert.ok(
    (await app.browser.execute(() => {
      const scroller = document.querySelector('[data-slot="history-scroll"]')
      return scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight
    })) > 48,
    'later-file reader position is outside live following'
  )
  app.result.fileReadingSetup = await app.browser.execute(
    (selector) => ({
      positioned: window.__laterPosition,
      currentOffset:
        document.querySelector(selector).getBoundingClientRect().top -
        document.querySelector('[data-slot="history-scroll"]').getBoundingClientRect().top,
      trace: window.__BYTEBITE_CODE_SCROLL_TRACE__
    }),
    selector
  )
  await transport(app, 'read_item_changes', 'revision 1')
  try {
    await app.gate('diff-next')
    await until(
      async () => (await app.browser.execute(() => window.__pagedAcceptance.held)) > 0,
      'real around-file revision held'
    )
    assert.equal(
      await app.browser.execute((selector) => window.__laterFile === document.querySelector(selector), selector),
      true
    )
    assert.equal(await app.browser.$(`${selector} button[aria-label="Copy diff"]`).isEnabled(), false)
    await historyMetrics(app, 'later-file-refresh-held')
    await app.appearance('later-file-refresh-pending')
    await app.gate('diff-last')
    await until(
      async () =>
        await app.browser.execute(
          (selector) =>
            [
              ...(document
                .querySelector(selector)
                ?.querySelector('diffs-container')
                ?.shadowRoot?.querySelectorAll('[data-line]') ?? [])
            ].some((r) => r.textContent.includes('revision 2 file 180')),
          selector
        ),
      'newest later-file patch'
    )
    await release(app)
    await ready(app)
    const after = await app.browser.execute(
      (selector) => ({
        same: window.__laterFile === document.querySelector(selector),
        offset:
          document.querySelector(selector).getBoundingClientRect().top -
          document.querySelector('[data-slot="history-scroll"]').getBoundingClientRect().top
      }),
      selector
    )
    assert.ok(
      after.same && Math.abs(after.offset - offset) <= 2,
      `later file anchor ${JSON.stringify({ offset, after })}`
    )
    assert.equal(await app.browser.$(`${selector} button[aria-expanded]`).getAttribute('aria-expanded'), 'true')
    // Copy scrolls its target into view. Capture the preserved reading position
    // before that separate interaction, as in the nested resync comparison.
    await app.appearance('later-file-revision-two')
    await exactCopy(
      app,
      app.browser.$(`${selector} button[aria-label="Copy diff"]`),
      '-old 180\n+revision 2 file 180 🙂'
    )
    await historyMetrics(app, 'later-file-updated')
  } finally {
    await finishTransport(app)
  }
  await app.gate('continue')
  await app.terminal('completed')
  app.result.assertions.push(
    'A visible expanded file beyond the first descriptor page survives around-anchor revision refresh, delayed stale response, exact newest Copy and stable outer position.'
  )
}

export async function prepareMigration(app) {
  await mkdir(app.dataDir, { recursive: true })
  const db = new DatabaseSync(join(app.dataDir, 'history.sqlite3'))
  try {
    db.exec('PRAGMA foreign_keys=OFF')
    db.exec(await readFile(resolve('tests/fixtures/paged-history/settled-v6.sql'), 'utf8'))
    db.exec('PRAGMA foreign_keys=ON')
    assert.deepEqual(db.prepare('PRAGMA foreign_key_check').all(), [])
    assert.equal(
      db.prepare('SELECT count(*) AS n FROM owned_runtimes').get().n,
      0,
      'historical runtime tokens are never executed'
    )
  } finally {
    db.close()
  }
  app.migrationBefore = inspect(app)
}

export async function historyMigration(app) {
  await passiveStartup(app, [])
  const baseline = await traffic(app)
  const after = inspect(app)
  assert.equal(after.schema, currentHistorySchema)
  assert.deepEqual(
    after.history.sessions.map((s) => s.id),
    app.migrationBefore.history.sessions.map((s) => s.id)
  )
  for (const before of app.migrationBefore.history.sessions) {
    const current = after.history.sessions.find((s) => s.id === before.id)
    assert.deepEqual(current.turns, before.turns)
    // Store-only migration preserves every field (engine regression). Native
    // startup then marks unfinished work unconfirmed under the recovery policy.
    const recoveredItems = before.items.map((item) =>
      !item.completed && item.work ? { ...item, work: { ...item.work, status: 'unconfirmed' } } : item
    )
    assert.deepEqual(current.items, recoveredItems)
    assert.deepEqual(current.requests, before.requests)
    await app.selectSession(before.id)
    await ready(app)
    assert.equal(
      await app.browser.$('[aria-label="Approval request"]').isExisting(),
      false,
      'historical receipt never becomes actionable'
    )
  }
  assert.deepEqual(await traffic(app), baseline)
  await app.appearance('genuine-v6-migrated')
  const records = await app.records()
  await app.close()
  await app.open()
  await passiveStartup(app, records)
  const reopened = inspect(app)
  for (const current of after.history.sessions) {
    const saved = reopened.history.sessions.find((s) => s.id === current.id)
    assert.deepEqual(saved.turns, current.turns)
    assert.deepEqual(saved.items, current.items)
    assert.deepEqual(saved.requests, current.requests)
  }
  app.result.assertions.push(
    'Genuine settled native v6 store migrates/reopens as v8 with exact identities, literal Turn/Item/work/diff/request data, passive history and no resurrected approvals; no historical runtime token is run.'
  )
}

export async function prepareColdCorruption(app) {
  await prepareLargeHistory(app)
  const db = new DatabaseSync(join(app.dataDir, 'history.sqlite3'))
  try {
    db.prepare(
      "UPDATE paging_text_parts SET content='broken cold body' WHERE position=0 AND text_id=(SELECT id FROM paging_texts WHERE owner_id='item-5' AND field='text')"
    ).run()
  } finally {
    db.close()
  }
}

export async function historyColdCorruption(app) {
  await passiveStartup(app, [])
  assert.equal(
    await app.browser.$('[data-slot="storage-error"]').isExisting(),
    false,
    'unopened corrupt body is not decoded during startup'
  )
  const baseline = await traffic(app)
  await app.browser.$('[data-session-row-id="session-1"] [role="button"]').click()
  await until(
    async () => await app.browser.$('[data-slot="storage-error"]').isExisting(),
    'first body access triggers genuine storage failure'
  )
  assert.ok((await app.browser.$('[data-slot="storage-error"]').getText()).includes('Saved history could not be read'))
  assert.equal(await app.browser.$('button[aria-label="Send"]').isEnabled(), false)
  assert.equal(await app.browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), true)
  const db = new DatabaseSync(join(app.dataDir, 'history.sqlite3'), { readOnly: true })
  try {
    assert.equal(
      db
        .prepare(
          "SELECT content FROM paging_text_parts WHERE position=0 AND text_id=(SELECT id FROM paging_texts WHERE owner_id='item-5' AND field='text')"
        )
        .get().content,
      'broken cold body'
    )
  } finally {
    db.close()
  }
  assert.deepEqual(await traffic(app), baseline)
  await app.appearance('cold-corruption-blocks-work')
  app.result.assertions.push(
    '41-summary native startup does not decode unopened cold corruption; actual first read reports storage failure, preserves the damaged row, blocks new work and never treats corruption as an empty body.'
  )
}

export async function historyMultiRestart(app) {
  await app.setup()
  await app.send('First active Session before application loss')
  await until(async () => (await app.text()).includes('UNFINISHED_SECRET_FRAGMENT_H2'), 'first active provider work')
  const a = (await app.identity()).session
  const originalWorkspace = app.workspace
  await app.newSession()
  const secondWorkspace = join(originalWorkspace, 'second-workspace')
  await mkdir(join(secondWorkspace, '.codex'), { recursive: true })
  await app.seedProject(secondWorkspace)
  await app.chooseProject('second-workspace')
  await app.setup()
  await app.send('Second active Session before application loss')
  await until(async () => (await app.text()).includes('UNFINISHED_SECRET_FRAGMENT_H2'), 'second active provider work')
  const b = (await app.identity()).session
  const before = inspect(app)
  assert.equal(before.history.sessions.length, 43)
  assert.ok([a, b].every((id) => before.history.sessions.find((s) => s.id === id).turns.at(-1).status === 'working'))
  assert.ok(!JSON.stringify(before).includes('UNFINISHED_'), 'unfinished content stays out of all persisted records')
  await crash(app)
  const records = await app.records()
  await app.open()
  await passiveStartup(app, records)
  const readBaseline = await traffic(app)
  for (const id of [a, b]) {
    await app.selectSession(id)
    await ready(app)
    assert.equal(await lastStatus(app), 'interrupted')
    assert.ok((await app.text()).includes('Completed before application loss.'))
    assert.ok(!(await app.browser.$(scroll).getText()).includes('UNFINISHED_SECRET'))
  }
  assert.deepEqual(await traffic(app), readBaseline)
  const recovered = inspect(app)
  const db = new DatabaseSync(join(app.dataDir, 'history.sqlite3'), { readOnly: true })
  try {
    assert.equal(db.prepare('SELECT count(*) AS n FROM owned_runtimes').get().n, 0)
  } finally {
    db.close()
  }
  const again = await app.records()
  await app.close()
  await app.open()
  await passiveStartup(app, again)
  const twice = inspect(app)
  for (const id of [a, b]) {
    const first = recovered.history.sessions.find((s) => s.id === id)
    const second = twice.history.sessions.find((s) => s.id === id)
    assert.deepEqual(second.turns, first.turns)
    assert.deepEqual(second.items, first.items)
  }
  app.result.assertions.push(
    'Native crash/restart with 41 cold and two actual active Sessions interrupts only active work, preserves completed content/IDs, omits unfinished text, reaps owned runtimes, keeps history passive and is idempotent on the second restart.'
  )
}
