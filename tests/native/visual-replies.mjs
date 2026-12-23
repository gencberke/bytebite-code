import assert from 'node:assert/strict'
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { jsonLines, until, waitForHistoryContent } from './codex-app.mjs'
import { readFixturePair, renderFixturePair } from './fixture-pair.mjs'

const reply = [
  'At **18 requests/s**, five connections cannot keep up. Try increasing the pool to eight.',
  '',
  '```visual',
  '<label>Connections<input type="range" name="pool" min="1" max="12" value="5"></label>',
  '<section data-tab="Capacity"><p>Requests served per second</p><meter aria-label="Requests served per second" max="30" data-expr="pool / 0.4"></meter><p>Queue growth: <output data-expr="max(0, 18 - pool / 0.4)"></output> requests/s</p></section>',
  '<section data-tab="Assumptions"><p>Each request holds one connection for 400 ms.</p></section>',
  '<details><summary>Why eight?</summary><p>Seven can serve 17.5 requests/s. Eight can serve 20.</p></details>',
  '```',
  '',
  '```mermaid',
  'flowchart LR',
  'A[Requests] --> B[Queue] --> C[Pool] --> D[Database]',
  '```',
  '',
  'The maximum throughput depends on the connection count and query duration.',
  '',
  '```math',
  'R = \\frac{n}{t}',
  '```',
  '',
  '```ts',
  'const capacity = (connections: number) => connections / 0.4',
  '```',
  '',
  '| Connections | Requests/s |',
  '| ---: | ---: |',
  '| 5 | 12.5 |',
  '| 8 | 20 |',
  '| 12 | 30 |',
  '',
  '```html',
  '<button>Example only</button>',
  '```',
  '',
  '```visual',
  '<script>window.visualScriptRan = true</script><img src="https://example.invalid/test.png">',
  '```',
  '',
  'End of the explanation.'
].join('\n')

const block = '[data-slot="chat-code-block"]'
const parts = {
  visual: block + ':has([data-slot="visual-content"])',
  diagram: block + ':has([aria-label="Expand diagram"] svg)',
  formula: block + ':has(math mfrac)',
  code: block + ':has(pre code span[style*="--syntax-"])',
  table: '[data-slot="canvas-table"]'
}

export async function visualReplies(app, shot, themes, settle) {
  const { browser, control } = app
  await writeFile(
    join(control, 'measure-stream.json'),
    JSON.stringify({ reply, fragments: 32, perTick: 2, intervalMs: 48 })
  )
  await app.setup()
  await app.send('Show how changing a connection pool affects queue growth.')
  await until(
    async () =>
      (await jsonLines(join(control, 'peer.jsonl'))).some((entry) => entry.stage === 'measure-stream-emitted'),
    'scripted stream emitted'
  )
  await until(
    async () => (await app.text()).includes('End of the explanation.'),
    'source reached the end during streaming'
  )
  assert.equal(await browser.$('[data-slot="visual-content"],[aria-label="Expand diagram"],math').isExisting(), false)
  await app.gate('continue')
  await until(async () => (await app.state()) === 'completed', 'visual reply settled')
  const session = (await app.identity()).session
  const field = () => browser.$('textarea[aria-label="Message"]')
  await field().setValue('Preserve this draft')
  const center = async (selector) =>
    browser.execute((selector) => {
      document.querySelector(selector)?.scrollIntoView({ block: 'center', behavior: 'instant' })
    }, selector)
  const capture = async (name, keys) => {
    for (const key of keys) await browser.$(parts[key]).waitForExist({ timeout: 10000 })
    if (keys.includes('code')) {
      const hues = await browser.execute(
        (selector) =>
          new Set(Array.from(document.querySelectorAll(selector + ' code span'), (span) => span.style.color)).size,
        parts.code
      )
      assert.ok(hues >= 3, 'the TypeScript example has distinct keyword, function and number colors')
    }
    for (const palette of ['', 'warm', 'cool']) {
      await browser.execute((palette) => {
        if (palette) document.documentElement.dataset.palette = palette
        else delete document.documentElement.dataset.palette
      }, palette)
      await shot(app, name + (palette ? '-' + palette : ''), { extraRegions: parts })
    }
    await browser.execute(() => {
      delete document.documentElement.dataset.palette
    })
  }
  await center('[data-slot="assistant-message"] p')
  await capture('visual-app', ['visual', 'diagram'])
  const slider = browser.$('[role="slider"][aria-label="Connections"]')
  await slider.click()
  await browser.keys('End')
  await until(async () => (await browser.$('output').getText()) === '0', 'slider recalculates the queue')
  await browser.$(parts.visual + ' [aria-label="Show code"]').click()
  await shot(app, 'visual-source')
  await browser.$('[aria-label="Show visual"]').click()
  assert.equal(await browser.$('output').getText(), '0')
  await browser.$('button=Assumptions').click()
  await browser.$('p*=400 ms').waitForDisplayed()
  await browser.$('button=Capacity').click()
  await browser.$('summary').click()
  await browser.$('details[open]').waitForExist()
  await browser.$('button[aria-label="Expand visual"]').click()
  await browser.$('[role="dialog"] output').waitForDisplayed()
  assert.equal(await browser.$('[role="dialog"] output').getText(), '0')
  await browser.$('[role="dialog"] details[open]').waitForDisplayed()
  await shot(app, 'expanded-visual', { keepFocus: true })
  await browser.$('[role="dialog"] summary').click()
  await browser.$('details[open]').waitForExist({ reverse: true })
  await browser.keys('Escape')
  await browser.$('[role="dialog"]').waitForExist({ reverse: true })
  await browser.$('button[aria-label="Expand diagram"]').click()
  await browser.$('[role="dialog"]').waitForDisplayed()
  await browser.keys('Escape')
  await browser.$('[role="dialog"]').waitForExist({ reverse: true })
  await center('[data-slot="assistant-message"] p')
  // Let WebKit finish scrolling and restore focus from the dismissed dialog before selecting.
  await settle(browser)
  const selectRate = () =>
    browser.execute(() => {
      const node = document.querySelector('[data-slot="assistant-message"] p strong')
      document.activeElement?.blur?.()
      const range = document.createRange()
      range.selectNodeContents(node)
      const selection = getSelection()
      selection.removeAllRanges()
      selection.addRange(range)
      node.dispatchEvent(new PointerEvent('pointerup', { bubbles: true }))
    })
  await selectRate()
  await until(() => browser.$('button=Ask in chat').isDisplayed(), 'quote offered on selected text')
  await browser.execute(() => getSelection().removeAllRanges())
  await browser.$('button=Ask in chat').waitForExist({ reverse: true })
  await selectRate()
  await until(() => browser.$('button=Ask in chat').isDisplayed(), 'quote offered on reselection')
  await shot(app, 'quote-selection', { keepFocus: true })
  await browser.keys('Tab')
  assert.equal(await browser.execute(() => document.activeElement?.textContent.trim()), 'Ask in chat')
  // The embedded driver's untrusted Enter does not activate a native button.
  await browser.$('button=Ask in chat').click()
  const note = () => browser.$('textarea[aria-label="Quote comment"]')
  const editQuote = (n) => browser.$(`button[aria-label^="Edit quote ${n}:"]`)
  await note().waitForDisplayed()
  assert.ok(await note().isFocused(), 'the field is ready to type in')
  assert.equal(
    await browser.execute(() => [...(CSS.highlights.get('quoted-passage') ?? [])].join('')),
    '18 requests/s',
    'the passage stays marked while asking'
  )
  const oneLine = await note().getSize('height')
  await note().setValue('Check the rate against the pool size and say which one runs out first. '.repeat(3))
  await until(async () => (await note().getSize('height')) > oneLine * 2, 'the field grows with its text')
  assert.ok(
    await browser.execute(() => {
      const card = document.querySelector('[data-slot="popover-content"]').getBoundingClientRect()
      const add = document.querySelector('button[aria-label="Add to draft"]').getBoundingClientRect()
      return add.top >= card.top && add.bottom <= card.bottom
    }),
    'a long comment near the top of the window keeps its add button in view'
  )
  await shot(app, 'quote-editor-grown', { keepFocus: true })
  await note().setValue('Check the rate')
  await until(async () => (await note().getSize('height')) === oneLine, 'the field shrinks back to one line')
  await shot(app, 'quote-editor', { keepFocus: true })
  await browser.$('button[aria-label="Add to draft"]').click()
  await editQuote(1).waitForDisplayed()
  await until(() => field().isFocused(), 'adding a quote returns to the draft')
  assert.equal(await field().getValue(), 'Preserve this draft')
  await selectRate()
  await browser.$('button=Ask in chat').click()
  await note().setValue('Compare with last week')
  await browser.keys('Enter')
  await editQuote(2).waitForDisplayed()
  await editQuote(1).click()
  assert.equal(await note().getValue(), 'Check the rate')
  await note().setValue('Check the peak rate')
  await browser.$('button[aria-label="Save changes"]').click()
  await until(async () => (await editQuote(1).getText()).includes('Check the peak rate'), 'first note updated')
  assert.match(await editQuote(2).getText(), /Compare with last week/)
  await shot(app, 'quote-draft')
  await editQuote(1).click()
  await shot(app, 'quote-edit', { keepFocus: true })
  await note().setValue('Do not keep this')
  await browser.$('[aria-label="Edit quote"] button[aria-label="Cancel"]').click()
  assert.match(await editQuote(1).getText(), /Check the peak rate/)
  await browser.$('[aria-label="Remove quote 1"]').click()
  await editQuote(2).waitForExist({ reverse: true })
  assert.match(await editQuote(1).getText(), /Compare with last week/)
  await center('[data-slot="canvas-table"]')
  await capture('technical-app', ['formula', 'code', 'table'])
  const copyVisibility = (focused) =>
    browser.execute((focused) => {
      const table = document.querySelector('[data-slot="canvas-table"]')
      const copy = [...table.querySelectorAll('button')].find((b) => b.textContent.includes('Copy as CSV'))
      if (focused && !table.matches(':focus-within')) return false
      const visible = !matchMedia('(hover: hover)').matches || focused || table.matches(':hover')
      return getComputedStyle(copy.parentElement).opacity === (visible ? '1' : '0')
    }, focused)
  assert.ok(await copyVisibility(false), 'copy controls are quiet at rest on hover devices')
  await browser.execute(() => document.querySelector('[data-slot="canvas-table"] button').focus())
  await settle(browser)
  assert.equal(await browser.execute(() => document.activeElement?.textContent.trim()), 'Copy as Markdown')
  // An inactive WebKit window can change activeElement without matching :focus-within.
  app.result.tableFocusVerified = await browser.execute(() => document.hasFocus())
  if (app.result.tableFocusVerified) {
    assert.ok(await copyVisibility(true), 'keyboard focus reveals the copy controls')
    await shot(app, 'table-copy', { keepFocus: true })
  }
  await browser.$('[aria-label="Expand table"]').click()
  await browser.$('[aria-label="Sort Connections ascending"]').click()
  await browser.$('[aria-label="Sort Connections descending"]').click()
  assert.equal(await browser.$('[role="dialog"] tbody tr:first-child td').getText(), '12')
  await shot(app, 'sorted-table', { keepFocus: true })
  await browser.keys('Escape')
  await browser.$('[role="dialog"]').waitForExist({ reverse: true })
  await center('[data-slot="assistant-message"] [data-slot="chat-code-block"]:last-of-type')
  await until(
    async () =>
      browser.execute(() =>
        document.querySelector('[data-slot="assistant-message"]').textContent.includes('Preview unavailable')
      ),
    'unsupported preview falls back'
  )
  assert.ok(
    await browser.execute(() => {
      const root = document.querySelector('[data-slot="assistant-message"]')
      return (
        !window.visualScriptRan &&
        !root.querySelector('script,img,iframe') &&
        root.textContent.includes('<button>Example only</button>')
      )
    })
  )
  await settle(browser)
  await browser.execute(() =>
    Array.from(document.querySelectorAll('[data-slot="chat-code-block"]'))
      .find((el) => el.textContent.includes('Preview unavailable'))
      ?.scrollIntoView({ block: 'center', behavior: 'instant' })
  )
  await shot(app, 'source-fallback')
  await app.newSession()
  await editQuote(1).waitForExist({ reverse: true })
  await app.selectSession(session, { expand: false })
  await waitForHistoryContent(browser)
  await center('[data-slot="assistant-message"] p')
  await browser.$(parts.visual).waitForExist()
  assert.equal(await slider.getAttribute('aria-valuenow'), '5')
  assert.match(await editQuote(1).getText(), /Compare with last week/)
  assert.equal(await field().getValue(), 'Preserve this draft')
  assert.equal(
    (await app.records()).filter((entry) => entry.direction === 'out' && entry.message.method === 'turn/start').length,
    1
  )
  app.result.assertions.push(
    'One initial Turn, bounded fallback, local controls and table sort, quote preserves draft, history restores original inputs.'
  )
  const size = await browser.getWindowSize()
  try {
    await browser.setWindowSize(820, 840)
    await center('[data-slot="assistant-message"] p')
    await shot(app, 'narrow-app', { extraRegions: parts })
    await center('[data-slot="canvas-table"]')
    await shot(app, 'narrow-technical', { extraRegions: parts })
    assert.ok(
      await browser.execute(() =>
        Array.from(document.querySelectorAll('[data-slot="visual-content"], [data-slot="canvas-table"]')).every(
          (element) => element.scrollWidth <= element.clientWidth + 1
        )
      ),
      'the reply stays inside the narrow column'
    )
  } finally {
    await browser.setWindowSize(size.width, size.height)
  }
  await center('[data-slot="assistant-message"] p')
  await settle(browser)
  await selectRate()
  await browser.$('button=Ask in chat').click()
  await note().setValue('Test the limit')
  await browser.$('button[aria-label="Add to draft"]').click()
  await editQuote(2).waitForDisplayed()
  await browser.$('button[aria-label="Send"]').click()
  const starts = async () =>
    (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/start')
  await until(async () => (await starts()).length === 2, 'explicit send delivers one follow-up')
  const input = (await starts())[1].message.params.input
  assert.equal(input.length, 1)
  assert.equal(
    input[0].text,
    'Preserve this draft\n\n> 18 requests/s\n\nCompare with last week\n\n> 18 requests/s\n\nTest the limit'
  )
  await editQuote(1).waitForExist({ reverse: true })
  await app.gate('continue')
  await until(async () => (await app.state()) === 'completed', 'quoted reply settled')
  assert.equal((await starts()).length, 2)
  app.result.assertions.push(
    'The two remaining quotes and comments reached the peer in order, once, and cleared on send.'
  )
  const origin = await browser.getUrl()
  try {
    await browser.url(
      new URL('/fixtures.html?file=components/composer/composer&state=withQuotes&bare=1&motion=reduced', origin).href
    )
    await browser.$('[data-fixture-state="ready"]').waitForExist()
    await editQuote(2).waitForDisplayed()
    await shot(app, 'quote-draft-target')
    await editQuote(1).click()
    await note().waitForDisplayed()
    await shot(app, 'quote-editor-target', { keepFocus: true })
    for (const [name, keys] of [
      ['visual', ['visual', 'diagram']],
      ['technical', ['formula', 'code', 'table']]
    ]) {
      const state = name + 'Reply'
      await browser.url(
        new URL(
          '/fixtures.html?file=components/session-timeline/chat-markdown&state=' + state + '&bare=1&motion=reduced',
          origin
        ).href
      )
      await until(
        () =>
          browser.execute(
            (state) =>
              location.search.includes('state=' + state) && !!document.querySelector('[data-fixture-state="ready"]'),
            state
          ),
        'visual fixture ready'
      )
      await capture(name + '-target', keys)
      const captures = new Map(app.result.captures.map((item) => [item.name, { ...item, dir: app.output }]))
      for (const key of keys)
        for (const suffix of ['', '-warm', '-cool']) {
          const pair = { id: key, design: [name + '-target' + suffix, key], app: [name + '-app' + suffix, key] }
          for (const [theme, images] of await readFixturePair(captures, pair, themes)) {
            const png = await renderFixturePair(browser, images, ['Pending design', 'Test app'], theme)
            await writeFile(join(app.output, key + '-pair-' + theme + suffix + '.png'), png)
          }
        }
    }
  } finally {
    await browser.url(origin)
    await browser.$('[data-engine-ready="true"]').waitForExist()
  }
}
