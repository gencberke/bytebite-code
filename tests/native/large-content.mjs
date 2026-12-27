import { chooseSetting } from './steps/settings-steps.mjs'
import { DatabaseSync } from 'node:sqlite'
import assert from 'node:assert/strict'
import { readClipboard, readClipboardText, writeClipboard } from './os-clipboard.mjs'
import { createHash } from 'node:crypto'
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until, waitForHistoryContent } from './codex-app.mjs'
import { settledSample } from './layout-settling.mjs'
import { clickLatestFork } from './steps/fork-steps.mjs'

const outputSelector = '[data-slot="tool-line"] pre.max-h-64'
const digest = (value) => createHash('sha256').update(value).digest('hex')
const clipboardOptions = { maxBuffer: 32 * 1024 * 1024 }

async function bodyHash(app, selector, paragraphs) {
  return app.browser.executeAsync(
    async (selector, paragraphs, done) => {
      const node = document.querySelector(selector)
      if (!node) return done(null)
      const text = paragraphs
        ? [...node.querySelectorAll(':scope > p')].map((p) => p.textContent).join('\n\n')
        : node.textContent
      const bytes = new TextEncoder().encode(text)
      const hash = await crypto.subtle.digest('SHA-256', bytes)
      done({
        bytes: bytes.length,
        sha256: [...new Uint8Array(hash)].map((b) => b.toString(16).padStart(2, '0')).join('')
      })
    },
    selector,
    !!paragraphs
  )
}

async function exactBody(app, selector, expected, label, paragraphs = false) {
  const actual = await bodyHash(app, selector, paragraphs)
  const wanted = { bytes: Buffer.byteLength(expected), sha256: digest(expected) }
  assert.deepEqual(actual, wanted, `${label} contains all expected bytes`)
  app.result.content ??= []
  app.result.content.push({ label, ...actual })
}

/** Real OS clipboard; preserve prior plain text privately and never log its contents. */
async function exactCopy(app, button, expected, label) {
  const previous = readClipboard(clipboardOptions)
  try {
    assert.ok(await button.isExisting(), `${label} copy control exists`)
    await button.scrollIntoView({ block: 'center' })
    await button.click()
    await until(async () => (await button.getAttribute('aria-label')) === 'Copied', `${label} copy confirmation`)
    const copied = readClipboardText(clipboardOptions)
    assert.ok(copied === expected, `${label} OS clipboard matches every source byte`)
    app.result.clipboard ??= []
    app.result.clipboard.push({ label, bytes: Buffer.byteLength(expected), sha256: digest(expected) })
  } finally {
    writeClipboard(previous, clipboardOptions)
  }
}

/** Reach actual text inside outer/inner viewports; no domain state or events are injected. */
async function visibleMarker(app, selector, marker, horizontal = false) {
  const locate = (selector, marker, horizontal, scroll) => {
    const node = document.querySelector(selector)
    const walker = node && document.createTreeWalker(node, NodeFilter.SHOW_TEXT)
    let text
    while (walker && (text = walker.nextNode())) {
      const start = text.textContent.indexOf(marker)
      if (start < 0) continue
      const range = document.createRange()
      range.setStart(text, start)
      range.setEnd(text, start + marker.length)
      const outer = document.querySelector('[data-slot="history-scroll"]')
      const inner = node.closest('pre.max-h-64')
      const boxBefore = range.getBoundingClientRect()
      const segment = inner && text.parentElement !== inner ? text.parentElement : null
      const skipped = segment && !boxBefore.height
      if (scroll) {
        if (inner) {
          // Skipped output blocks have a box before their text has any glyph geometry.
          const target = skipped ? segment.getBoundingClientRect() : boxBefore
          const clip = inner.getBoundingClientRect()
          inner.scrollTop += target.top - clip.top - 24
          if (horizontal && !skipped) inner.scrollLeft += Math.max(0, target.right - clip.right + 24)
        }
        const top = skipped ? inner.getBoundingClientRect().top + 24 : range.getBoundingClientRect().top
        outer.scrollTop += top - outer.getBoundingClientRect().top - 80
      }
      const box = range.getBoundingClientRect()
      const view = outer.getBoundingClientRect()
      const clip = inner?.getBoundingClientRect() ?? view
      return {
        visible:
          box.height > 0 &&
          box.bottom > Math.max(view.top, clip.top) &&
          box.top < Math.min(view.bottom, clip.bottom) &&
          (!horizontal || (inner.scrollLeft > 0 && box.left >= clip.left - 0.5 && box.right <= clip.right + 0.5)),
        marker,
        top: box.top - view.top,
        skipped: Boolean(skipped)
      }
    }
    return { visible: false, marker }
  }
  const found = await app.browser.execute(locate, selector, marker, horizontal, true)
  if (found.skipped) {
    await until(
      async () => !(await app.browser.execute(locate, selector, marker, horizontal, false)).skipped,
      `${marker} has glyph geometry after bringing its output block into view`
    )
    await app.browser.execute(locate, selector, marker, horizontal, true)
  }
  // Judge visibility once the scrolled layout has settled, not after a fixed number of frames.
  const result =
    found.top === undefined
      ? found
      : (await settledSample(app.browser, `${marker} position`, locate, [selector, marker, horizontal, false])).value
  assert.ok(result.visible, `${marker} actually intersects the reading viewport`)
  app.result.visibleMarkers ??= []
  app.result.visibleMarkers.push(result)
}

async function exactOutputSelection(app, first, last, expected) {
  const selection = await app.browser.execute(
    (selector, first, last) => {
      const node = document.querySelector(selector)
      if (!node) return null
      const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT)
      let start
      let end
      let text
      while ((text = walker.nextNode())) {
        const from = text.data.indexOf(first)
        const to = text.data.indexOf(last)
        if (from !== -1) start = [text, from]
        if (to !== -1) end = [text, to + last.length]
        if (start && end) break
      }
      if (!start || !end) return null
      const selection = getSelection()
      try {
        selection.setBaseAndExtent(...start, ...end)
        return selection.toString()
      } finally {
        selection.removeAllRanges()
      }
    },
    outputSelector,
    first,
    last
  )
  assert.equal(selection, expected, 'native output selection preserves the exact CRLF across a segment boundary')
}

async function openOutput(app) {
  await app.expandWork()
  const line = await until(async () => {
    for (const candidate of await app.browser.$$('[data-slot="tool-line"]'))
      if ((await candidate.getText()).includes('scripts/read-fixture.sh')) return candidate
  }, 'actual command row')
  const disclosure = line.$(':scope > button[aria-expanded]')
  if ((await disclosure.getAttribute('aria-expanded')) === 'false') await disclosure.click()
  await until(
    async () =>
      (await line.$('pre.max-h-64').isExisting()) ||
      (await line.getText()).includes('The visible history exceeds') ||
      (await line.getText()).includes('exceeds the available history memory'),
    'command output loaded or honest failure',
    45000
  )
  return line
}

const userParagraphs = Array.from(
  { length: 1000 },
  (_, i) => `USER ${String(i).padStart(4, '0')} 🙂 Türkçe_日本語. Every paragraph stays available and copyable.`
)
const user = userParagraphs.join('\n\n')
const codeLines = Array.from(
  { length: 1600 },
  (_, i) => `const row${i} = "REPLY ${String(i).padStart(4, '0')} 🙂 Türkçe_日本語 exact source";`
)
const code = codeLines.join('\n')
const reply = `## Large reply\n\n**REPLY_HEAD** keeps ordinary Markdown.\n\n\`\`\`ts\n${code}\n\`\`\`\n\n| Check | Value |\n| --- | --- |\n| Unicode | Türkçe_日本語🙂 |\n\n[Example](https://example.com) and **REPLY_TAIL**.\n`
const outputLines = Array.from({ length: 15000 }, (_, i) => {
  const label = `OUTPUT ${String(i).padStart(5, '0')}`
  if (i === 3000) return `${label} ${'x'.repeat(4096)}OUTPUT_LONG_LINE_TAIL`
  const unicode = i === 0 || i === 7500 || i === 14999 ? ' 🙂 Türkçe_日本語' : ''
  return `${label} ordinary retained command output exactly as emitted.${unicode}`
})
// U+FEFF is literal output at the first byte after the history preview.
const output = `${'x'.repeat(512)}\uFEFF\n${outputLines.map((line, i) => line + (i === 510 ? '\r\n' : '\n')).join('')}OUTPUT_TAIL\n`

export async function largeContent(app) {
  await app.setup()
  await writeFile(join(app.workspace, 'large-reply-source.md'), reply)
  await writeFile(join(app.workspace, 'large-command-source.txt'), output)
  await app.send(user)
  await app.partial()
  await app.gate('continue')
  await app.terminal('completed')
  const id = (await app.identity()).session
  await app.browser.$('button=Show full message').click()
  await exactBody(app, '[data-slot="user-message"] [data-slot="chat-markdown"]', user, 'long user message', true)
  await visibleMarker(app, '[data-slot="user-message"]', 'USER 0000')
  await app.appearance('large-user-start')
  await visibleMarker(app, '[data-slot="user-message"]', 'USER 0500')
  await visibleMarker(app, '[data-slot="user-message"]', 'USER 0999')
  await app.appearance('large-user-end')
  await exactCopy(
    app,
    app.browser.$('[data-slot="user-message"] button[aria-label="Copy message"]'),
    user,
    'long user message'
  )
  await until(
    async () => await app.browser.$('[data-slot="assistant-message"] [data-slot="chat-code-block"] code').isExisting(),
    'full long reply Markdown'
  )
  assert.equal(
    await app.browser.$('[data-slot="assistant-message"] table').isExisting(),
    true,
    'GFM table remains formatted'
  )
  await exactBody(
    app,
    '[data-slot="assistant-message"] [data-slot="chat-code-block"] code',
    code,
    'multi-chunk reply code fence'
  )
  await visibleMarker(app, '[data-slot="assistant-message"]', 'REPLY_HEAD')
  await app.appearance('large-reply-start')
  await visibleMarker(app, '[data-slot="assistant-message"]', 'REPLY 0800')
  await visibleMarker(app, '[data-slot="assistant-message"]', 'REPLY_TAIL')
  await app.appearance('large-reply-end')
  await exactCopy(
    app,
    app.browser.$('[data-slot="assistant-message"] button[aria-label="Copy reply"]'),
    reply,
    'whole Markdown reply'
  )
  await exactCopy(
    app,
    app.browser.$('[data-slot="chat-code-block"] button[aria-label="Copy code"]'),
    code,
    'whole fenced code'
  )
  const line = await openOutput(app)
  await exactBody(app, outputSelector, output, 'multi-chunk command output')
  await visibleMarker(app, outputSelector, 'OUTPUT 00000')
  await app.appearance('large-output-start')
  const selectionEnd = 'OUTPUT 00511'
  await exactOutputSelection(app, 'OUTPUT 00510', selectionEnd, `${outputLines[510]}\r\n${selectionEnd}`)
  await visibleMarker(app, outputSelector, 'OUTPUT_LONG_LINE_TAIL', true)
  await app.browser.execute((selector) => {
    document.querySelector(selector).scrollLeft = 0
  }, outputSelector)
  await visibleMarker(app, outputSelector, 'OUTPUT 07500')
  await visibleMarker(app, outputSelector, 'OUTPUT_TAIL')
  await app.appearance('large-output-end')
  await exactCopy(app, line.$('button[aria-label="Copy output"]'), output, 'whole command output')
  await app.browser.setWindowSize(760, 700)
  await visibleMarker(app, outputSelector, 'OUTPUT_TAIL')
  assert.ok(
    await app.browser.execute((selector) => {
      const output = document.querySelector(selector)
      const outer = document.querySelector('[data-slot="history-scroll"]')
      const box = output.getBoundingClientRect()
      const view = outer.getBoundingClientRect()
      return box.right <= view.right + 1 && box.left >= view.left && output.clientHeight <= 256
    }, outputSelector),
    'narrow output stays in its bounded viewport'
  )
  await app.appearance('large-output-narrow')
  await visibleMarker(app, outputSelector, 'OUTPUT 00000')
  await line.$('button[aria-label="Copy output"], button[aria-label="Copied"]').waitForDisplayed()
  await app.appearance('large-output-narrow-start')
  await app.browser.setWindowSize(1280, 850)
  await app.close()
  await app.open()
  await app.selectSession(id)
  await waitForHistoryContent(app.browser)
  await exactCopy(
    app,
    app.browser.$('[data-slot="assistant-message"] button[aria-label="Copy reply"]'),
    reply,
    'reply after restart'
  )
  const restored = await openOutput(app)
  await exactBody(app, outputSelector, output, 'command output after restart')
  await exactCopy(app, restored.$('button[aria-label="Copy output"]'), output, 'command output after restart')
  app.result.assertions.push(
    'Large user/reply/code/output: complete source, visible head/middle/tail and long output line, source-exact selection/clipboard, Unicode/Markdown, narrow output and restart'
  )
}

export async function retainedLargeOutput(app) {
  await app.setup()
  const chunkLine = 'OUTPUT retained line 🙂 Türkçe_日本語. ' + 'x'.repeat(90) + '\n'
  const full = chunkLine.repeat(Math.ceil((130 * 65536) / Buffer.byteLength(chunkLine))) + 'RETAINED_OUTPUT_TAIL\n'
  const bytes = Buffer.from(full)
  let cut = bytes.length - 8 * 1024 * 1024
  while ((bytes[cut] & 0xc0) === 0x80) cut++
  const expected =
    `[Output truncated: ${cut} bytes dropped]\n` + new TextDecoder('utf-8', { fatal: true }).decode(bytes.subarray(cut))
  await writeFile(join(app.workspace, 'large-command-source.txt'), full)
  await app.send('Retain and copy the large output tail')
  await app.partial()
  await app.gate('continue')
  await app.terminal('completed')
  const id = (await app.identity()).session
  const line = await openOutput(app)
  await app.appearance('retained-output-open')
  await exactBody(app, outputSelector, expected, 'whole retained output and explicit drop notice')
  await visibleMarker(app, outputSelector, 'Output truncated:')
  await visibleMarker(app, outputSelector, 'RETAINED_OUTPUT_TAIL')
  await exactCopy(app, line.$('button[aria-label="Copy output"]'), expected, 'whole retained output and drop notice')
  await app.close()
  await app.open()
  await app.selectSession(id)
  const restored = await openOutput(app)
  await exactBody(app, outputSelector, expected, 'retained output after restart')
  await exactCopy(app, restored.$('button[aria-label="Copy output"]'), expected, 'retained output after restart')
  app.result.assertions.push(
    'All retained UTF-8 output at the existing 8 MiB policy, explicit original-byte loss, exact OS clipboard and restart'
  )
}

/** Only age the closed, private store. All retention choices go through Settings. */
export async function outputRetention(app) {
  await app.setup()
  await writeFile(join(app.workspace, 'large-command-source.txt'), 'retention proof\n'.repeat(8000))
  await app.send('Keep this message after output cleanup')
  await app.partial()
  await app.gate('continue')
  await app.terminal('completed')
  const { session } = await app.identity()
  await app.close()
  const path = join(app.dataDir, 'history.sqlite3')
  const db = new DatabaseSync(path)
  try {
    db.prepare("UPDATE sessions SET payload=json_set(payload,'$.createdAtMs',1,'$.lastActivityAtMs',2) WHERE id=?").run(
      session
    )
  } finally {
    db.close()
  }
  app.scenario = 'ordinary'
  await app.open()
  await app.selectSession(session)
  assert.ok((await (await openOutput(app)).getText()).includes('retention proof'))
  await app.close()
  const unknown = new DatabaseSync(path)
  try {
    unknown.exec("INSERT INTO settings VALUES ('general.deleteOutputAfterDays','20')")
  } finally {
    unknown.close()
  }
  await app.open()
  await app.selectSession(session)
  const line = await openOutput(app)
  assert.ok((await line.getText()).includes('retention proof'))
  const { browser } = app
  // Move back to read the command instead of following the shrinking end.
  await browser.execute(() => {
    const history = document.querySelector('[data-slot="history-scroll"]')
    history.dispatchEvent(new WheelEvent('wheel', { bubbles: true, deltaY: -500 }))
    history.scrollTop = 0
  })
  const rowTop = async () =>
    (
      await settledSample(
        browser,
        'open command position',
        () => document.querySelector('[data-slot="tool-line"]').getBoundingClientRect().top
      )
    ).value
  const before = await rowTop()
  await app.capture('reading-output')
  const setting = (days) => browser.$(`button[aria-label="Delete old command and tool output, ${days}"]`)
  await browser.$('button[aria-label="Settings"]').click()
  await browser.$('aside[aria-label="Settings pages"]').$('button=Archive').click()
  await setting('Off').waitForDisplayed()
  await app.appearance('output-off')
  await chooseSetting(browser, 'Delete old command and tool output', '30 days')
  const dialog = () => browser.$('[role="dialog"]')
  await dialog().waitForDisplayed()
  assert.match(await dialog().getText(), /128 KB/)
  await app.appearance('confirm-output')
  await browser.keys('Escape')
  await dialog().waitForExist({ reverse: true })
  await until(
    () =>
      browser.execute(
        () => document.activeElement?.getAttribute('aria-label') === 'Delete old command and tool output, Off'
      ),
    'Escape restores focus to the output period'
  )
  await chooseSetting(browser, 'Delete old command and tool output', '30 days')
  await dialog().waitForDisplayed()
  await dialog().$('button=Delete output').click()
  await setting('30 days').waitForDisplayed()
  await browser.$('button[aria-label="Close settings"]').click()
  const row = browser.$('[data-slot="tool-line"]')
  await until(
    async () => (await row.getText()).includes('Output deleted to save space'),
    'open row switches to the deletion notice'
  )
  assert.match(await row.getText(), /scripts\/read-fixture.sh/)
  assert.doesNotMatch(await row.getText(), /retention proof|Output truncated|Retry/)
  assert.equal(await row.$('button[aria-label="Copy output"]').isExisting(), false)
  await app.appearance('deleted-output')
  const after = await rowTop()
  app.result.readingPosition = { before, after }
  assert.ok(Math.abs(after - before) < 3, `open command moved from ${before} to ${after}`)
  const follow = async (text) => {
    await app.send(text)
    await until(async () => (await browser.$$('[data-turn-status="completed"]')).length === 2, 'follow-up completed')
  }
  await clickLatestFork(browser)
  await browser.$('[data-slot="fork-marker"][data-direction="from"]').waitForDisplayed()
  await follow('Follow the cleaned fork')
  await app.selectSession(session)
  await follow('Resume the cleaned original')
  const methods = (await app.records()).filter((r) => r.direction === 'out').map((r) => r.message.method)
  assert.ok(methods.includes('thread/fork') && methods.includes('thread/resume'))
  app.result.assertions.push(
    'Unknown period kept the saved command. Confirmed deletion updated its open row. Both fork and resume completed.'
  )
}
