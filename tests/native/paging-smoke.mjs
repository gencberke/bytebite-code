import assert from 'node:assert/strict'
import { readFile, rm } from 'node:fs/promises'
import { join } from 'node:path'
import { until, waitForHistoryContent } from './codex-app.mjs'
import { settledSample } from './layout-settling.mjs'

const prompts = ['Paging first message', 'Paging second message', 'Paging third message', 'Paging fourth message']
const turns = (app) => app.browser.$$('[data-turn-status]')

async function sendCompleted(app, prompt, visiblePrompt = prompt) {
  const startsBefore = (await app.records()).filter(
    (r) => r.direction === 'out' && r.message.method === 'turn/start'
  ).length
  await app.send(prompt)
  await until(
    async () => {
      const starts = (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/start')
      const rows = await turns(app)
      return (
        starts.length === startsBefore + 1 &&
        rows.length &&
        (await rows.at(-1).getAttribute('data-turn-status')) === 'completed' &&
        (await rows.at(-1).getText()).includes(visiblePrompt)
      )
    },
    `completed Turn for ${visiblePrompt}`,
    45000
  )
}

// The transcript runs on beneath the composer, so at full height the latest three short
// Turns fit without scrolling, and an edge in view loads the oldest Turn on its own
// (GEN-159). A shorter window keeps the latest three overflowing, so selection shows
// only them and the reader has somewhere to scroll from.
async function selectSaved(app, id) {
  await app.browser.setWindowSize(1280, 640)
  await app.browser.$(`[data-session-row-id="${id}"] [role="button"]`).click()
  await until(async () => (await app.browser.$$('[data-turn-status]')).length === 3, 'latest three saved Turns')
  assert.equal((await app.identity()).session, id)
  const text = await until(async () => {
    const value = await app.browser.$('[data-slot="history-scroll"]').getText()
    return prompts.slice(1).every((prompt) => value.includes(prompt)) && value
  }, 'latest messages visible')
  assert.ok(!text.includes(prompts[0]), 'oldest Turn is not eagerly loaded on selection')
  for (const prompt of prompts.slice(1)) assert.ok(text.includes(prompt), `latest window contains ${prompt}`)
}

async function captureThemes(app, name) {
  await waitForHistoryContent(app.browser)
  for (const theme of ['light', 'dark']) {
    await app.browser.execute((value) => {
      document.documentElement.classList.toggle('dark', value === 'dark')
      document.documentElement.dataset.motion = 'reduced'
    }, theme)
    await app.capture(`${name}-${theme}`)
  }
  await app.browser.execute(() => document.documentElement.classList.remove('dark'))
}

const bodyReadsFinished = (app) =>
  until(
    async () => (await app.browser.$$('[data-slot="history-scroll"] [data-slot="history-content"]')).length === 0,
    'all mounted message bodies hydrated'
  )

// Both reads settle first: a frame callback runs before ResizeObserver restores
// the anchor, so a single early frame can show a position that is never painted.
const anchorOffset = (id) => {
  const scroller = document.querySelector('[data-slot="history-scroll"]')
  const item = [...scroller.querySelectorAll('[data-item-id]')].find((row) => row.dataset.itemId === id)
  return item ? item.getBoundingClientRect().top - scroller.getBoundingClientRect().top : null
}

async function readingPoint(app) {
  const settled = await settledSample(app.browser, 'reading position after the reader moved', () => {
    const scroller = document.querySelector('[data-slot="history-scroll"]')
    const top = scroller.getBoundingClientRect().top
    const item = [...scroller.querySelectorAll('[data-item-id]')].find(
      (row) => row.getBoundingClientRect().bottom > top
    )
    return {
      id: item?.dataset.itemId,
      offset: item ? item.getBoundingClientRect().top - top : null,
      top: scroller.scrollTop,
      distance: scroller.scrollHeight - scroller.clientHeight - scroller.scrollTop
    }
  })
  return settled.value
}

async function stableReadingPoint(app, point) {
  const settled = await settledSample(app.browser, `reading Item ${point.id} offset`, anchorOffset, [point.id])
  const record = { point, offset: settled.value, samples: settled.samples, settledAfterMs: settled.elapsedMs }
  assert.ok(
    settled.value !== null && Math.abs(settled.value - point.offset) <= 2,
    `reading Item settles within 2 CSS px of its place across hydration: ${JSON.stringify(record)}`
  )
  return record
}

/** Delay delivery of actual text responses; IPC requests/results and persisted content stay real. */
async function delayedPrepend(app, id, moveReader) {
  await app.newSession()
  await selectSaved(app, id)
  await bodyReadsFinished(app)
  await app.browser.setWindowSize(1280, 640)
  await app.browser.executeAsync((done) => {
    const scroller = document.querySelector('[data-slot="history-scroll"]')
    scroller.scrollTo({ top: scroller.scrollHeight, behavior: 'instant' })
    requestAnimationFrame(() => requestAnimationFrame(done))
  })
  const installed = await app.browser.execute(() => {
    const original = window.fetch
    const target = window.__TAURI_INTERNALS__.convertFileSrc('read_history_text', 'ipc')
    let release
    const gate = new Promise((resolve) => {
      release = resolve
    })
    const state = { original, release, held: 0, released: false, seen: [] }
    window.__prependAcceptance = state
    const wrapper = async function (...args) {
      state.seen.push(String(args[0]))
      const response = await original.apply(this, args)
      if (String(args[0]) === target && !state.released) {
        state.held++
        await gate
      }
      return response
    }
    window.fetch = wrapper
    return window.fetch === wrapper
  })
  assert.equal(installed, true, 'actual history-text transport gate installed')
  try {
    const before = await app.browser.execute(() => {
      const scroller = document.querySelector('[data-slot="history-scroll"]')
      scroller.scrollTo({ top: 0, behavior: 'instant' })
      const top = scroller.getBoundingClientRect().top
      const item = [...scroller.querySelectorAll('[data-item-id]')].find(
        (row) => row.getBoundingClientRect().bottom > top
      )
      return { id: item?.dataset.itemId, offset: item ? item.getBoundingClientRect().top - top : null }
    })
    assert.ok(before.id)
    await until(
      async () =>
        (await turns(app)).length === 4 && (await app.browser.execute(() => window.__prependAcceptance.held > 0)),
      'older overview mounted with real text responses held'
    )
    const pending = await stableReadingPoint(app, before)
    let expected = before
    if (moveReader) {
      const movement = await app.browser.execute(() => {
        const scroller = document.querySelector('[data-slot="history-scroll"]')
        // Move well clear of both the older edge and live follow (48 px from the end);
        // with the transcript under the composer the held window has less room than 168 px.
        const room = scroller.scrollHeight - scroller.clientHeight - scroller.scrollTop
        scroller.scrollTo({ top: scroller.scrollTop + Math.min(168, room / 2), behavior: 'instant' })
        return { room }
      })
      expected = { ...(await readingPoint(app)), room: movement.room }
      assert.ok(expected.id)
      assert.ok(
        expected.distance > 48,
        `the changed reading position remains away from live follow: ${JSON.stringify(expected)}`
      )
      assert.ok(
        expected.id !== before.id || Math.abs(expected.offset - before.offset) > 20,
        'the reader changed position while body delivery was held'
      )
    }
    await app.appearance(moveReader ? 'delayed-reader-moved' : 'delayed-reader-held')
    await app.browser.execute(() => {
      window.__prependAcceptance.released = true
      window.__prependAcceptance.release()
    })
    await bodyReadsFinished(app)
    const settled = await stableReadingPoint(app, expected)
    app.result.delayedPrepend ??= []
    app.result.delayedPrepend.push({ moveReader, before, expected, pending, settled })
    await app.appearance(moveReader ? 'hydrated-reader-moved' : 'hydrated-reader-held')
  } finally {
    app.result.lastPrependTransport = await app.browser.execute(() => ({
      held: window.__prependAcceptance.held,
      urls: window.__prependAcceptance.seen,
      mountedTurns: document.querySelectorAll('[data-turn-status]').length,
      top: document.querySelector('[data-slot="history-scroll"]').scrollTop
    }))
    await app.browser.execute(() => {
      const state = window.__prependAcceptance
      state.release()
      window.fetch = state.original
      delete window.__prependAcceptance
    })
  }

  // A tab remembers its reading position. Check the same Item on return, then
  // explicitly follow the end so the next cold-page check starts at the latest three.
  const { expected } = app.result.delayedPrepend.at(-1)
  await app.newSession()
  await app.browser.$(`[data-session-row-id="${id}"] [role="button"]`).click()
  await app.browser.$(`[data-item-id="${expected.id}"]`).waitForExist()
  await bodyReadsFinished(app)
  try {
    app.result.delayedPrepend.at(-1).reopened = await stableReadingPoint(app, expected)
  } catch (error) {
    app.result.restoreTrace = await app.browser.execute(() => {
      const scroll = document.querySelector('[data-slot="history-scroll"]')
      return {
        top: scroll.scrollTop,
        maximum: scroll.scrollHeight - scroll.clientHeight,
        trace: window.__BYTEBITE_CODE_SCROLL_TRACE__.slice(-16).map(({ anchor, ...event }) => ({
          ...event,
          item: anchor?.itemId,
          offset: anchor?.offset
        }))
      }
    })
    throw error
  }
  await app.browser.$('button=Jump to latest').click()
  await until(
    async () => !(await app.browser.$('button=Jump to latest').isExisting()),
    'following before leaving the tab'
  )
  await app.browser.setWindowSize(1280, 850)
}

/** The native app owns history and the adapter; only the external Codex process is scripted. */
export async function pagingSmoke(app) {
  await app.setup()
  await app.gate('continue')
  for (const prompt of prompts) await sendCompleted(app, prompt)
  const id = (await app.identity()).session
  await app.newSession()
  await selectSaved(app, id)
  app.result.assertions.push(
    'Reselecting the saved Session shows the latest three Turns without eagerly loading the first'
  )
  await captureThemes(app, 'latest-three')

  const marks = '[data-slot="turn-navigator"] button'
  assert.equal((await app.browser.$$(marks)).length, prompts.length)
  const measureMarks = async () => {
    const { value } = await settledSample(app.browser, 'Turn marks beside the transcript', () => {
      const rail = document.querySelector('[data-slot="turn-navigator"]')
      const column = document.querySelector('[data-slot="history-scroll"] > div')
      return {
        gap: column.getBoundingClientRect().left - rail.getBoundingClientRect().right,
        targets: [...rail.querySelectorAll('button')].map((button) => button.getBoundingClientRect().height),
        widths: [...rail.querySelectorAll('button > span')].map((mark) => mark.getBoundingClientRect().width)
      }
    })
    assert.ok(value.gap >= 0 && value.gap <= 24, `marks next to the text: ${value.gap}px`)
    assert.ok(
      value.targets.every((height) => height >= 14),
      'separate, selectable Turn targets'
    )
    assert.equal(new Set(value.widths.slice(0, -1)).size, 1, 'equal inactive marks')
    assert.ok(value.widths.at(-1) <= 20, 'compact current mark')
    return value
  }
  const expanded = await measureMarks()
  await app.browser.$('button[aria-label="Hide sidebar"]').click()
  await app.browser.$('button[aria-label="Show sidebar"]').waitForDisplayed()
  const collapsed = await measureMarks()
  await app.appearance('turns-sidebar-hidden')
  await app.browser.$('button[aria-label="Show sidebar"]').click()
  await app.browser.$('button[aria-label="Hide sidebar"]').waitForDisplayed()
  app.result.turnMarks = { expanded, collapsed }
  const first = app.browser.$(marks)
  await first.moveTo()
  await until(async () => {
    const text = await app.browser
      .$('[data-slot="tooltip-content"]')
      .getText()
      .catch(() => '')
    return text.includes(prompts[0]) && text.includes('Codex peer finished.')
  }, 'preview the unloaded first Turn and its reply')
  assert.equal((await turns(app)).length, 3, 'preview leaves the history window alone')
  assert.deepEqual((await measureMarks()).widths, expanded.widths, 'preview keeps every mark in place')
  await app.appearance('turn-preview')
  await first.click()
  await until(
    () =>
      app.browser.execute((prompt) => {
        const scroll = document.querySelector('[data-slot="history-scroll"]')
        const first = scroll.querySelector('[data-turn-id]')
        const mark = document.querySelector('[data-slot="turn-navigator"] button')
        const top = first?.getBoundingClientRect().top - scroll.getBoundingClientRect().top
        return (
          first?.textContent.includes(prompt) &&
          top >= 0 &&
          top < 48 &&
          mark?.getAttribute('aria-current') === 'location'
        )
      }, prompts[0]),
    'jump to the first Turn from outside the resident window'
  )
  await app.appearance('turn-selected')
  await app.browser.$('button=Jump to latest').click()
  await until(
    async () =>
      (await app.browser.$(marks + '[aria-current="location"]').getAttribute('aria-label')).includes(prompts[3]),
    'follow the latest Turn again'
  )
  app.result.assertions.push('An unloaded Turn previews without mounting, opens at its prompt and returns to latest')
  await app.newSession()
  await selectSaved(app, id)

  // The first prompt is no longer resident. Find must restore its Turn and reveal a
  // text range, including when refreshing the query from the reader's new position.
  await app.browser.execute(() =>
    document.activeElement.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: 'f',
        metaKey: /Mac/.test(navigator.platform),
        ctrlKey: !/Mac/.test(navigator.platform),
        bubbles: true,
        cancelable: true
      })
    )
  )
  const find = app.browser.$('[data-slot="session-find"] input')
  await find.waitForDisplayed()
  await find.setValue('first message')
  await until(
    () =>
      app.browser.execute(() => {
        const range = CSS.highlights?.get('session-match')?.values().next().value
        const screen = document.querySelector('[data-slot="history-scroll"]').getBoundingClientRect()
        const box = range?.getBoundingClientRect()
        return range?.toString() === 'first message' && box.top >= screen.top && box.bottom <= screen.bottom
      }),
    'Find highlights the previously unloaded first prompt'
  )
  await find.setValue('Paging')
  const count = () => app.browser.$('[data-slot="session-find"] [role="status"]').getText()
  await until(async () => (await count()) === '1 of 4', 'Find starts at the reading position')
  await app.browser.$('button[aria-label="Previous match"]').click()
  await until(
    async () =>
      (await count()) === '4 of 4' &&
      (await app.browser.execute(() =>
        CSS.highlights
          ?.get('session-match')
          ?.values()
          .next()
          .value?.startContainer.parentElement.closest('[data-slot="user-message"]')
          ?.textContent.includes('fourth message')
      )),
    'Find wraps backward to the fourth prompt'
  )
  await app.browser.keys('Escape')
  await find.waitForExist({ reverse: true })
  app.result.assertions.push('Find reveals a nonresident prompt and wraps back to the last Turn.')
  await app.newSession()
  await selectSaved(app, id)

  // Observe real input delivery and geometry without changing the scroll position or app state.
  await app.browser.execute(() => {
    const scroller = document.querySelector('[data-slot="history-scroll"]')
    const describe = (element) =>
      element && {
        tag: element.tagName,
        slot: element.getAttribute?.('data-slot'),
        className: typeof element.className === 'string' ? element.className : null
      }
    const geometry = () => {
      const rect = scroller.getBoundingClientRect()
      return {
        scrollTop: scroller.scrollTop,
        clientHeight: scroller.clientHeight,
        scrollHeight: scroller.scrollHeight,
        pending: [...scroller.querySelectorAll('[data-slot="history-content"]')].map((node) => node.textContent),
        items: [...scroller.querySelectorAll('[data-item-id]')].slice(0, 10).map((node) => ({
          id: node.dataset.itemId,
          top: node.getBoundingClientRect().top - rect.top,
          height: node.getBoundingClientRect().height
        })),
        rect: { x: rect.x, y: rect.y, width: rect.width, height: rect.height },
        centerTarget: describe(document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2))
      }
    }
    const events = []
    const listener = (event) =>
      events.push({
        type: event.type,
        isTrusted: event.isTrusted,
        deltaY: event.deltaY ?? null,
        target: describe(event.target),
        geometry: geometry()
      })
    document.addEventListener('wheel', listener, true)
    document.addEventListener('scroll', listener, true)
    window.__pagingInputDiagnostic = { events, geometry, listener }
  })
  const diagnostic = async () =>
    app.browser.execute(() => {
      const data = window.__pagingInputDiagnostic
      return { geometry: data.geometry(), events: [...data.events] }
    })
  // selectSaved left the window short, so the reader has somewhere to scroll from.
  app.result.pagingInput = {
    overflow: await until(
      () =>
        app.browser.execute(() => {
          const scroller = document.querySelector('[data-slot="history-scroll"]')
          const overflow = scroller.scrollHeight - scroller.clientHeight
          return overflow > 48 && overflow
        }),
      'latest window overflows the shortened history view'
    )
  }
  // Start where a reader of the latest Turns would be: at the end.
  await app.browser.execute(() => {
    const scroller = document.querySelector('[data-slot="history-scroll"]')
    scroller.scrollTo({ top: scroller.scrollHeight, behavior: 'instant' })
  })
  await settledSample(
    app.browser,
    'history view resting at the latest end',
    () => document.querySelector('[data-slot="history-scroll"]').scrollTop,
    [],
    { frames: 5, quietMs: 50 }
  )
  const thumbHeight = () =>
    app.browser.execute(() => document.querySelector('[data-slot="history-thumb"]')?.getBoundingClientRect().height)
  const initialThumb = await thumbHeight()
  assert.ok(initialThumb > 0, 'paged conversation has a position thumb')
  app.result.pagingInput.before = await diagnostic()
  try {
    // Position the actual viewport; its normal scroll handler and edge loading remain real.
    // Do not send another wheel while measuring: that would move the reading position.
    app.result.pagingInput.method =
      'DOM viewport positioning triggers the real scroll/edge path; not physical-wheel acceptance'
    const positioned = await app.browser.execute(() => {
      const scroller = document.querySelector('[data-slot="history-scroll"]')
      scroller.scrollTo({ top: 0, behavior: 'instant' })
      const top = scroller.getBoundingClientRect().top
      const item = [...scroller.querySelectorAll('[data-item-id]')].find(
        (row) => row.getBoundingClientRect().bottom > top
      )
      return {
        top: scroller.scrollTop,
        id: item?.dataset.itemId,
        offset: item ? item.getBoundingClientRect().top - top : null
      }
    })
    assert.equal(positioned.top, 0, 'history viewport reached the older edge')
    assert.ok(positioned.id, 'a stable reading item exists before prepend')
    app.result.prependAnchor = { before: positioned }
    app.result.pagingInput.afterPositioning = await diagnostic()
    await until(
      async () => (await app.browser.$('[data-slot="history-scroll"]').getText()).includes(prompts[0]),
      'older message loaded'
    )
    await until(
      async () =>
        await app.browser.execute(
          () =>
            ![...document.querySelectorAll('[data-slot="history-scroll"] [data-slot="history-content"]')].some((node) =>
              node.textContent.includes('Loading content…')
            )
        ),
      'prepended message bodies hydrated'
    )
    await waitForHistoryContent(app.browser)
    const settled = await settledSample(
      app.browser,
      `reading Item ${positioned.id} offset after prepend`,
      anchorOffset,
      [positioned.id]
    )
    const offset = settled.value
    app.result.prependAnchor.afterOffset = offset
    app.result.prependAnchor.thumb = { before: initialThumb, after: await thumbHeight() }
    assert.equal(app.result.prependAnchor.thumb.after, initialThumb, 'prepending a Turn does not resize the thumb')
    app.result.prependAnchor.samples = settled.samples
    await captureThemes(app, 'anchor-after')
    assert.notEqual(offset, null, 'the reading item remains mounted after prepend')
    assert.ok(
      Math.abs(offset - positioned.offset) <= 2,
      `real older-page hydration preserves the reading item offset: ${JSON.stringify(app.result.prependAnchor)}`
    )
    app.result.assertions.push('Older-page prepend and hydration preserve the same reading item within 2 CSS pixels')
  } finally {
    app.result.pagingInput.final = await diagnostic()
    await app.browser.execute(() => {
      const data = window.__pagingInputDiagnostic
      document.removeEventListener('wheel', data.listener, true)
      document.removeEventListener('scroll', data.listener, true)
      delete window.__pagingInputDiagnostic
    })
    await app.browser.setWindowSize(1280, 850)
  }
  // Loading preserves the reader's anchor. A separate reading movement reveals the older message.
  await app.browser.execute(() =>
    document.querySelector('[data-slot="history-scroll"]').scrollTo({ top: 0, behavior: 'instant' })
  )
  const visibleOlder = await until(
    () =>
      app.browser.execute((prompt) => {
        const viewport = document.querySelector('[data-slot="history-scroll"]')
        const message = [...viewport.querySelectorAll('[data-slot="user-message"]')].find((item) =>
          item.textContent.includes(prompt)
        )
        if (!message) return false
        const view = viewport.getBoundingClientRect()
        const rect = message.getBoundingClientRect()
        return rect.bottom > view.top && rect.top < view.bottom && rect.right > view.left && rect.left < view.right
      }, prompts[0]),
    'oldest user message intersects the history viewport'
  )
  assert.ok(visibleOlder)
  app.result.assertions.push(
    'Older history loads and the first user message is visible after a separate reading movement'
  )
  await captureThemes(app, 'older-loaded')
  await app.browser.$('button=Jump to latest').click()
  await until(
    () =>
      app.browser.execute((prompt) => {
        const viewport = document.querySelector('[data-slot="history-scroll"]')
        const messages = [...viewport.querySelectorAll('[data-slot="user-message"]')]
        const message = messages.at(-1)
        if (!message?.textContent.includes(prompt)) return false
        const view = viewport.getBoundingClientRect()
        const rect = message.getBoundingClientRect()
        return rect.bottom > view.top && rect.top < view.bottom && rect.right > view.left && rect.left < view.right
      }, prompts.at(-1)),
    'latest Turn visible after Jump to latest'
  )
  app.result.assertions.push('Jump to latest returns the reader to the latest Turn before sending')

  const effect = join(app.workspace, 'ordinary.txt')
  await rm(effect, { force: true })
  await sendCompleted(app, 'Paging follow-up in the same session')
  assert.equal((await app.identity()).session, id)
  assert.equal(await readFile(effect, 'utf8'), 'ordinary\n')
  const rows = await turns(app)
  const latest = rows.at(-1)
  const bar = latest.$('[data-slot="turn-line"][aria-expanded="false"]')
  if (await bar.isExisting()) await bar.click()
  await until(async () => (await latest.getText()).includes('Codex peer finished.'), 'follow-up answer visible')
  app.result.assertions.push('The same-Session follow-up displays the provider answer and recreates ordinary.txt')
  await captureThemes(app, 'followup-completed')

  await app.close()
  await app.open()
  await app.browser.$(`[data-session-row-id="${id}"] [role="button"]`).click()
  await until(
    async () =>
      (await app.browser.$('[data-slot="history-scroll"]').getText()).includes('Paging follow-up in the same session'),
    'follow-up restored after restart'
  )
  assert.equal((await app.identity()).session, id)
  app.result.assertions.push('The same-Session follow-up is visible after Quit and restart')
  await captureThemes(app, 'restart')
  app.result.assertions.push(
    'Four UI-sent completed Turns reopen as the latest three; older history loads at the top edge; a same-Session follow-up shows its answer and creates a file, and survives restart'
  )
  // Short messages arrive inline. A separate UI-created long message exercises
  // genuine asynchronous body hydration without replacing the transport/store.
  await app.newSession()
  await app.setup()
  for (const prompt of prompts) {
    const body =
      prompt === prompts[0]
        ? `${prompt}\n\n${Array.from({ length: 32 }, (_, index) => `Older paragraph ${index + 1}. Keep the reading position while this persisted message loads.`).join('\n\n')}`
        : prompt
    await sendCompleted(app, body, prompt)
  }
  const longSession = (await app.identity()).session
  await delayedPrepend(app, longSession, false)
  await delayedPrepend(app, longSession, true)
  await app.newSession()
  await selectSaved(app, longSession)
  const seek = (key) =>
    app.browser.execute((key) => {
      document
        .querySelector('[data-slot="history-scrollbar"]')
        .dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }))
    }, key)
  await seek('Home')
  await until(
    async () =>
      await app.browser.execute(() => {
        const scroller = document.querySelector('[data-slot="history-scroll"]')
        return scroller.scrollTop <= 1 && scroller.textContent.includes('Older paragraph 32.')
      }),
    'seeking to the unloaded first message'
  )
  await seek('End')
  await until(
    async () =>
      await app.browser.execute(() => {
        const scroller = document.querySelector('[data-slot="history-scroll"]')
        return (
          scroller.scrollHeight - scroller.clientHeight - scroller.scrollTop <= 1 &&
          scroller.textContent.includes('Paging fourth message')
        )
      }),
    'seeking back to the live edge'
  )
  app.result.assertions.push(
    'The scrollbar maintains its height across prepend and reaches both ends from a bounded page'
  )
  app.result.assertions.push(
    'Actual delayed history-text responses preserve the reader, including a new reading position chosen during loading'
  )
}
