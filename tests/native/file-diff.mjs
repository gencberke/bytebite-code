import assert from 'node:assert/strict'
import { readClipboard, readClipboardText, writeClipboard } from './os-clipboard.mjs'
import { readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'

/** Observe visible rows across the original renderer and the library's shadow boundary. */
export async function fileDiffRows(app, index) {
  return app.browser.execute((index) => {
    const body = document
      .querySelectorAll('[data-slot="file-change-card"]')
      [index]?.querySelector('[data-slot="diff-lines"]')
    const shadow = body?.querySelector('diffs-container')?.shadowRoot
    if (shadow)
      return [...shadow.querySelectorAll('[data-line]')].map((line) => {
        const indicator = getComputedStyle(line, '::before').content
        return [
          line.getAttribute('data-line'),
          indicator === '"+"' ? '+' : indicator === '"-"' ? '-' : ' ',
          line.textContent.replace(/\n$/, '')
        ]
      })
    return [...(body?.children ?? [])]
      .filter((row) => row.children.length === 3)
      .map((row) => [...row.children].map((column) => column.textContent))
  }, index)
}

/** Actual OS clipboard check; restore prior plain text without logging or saving it. */
export async function copyFileDiff(app, index, expected) {
  const previous = readClipboard()
  try {
    const card = (await app.browser.$$('[data-slot="file-change-card"]'))[index]
    const button = card.$('button[aria-label="Copy diff"]')
    await button.click()
    await until(async () => (await button.getAttribute('aria-label')) === 'Copied', 'Copy diff confirmation', 2500)
    assert.ok(readClipboardText() === expected, 'OS clipboard exactly matches the expected diff')
    app.result.copiedDiffs ??= []
    app.result.copiedDiffs.push({ index, expected })
  } finally {
    writeClipboard(previous)
  }
}

const unicode = '🙂Türkçe_日本語'.repeat(500)

async function diffScroll(app, top) {
  return app.browser.execute((top) => {
    const body = document.querySelector('[data-slot="file-change-card"] [data-slot="diff-lines"]')
    const scroller = body.firstElementChild
    scroller.scrollTo({ top: top === 'end' ? scroller.scrollHeight : top, behavior: 'instant' })
    return { top: scroller.scrollTop, height: scroller.clientHeight, total: scroller.scrollHeight }
  }, top)
}

export async function prepareLargeDiff(app) {
  await app.setup()
  await writeFile(
    join(app.workspace, 'large.txt'),
    Array.from({ length: 10000 }, (_, i) => `${i >= 5000 && i < 9999 ? 'line' : 'old'} ${i + 1}\n`).join('')
  )
  await app.send('Update the large diff sample')
  await app.partial()
  await app.gate('continue')
  await app.terminal('completed')
  const card = app.browser.$('[data-slot="file-change-card"]')
  await card.waitForDisplayed()
  assert.match(await card.getText(), /Edited\s*large\.txt\s*\+5001\s*−5001/)
  return card
}

export async function largeFileDiff(app) {
  const card = await prepareLargeDiff(app)
  await card.$('button').click()
  await until(
    async () => (await fileDiffRows(app, 0)).some((row) => row[2] === 'old 1'),
    'first large diff row rendered'
  )
  const firstRows = await fileDiffRows(app, 0)
  assert.ok(firstRows.length < 500, 'the 10003-line diff mounts only a small viewport window')
  await app.browser.execute(() => {
    document.activeElement?.blur?.()
    const line = document
      .querySelector('[data-slot="diff-lines"] diffs-container')
      .shadowRoot.querySelector('[data-line]')
    getSelection().collapse(line, 0)
  })
  await app.browser.keys([process.platform === 'darwin' ? 'Meta' : 'Control', 'a'])
  const passage = await app.browser.execute(() => {
    const text = getSelection().toString()
    getSelection().removeAllRanges()
    return text.slice(0, 100)
  })
  assert.match(passage, /^old 1\nold 2\n/, 'Select All stays inside the rendered code column without line numbers')
  await app.appearance('large-diff-start')
  const geometry = await diffScroll(app, 'end')
  app.result.diffWindow = { geometry, startMounted: firstRows.length }
  try {
    await until(
      async () => (await fileDiffRows(app, 0)).some((row) => row[2] === 'new 10000'),
      'last large diff row rendered'
    )
  } catch (error) {
    app.result.diffWindow.after = await app.browser.execute(() => {
      const body = document.querySelector('[data-slot="file-change-card"] [data-slot="diff-lines"]')
      const scroll = body.firstElementChild
      const shadow = body.querySelector('diffs-container').shadowRoot
      return {
        top: scroll.scrollTop,
        total: scroll.scrollHeight,
        height: scroll.clientHeight,
        lastRows: [...shadow.querySelectorAll('[data-line]')].slice(-6).map((row) => ({
          number: row.getAttribute('data-line'),
          text: row.textContent.slice(0, 80),
          top: row.getBoundingClientRect().top
        })),
        layers: [
          scroll,
          scroll.firstElementChild,
          body.querySelector('diffs-container'),
          shadow.querySelector('[data-code]')
        ].map((node) => ({
          tag: node.tagName,
          height: node.getBoundingClientRect().height,
          scrollHeight: node.scrollHeight,
          style: node.getAttribute('style')
        }))
      }
    })
    throw error
  }
  const endRows = await fileDiffRows(app, 0)
  assert.ok(endRows.length < 500)
  assert.ok(endRows.some((row) => row[0] === '10000' && row[1] === '+' && row[2] === 'new 10000'))
  await app.appearance('large-diff-end')
  const lineHeight = await app.browser.execute(() =>
    Number.parseFloat(
      getComputedStyle(document.querySelector('diffs-container').shadowRoot.querySelector('[data-line]')).lineHeight
    )
  )
  await diffScroll(app, 8999 * lineHeight)
  await until(
    async () => (await fileDiffRows(app, 0)).some((row) => row[2] === unicode),
    'complete long Unicode row rendered'
  )
  await app.browser.setWindowSize(760, 700)
  await app.appearance('large-diff-unicode-narrow')
  assert.ok(
    await app.browser.execute(() => {
      const body = document.querySelector('[data-slot="file-change-card"] [data-slot="diff-lines"]')
      const scroller = body.firstElementChild
      return scroller.scrollWidth <= scroller.clientWidth + 1 && body.getBoundingClientRect().right <= innerWidth
    }),
    'wrapped Unicode diff stays inside its narrow viewport'
  )
  const expected = [
    ...Array.from({ length: 5000 }, (_, i) => `-old ${i + 1}`),
    ...Array.from({ length: 5000 }, (_, i) => `+${i === 3999 ? unicode : `new ${i + 1}`}`),
    '...',
    ' line 9999',
    '-old 10000',
    '+new 10000'
  ].join('\n')
  await copyFileDiff(app, 0, expected)
  const body = await readFile(join(app.workspace, 'large.txt'), 'utf8')
  assert.ok(body.includes(unicode + '\n') && body.endsWith('new 10000\n'))
  await card.$('button').click()
  assert.equal(await card.$('[data-slot="diff-lines"]').isExisting(), false)
  await card.$('button').click()
  await until(
    async () => (await fileDiffRows(app, 0)).some((row) => row[2] === 'old 1'),
    'reopened diff returns to first viewport'
  )
  app.result.diffWindow = {
    geometry,
    startMounted: firstRows.length,
    endMounted: endRows.length,
    totalRows: 10003,
    unicodeCharacters: unicode.length
  }
  app.result.assertions.push(
    'Real provider large multi-hunk patch, bounded mounted rows, first/last/long Unicode, narrow wrap, reopen and exact OS clipboard'
  )
}

export async function unavailableFileDiff(app) {
  await app.setup()
  await app.send('Finish with an unavailable provider patch')
  await app.partial()
  await app.gate('continue')
  await app.terminal('completed')
  const card = app.browser.$('[data-slot="file-change-card"]')
  await card.$('button').click()
  assert.match(await card.getText(), /Line diff unavailable\./)
  assert.doesNotMatch(await card.getText(), /No line changes/)
  assert.equal(await card.$('button[aria-label="Copy diff"]').isExisting(), false)
  assert.equal(await readFile(join(app.workspace, 'ordinary.txt'), 'utf8'), 'ordinary\n')
  await app.appearance('diff-unavailable')
  app.result.assertions.push(
    'Malformed provider patch is unavailable, not falsely empty; no misleading copy; Session and actual file work complete'
  )
}
