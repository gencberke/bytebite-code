import assert from 'node:assert/strict'
import { cp, readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { until } from './codex-app.mjs'
import { silentWav } from './linked-audio.mjs'
import { armRuntimeErrorTrap, assertNoRuntimeErrors } from './steps/session-steps.mjs'

// The small local fixtures are original two-page documents and a silent, 12 s H.264 clip.
export async function filePreviews(app, shot, openMenu) {
  const { browser, control, workspace } = app
  await armRuntimeErrorTrap(browser)
  await browser.execute(() => {
    window.__previewProblems = []
    document.addEventListener('securitypolicyviolation', (e) =>
      window.__previewProblems.push([e.effectiveDirective, e.blockedURI?.slice(0, 64)])
    )
  })
  const documents = ['Report.pdf', 'Brief.docx', 'Slides.pptx', 'Cities.xlsx']
  const names = [
    'Clip.mp4',
    ...documents,
    'Prices.csv',
    'Archive.zip',
    'Diagram.svg',
    'Long.pdf',
    'Recording.wav',
    'Page.html',
    'Broken.pdf'
  ]
  const reply = names.map((name) => `[${name}](${name})`).join(' · ')
  await writeFile(
    join(control, 'measure-stream.json'),
    JSON.stringify({ reply, fragments: 2, perTick: 2, intervalMs: 48 })
  )
  await app.setup()
  await cp(fileURLToPath(new URL('./fixtures/file-previews/', import.meta.url)), workspace, { recursive: true })
  await cp(join(workspace, 'Cities.xlsx'), join(workspace, 'Archive.zip'))
  await writeFile(join(workspace, 'Prices.csv'), 'City,Label\nİzmir,"North, south"')
  await writeFile(
    join(workspace, 'Diagram.svg'),
    '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40" fill="teal"/></svg>'
  )
  await writeFile(join(workspace, 'Recording.wav'), silentWav(180))
  await writeFile(join(workspace, 'Page.html'), '<!doctype html><title>Review</title><h1>Local page</h1>')
  await writeFile(join(workspace, 'Broken.pdf'), '%PDF-1.7\nbroken')
  await app.send('Show the files for review.')
  await app.gate('continue')
  await until(async () => (await app.state()) === 'completed', 'reply settled')
  const viewer = '[data-slot="file-viewer"]'
  const open = async (name) => {
    const link = browser.$(`button[aria-label="Open ${name} in the side panel"]`)
    await link.waitForDisplayed()
    await link.click()
    await browser.$(`${viewer} [title="${name}"]`).waitForDisplayed()
  }
  const expand = async () => {
    await browser.$(`${viewer} button[aria-label="Expand file"]`).click()
    await browser.$(`${viewer}[open]`).waitForDisplayed()
  }
  const close = async () => {
    await browser.keys('Escape')
    await browser.$(`${viewer}[open]`).waitForExist({ reverse: true })
    await until(
      () => browser.execute(() => document.activeElement?.getAttribute('aria-label') === 'Expand file'),
      'focus returns'
    )
  }
  await open('Clip.mp4')
  await until(() => browser.execute(() => document.querySelector('video')?.duration > 10), 'video metadata')
  await browser.execute(() => {
    const video = document.querySelector('video')
    video.muted = true
    video.currentTime = 4
    window.__previewVideo = video
    void video.play()
  })
  await until(() => browser.execute(() => document.querySelector('video').currentTime > 4.05), 'video seeks and plays')
  await expand()
  await shot(app, 'video-expanded', { keepFocus: true })
  await close()
  assert.equal(
    await browser.execute(
      () =>
        document.querySelector('video') === window.__previewVideo &&
        !window.__previewVideo.paused &&
        window.__previewVideo.currentTime > 4
    ),
    true
  )
  await browser.execute(() => {
    delete window.__previewVideo
  })
  const ready = () =>
    browser.execute(() => !!document.querySelector('[data-slot="document-preview"][aria-busy="false"] canvas'))
  for (const name of documents) {
    const start = Date.now()
    await open(name)
    await until(async () => (await ready()) || (await browser.$(viewer).$('button=Retry').isExisting()), `draw ${name}`)
    if (!(await ready())) {
      app.result.assertions.push(
        name + ' failed ' + JSON.stringify(await browser.execute(() => window.__previewProblems))
      )
      continue
    }
    app.result.assertions.push(`${name} opened in ${Date.now() - start} ms including driver round trips.`)
    if (name !== 'Cities.xlsx') {
      const label = name === 'Slides.pptx' ? 'slide' : 'page'
      await until(
        () => browser.execute(() => !!document.querySelector('[data-document-page="2"] canvas')),
        'next page drawn'
      )
      await browser.execute(() => {
        const pane = document.querySelector('[data-page-viewport]')
        pane.scrollTop = document.querySelector('[data-document-page="1"]').clientHeight * 0.52
      })
      await until(
        () =>
          browser.execute(() => {
            const rect = document.querySelector('[data-page-viewport]').getBoundingClientRect()
            const first = document.querySelector('[data-document-page="1"] canvas').getBoundingClientRect()
            const second = document.querySelector('[data-document-page="2"] canvas').getBoundingClientRect()
            return first.bottom > rect.top && second.top < rect.bottom && second.top > first.bottom - 1
          }),
        'two consecutive pages visible while scrolling'
      )
      await shot(app, 'continuous-' + name.split('.')[1])
      await browser.$(`${viewer} button[aria-label="Next ${label}"]`).click()
      await until(ready, `draw second ${label}`)
      assert.equal(await browser.$(`${viewer} input`).getValue(), '2')
    }
    await shot(app, 'panel-' + name.split('.')[1])
    await expand()
    await shot(app, 'expanded-' + name.split('.')[1], { keepFocus: true })
    if (name === 'Report.pdf') {
      await browser.keys('ArrowLeft')
      await until(
        async () => (await browser.$(`${viewer} input`).getValue()) === '1' && (await ready()),
        'keyboard previous page'
      )
      await browser.keys('PageDown')
      await until(
        async () => (await browser.$(`${viewer} input`).getValue()) === '2' && (await ready()),
        'keyboard next page'
      )
      await browser.execute(() => document.querySelector('[data-page-viewport]').click())
      await browser.$(`${viewer}[open]`).waitForExist({ reverse: true })
    } else await close()
  }
  assert.ok(!app.result.assertions.some((value) => value.includes(' failed ')), app.result.assertions.join(' '))
  await open('Report.pdf')
  await until(ready, 'reopen document')
  assert.equal(await browser.$(`${viewer} input`).getValue(), '2')
  await until(
    () =>
      browser.execute(() =>
        document.querySelector('[data-document-page="2"] .pdf-selection')?.textContent.includes('Weekly activity')
      ),
    'selectable PDF text'
  )
  await open('Long.pdf')
  await until(ready, 'long PDF ready')
  await browser.execute(() => {
    const pane = document.querySelector('[data-page-viewport]')
    pane.scrollTop = pane.scrollHeight
  })
  const atEnd = () =>
    browser.execute(
      () =>
        !!document.querySelector('[data-document-page="40"] canvas') &&
        document.querySelector('[data-slot="document-preview"] input').value === '40'
    )
  await until(atEnd, 'scroll to final page')
  assert.ok(await browser.execute(() => document.querySelectorAll('[data-document-page] canvas').length <= 4))
  await expand()
  await until(atEnd, 'final page stays visible after expand')
  await close()
  await openMenu(app, 'button[aria-label="Show open tabs"]')
  await browser.$('[role="menu"]').$('span=Report.pdf').waitForDisplayed()
  await shot(app, 'open-tabs', { keepFocus: true })
  await browser.$('[role="menu"]').$('span=Report.pdf').click()
  await until(
    () => browser.execute(() => document.querySelector('[data-slot="document-preview"] input')?.value === '2'),
    'picker restores PDF'
  )
  await open('Prices.csv')
  await browser.$(viewer).$('td=North, south').waitForDisplayed()
  const table = browser.$(`${viewer} button[aria-label="Preview table"]`)
  await table.click()
  await browser.$(`${viewer} diffs-container`).waitForExist()
  await expand()
  await close()
  await table.click()
  await browser.$(viewer).$('td=North, south').waitForDisplayed()
  await expand()
  await close()
  await open('Archive.zip')
  await browser.$(viewer).$('td=[Content_Types].xml').waitForDisplayed()
  await open('Diagram.svg')
  await until(
    () => browser.execute(() => document.querySelector('[data-slot="file-viewer"] img')?.naturalWidth > 0),
    'SVG raster'
  )
  await open('Recording.wav')
  await until(
    () => browser.execute(() => document.querySelector('[data-slot="file-viewer"] audio')?.duration === 180),
    'long recording metadata'
  )
  await browser.execute(() => {
    const audio = document.querySelector('[data-slot="file-viewer"] audio')
    audio.muted = true
    audio.currentTime = 142
    void audio.play()
  })
  await expand()
  await until(
    () =>
      browser.execute(() => {
        const audio = document.querySelector('[data-slot="file-viewer"] audio')
        return !audio.seeking && !audio.paused && audio.currentTime > 142.15
      }),
    'seek in expanded recording'
  )
  await close()
  const served = (await readFile(join(control, 'audio-ranges.log'), 'utf8'))
    .trim()
    .split('\n')
    .map((line) => line.split(' '))
  const pieces = served.filter((fields) => Number(fields[4]) > 7_000_000 && fields[0] === 'GET')
  assert.ok(pieces.length && pieces.every((fields) => Number(fields[3]) <= 1024 * 1024))
  assert.ok(
    pieces.some((fields) => Number(fields[1].split('=')[1]?.split('-')[0]) > 6_000_000 && Number(fields[3]) > 1024)
  )
  const transferred = pieces.reduce((sum, fields) => sum + Number(fields[3]), 0)
  assert.ok(transferred < 7_000_000, 'early playback should not fetch the entire recording')
  app.result.assertions.push(
    transferred +
      ' bytes transferred. Long recording seeks in pieces up to ' +
      Math.max(...pieces.map((fields) => Number(fields[3]))) +
      ' bytes.'
  )
  await open('Page.html')
  await browser.$(`${viewer} button[aria-label="Preview HTML"]`).click()
  await browser.$(`${viewer} iframe[src]`).waitForDisplayed()
  await expand()
  await browser.$(`${viewer} button[aria-label="Return to side panel"]`).click()
  await browser.$(`${viewer}[open]`).waitForExist({ reverse: true })
  assert.deepEqual(await browser.execute(() => window.__previewProblems), [])
  await open('Broken.pdf')
  await browser.$(viewer).$('button=Retry').waitForDisplayed()
  await assertNoRuntimeErrors(browser, 'workspace previews')
  assert.equal(
    (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/start').length,
    1
  )
  app.result.assertions.push(
    'One silent video survived expansion, documents rendered, PDF page survived tab switch, CSV/SVG opened and malformed PDF offered recovery without another Turn.'
  )
}
