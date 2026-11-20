import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until, waitForHistoryContent } from './codex-app.mjs'
import { settledSample } from './layout-settling.mjs'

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
  const previous = execFileSync('/usr/bin/pbpaste', clipboardOptions)
  try {
    assert.ok(await button.isExisting(), `${label} copy control exists`)
    await button.scrollIntoView({ block: 'center' })
    await button.click()
    await until(async () => (await button.getAttribute('aria-label')) === 'Copied', `${label} copy confirmation`)
    const copied = execFileSync('/usr/bin/pbpaste', { ...clipboardOptions, encoding: 'utf8' })
    assert.ok(copied === expected, `${label} OS clipboard matches every source byte`)
    app.result.clipboard ??= []
    app.result.clipboard.push({ label, bytes: Buffer.byteLength(expected), sha256: digest(expected) })
  } finally {
    execFileSync('/usr/bin/pbcopy', { ...clipboardOptions, input: previous })
  }
}

/** Reach actual text inside outer/inner viewports; no domain state or events are injected. */
async function visibleMarker(app, selector, marker) {
  const locate = (selector, marker, scroll) => {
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
      if (scroll) {
        if (inner) inner.scrollTop += range.getBoundingClientRect().top - inner.getBoundingClientRect().top - 24
        outer.scrollTop += range.getBoundingClientRect().top - outer.getBoundingClientRect().top - 80
      }
      const box = range.getBoundingClientRect()
      const view = outer.getBoundingClientRect()
      const clip = inner?.getBoundingClientRect() ?? view
      return {
        visible: box.bottom > Math.max(view.top, clip.top) && box.top < Math.min(view.bottom, clip.bottom),
        marker,
        top: box.top - view.top
      }
    }
    return { visible: false, marker }
  }
  const found = await app.browser.execute(locate, selector, marker, true)
  // Judge visibility once the scrolled layout has settled, not after a fixed number of frames.
  const result =
    found.top === undefined
      ? found
      : (await settledSample(app.browser, `${marker} position`, locate, [selector, marker, false])).value
  assert.ok(result.visible, `${marker} actually intersects the reading viewport`)
  app.result.visibleMarkers ??= []
  app.result.visibleMarkers.push(result)
}

async function openOutput(app) {
  await app.expandWork()
  const line = await until(async () => {
    for (const candidate of await app.browser.$$('[data-slot="tool-line"]'))
      if ((await candidate.getText()).includes('Read fixture.txt and write the requested file')) return candidate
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
const outputLines = Array.from(
  { length: 15000 },
  (_, i) => `OUTPUT ${String(i).padStart(5, '0')} 🙂 Türkçe_日本語 ordinary retained command output.`
)
// U+FEFF is literal output at the first byte after the history preview.
const output = `${'x'.repeat(512)}\uFEFF\n${outputLines.join('\n')}\nOUTPUT_TAIL\n`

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
    'Large user/reply/code/output: complete source, visible head/middle/tail, exact OS clipboard, Unicode/Markdown, narrow output and restart'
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
