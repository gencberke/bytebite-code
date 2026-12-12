import assert from 'node:assert/strict'
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'

const previous = 'Codex peer is working.'
const title = 'Authoritative covered reply'
const sections = Array.from(
  { length: 8 },
  (_, index) => `Revision section ${index + 1} replaces the live answer completely. Türkçe 日本語 🙂.`
)
const replacement = `## ${title}\n\n${sections.map((section) => `**${section}**`).join('\n\n')}\n`
const answer = '[data-slot="assistant-message"]'
const copy = 'button[aria-label="Copy reply"]'
const settings = '[data-slot="settings-page"]'

export const replacementComparison = {
  fixtures: [['session-timeline/history-content', 'loadingReplacement']],
  pairs: [
    {
      id: 'loading-reply',
      design: ['session-timeline_history-content-loadingReplacement', 'loadingReply'],
      app: ['covered-replacement-loading', 'loadingReply'],
      labels: ['Fixture', 'Test app']
    }
  ]
}

async function holdReplacement(browser, sessionId) {
  await browser.execute(
    (sessionId, replacement) => {
      const original = window.fetch
      const target = window.__TAURI_INTERNALS__.convertFileSrc('read_history_text', 'ipc')
      let release
      const gate = new Promise((resolve) => {
        release = resolve
      })
      const state = { original, release, held: 0 }
      window.__coveredReplacement = state
      window.fetch = async function (...args) {
        const response = await original.apply(this, args)
        if (String(args[0]) === target && response.ok) {
          const chunk = await response
            .clone()
            .json()
            .catch(() => null)
          // A mounted lease may already own the preview and request only the missing suffix.
          if (
            chunk?.sessionId === sessionId &&
            Number(chunk.totalBytes) === new TextEncoder().encode(replacement).byteLength &&
            chunk.text &&
            replacement.endsWith(chunk.text)
          ) {
            state.held++
            await gate
          }
        }
        return response
      }
    },
    sessionId,
    replacement
  )
}

const held = (browser) => browser.execute(() => window.__coveredReplacement?.held ?? 0)
const releaseReplacement = (browser) =>
  browser.execute(() => {
    const state = window.__coveredReplacement
    if (!state) return
    window.fetch = state.original
    delete window.__coveredReplacement
    state.release()
  })

function readAnswer(browser, item) {
  return browser.execute((item) => {
    const row = document.querySelector(item)
    const body = row?.querySelector('[data-slot="assistant-message"] [data-slot="chat-markdown"]')
    return {
      text: body?.textContent,
      blocks: Array.from(body?.querySelectorAll('h2, h3, p') ?? [], (node) => node.textContent),
      loading: row?.querySelector('[data-slot="history-content"]')?.textContent?.trim(),
      copyReady: !!row?.querySelector('button[aria-label="Copy reply"]:not([disabled])')
    }
  }, item)
}

async function checkCopy(browser, item) {
  await browser.execute(() => {
    const clipboard = navigator.clipboard
    const previous = Object.getOwnPropertyDescriptor(clipboard, 'writeText')
    const writes = []
    Object.defineProperty(clipboard, 'writeText', {
      configurable: true,
      value: async (text) => {
        writes.push(text)
      }
    })
    window.__coveredReplacementClipboard = {
      writes,
      restore: () => {
        if (previous) Object.defineProperty(clipboard, 'writeText', previous)
        else delete clipboard.writeText
      }
    }
  })
  try {
    const button = browser.$(`${item} ${copy}`)
    await button.scrollIntoView({ block: 'center' })
    await button.click()
    await until(() => browser.$(`${item} button[aria-label="Copied"]`).isExisting(), 'reply shows Copied')
    assert.deepEqual(await browser.execute(() => window.__coveredReplacementClipboard.writes), [replacement])
  } finally {
    await browser.execute(() => {
      window.__coveredReplacementClipboard.restore()
      delete window.__coveredReplacementClipboard
    })
  }
}

export async function coveredReplacement(app, { shot }) {
  const { browser } = app
  assert.ok(Buffer.byteLength(replacement) > 512, 'the authoritative reply requires a body read')
  await app.setup()
  // The existing large-content peer emits its short live delta and, upon continue,
  // completes that same assistant item with this file's authoritative Markdown.
  await writeFile(join(app.workspace, 'large-reply-source.md'), replacement)
  await writeFile(join(app.workspace, 'large-command-source.txt'), 'The scripted command finished.\n')
  await app.send('Replace the live answer with an authoritative reply while Settings is open')
  const live = await until(async () => {
    const marker = await browser.execute(
      (answer, previous) => {
        const reply = document.querySelector(answer)
        const markdown = reply?.querySelector('[data-slot="chat-markdown"]')
        const turn = reply?.closest('[data-turn-status="working"]')
        const itemId = reply?.closest('[data-item-id]')?.dataset.itemId
        return markdown?.textContent === previous && turn && itemId
          ? { sessionId: turn.dataset.sessionId, turnId: turn.dataset.turnId, itemId }
          : null
      },
      answer,
      previous
    )
    return marker && (await browser.$(answer).isDisplayed()) ? marker : false
  }, 'short live reply displayed')
  const turn = `[data-turn-id="${live.turnId}"]`
  const item = `${turn} [data-item-id="${live.itemId}"]`
  const extraRegions = { reply: `${item} ${answer}` }
  const appearance = await browser.execute(() => ({
    motion: document.documentElement.dataset.motion,
    dark: document.documentElement.classList.contains('dark')
  }))
  await shot(app, 'covered-replacement-live', { extraRegions })
  await browser.execute(({ motion, dark }) => {
    if (motion === undefined) delete document.documentElement.dataset.motion
    else document.documentElement.dataset.motion = motion
    document.documentElement.classList.toggle('dark', dark)
  }, appearance)

  await holdReplacement(browser, live.sessionId)
  try {
    await browser.$('button[aria-label="Settings"]').click()
    await browser.$(settings).waitForDisplayed()
    await app.gate('continue')
    await until(() => held(browser), 'host returned the actual authoritative reply body')
    await browser.$(`${turn}[data-turn-status="completed"]`).waitForExist()
    assert.ok(await browser.$(settings).isDisplayed(), 'the authoritative reply arrived behind Settings')

    await browser.$('button[aria-label="Close settings"]').click()
    await browser.$(settings).waitForExist({ reverse: true })
    const pending = await until(async () => {
      const state = await readAnswer(browser, item)
      return state.loading?.includes('Loading content…') ? state : false
    }, 'visible Loading under the covered reply')
    assert.equal(pending.text, previous, 'the exact previous reply stays visible while its replacement loads')
    assert.equal(pending.copyReady, false, 'a previous or partial reply cannot be copied as final')
    assert.ok(await browser.$(`${item} ${answer}`).isDisplayed())
    assert.ok(await browser.$(`${item} [data-slot="history-content"]`).isDisplayed())
    const heldResponses = await held(browser)
    assert.ok(heldResponses > 0, 'the real body is still held after dismissal')
    app.result.coveredReplacement = { ...live, heldResponses, pending }
    await shot(app, 'covered-replacement-loading', { pendingHistory: true, extraRegions: { loadingReply: item } })
  } finally {
    await releaseReplacement(browser)
  }

  const final = await until(async () => {
    const state = await readAnswer(browser, item)
    return !state.loading && state.copyReady ? state : false
  }, 'the authoritative reply is ready after release')
  assert.deepEqual(final.blocks, [title, ...sections], 'every part of the new reply is rendered on the same item')
  await shot(app, 'covered-replacement-final', { extraRegions })
  await checkCopy(browser, item)
  app.result.assertions.push(
    'After Settings closes, the previous reply and Loading stay visible without Copy until the real body is ready.',
    'The same item renders the full authoritative reply and Copied writes its exact Markdown.'
  )
}
