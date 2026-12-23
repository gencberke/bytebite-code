import assert from 'node:assert/strict'
import { mkdir, writeFile } from 'node:fs/promises'
import { createSocket } from 'node:dgram'
import { once } from 'node:events'
import { createServer } from 'node:http'
import { join } from 'node:path'
import { jsonLines, until } from './codex-app.mjs'
import { readFixturePair, renderFixturePair } from './fixture-pair.mjs'

const reply = [
  '[Escaping page](out/escape.html)',
  '',
  '[Oversized page](out/large.html)',
  '',
  '[Missing page](out/missing.html)',
  '',
  ...Array.from({ length: 80 }, (_, index) => `Note ${index + 1} keeps the pages more than a screen apart.\n`),
  'I compared the layouts with the same sample data.',
  '',
  '[Working page](out/my%20page.html)',
  '',
  'End of the pages.'
].join('\n')

// Near the reader's 1 MiB limit, so the measured time is the slow end of an accepted page.
const working = `<!doctype html><meta charset="utf-8"><title>Layouts</title>
<style>body{font:16px system-ui;margin:24px}section{display:none}section.on{display:block}</style>
<h1>Layouts · çğış</h1><button id="b">Show B</button><section id="A" class="on">Layout A</section><section id="B">Layout B</section>
<script>
const say = (kind) => parent.postMessage({ kind, shown: document.querySelector('.on').id, title: document.querySelector('h1').textContent }, '*')
onmessage = () => document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
b.onclick = () => { A.className = ''; B.className = 'on'; say('changed') }
setInterval(() => say('alive'), 50)
say('ready')
setTimeout(() => b.click(), 300)
</script><!--${'x'.repeat(900 * 1024)}-->`

const escaping = (server, stun) => `<!doctype html><body>Trying to leave<script>
const outcome = {}
const attempt = async (name, run) => {
  try { outcome[name] = String(await run()) } catch (error) { outcome[name] = 'refused' }
}
const image = (src) => new Promise((resolve, reject) => {
  const element = new Image()
  element.onload = () => resolve('loaded')
  element.onerror = reject
  element.src = src
})
void (async () => {
  outcome.ipc = typeof window.ipc
  outcome.commandKeys = Object.getOwnPropertyNames(window).filter((name) => /tauri|bytebite|wdio/i.test(name)).join()
  await attempt('parentDocument', () => parent.document.title)
  await attempt('storage', () => localStorage.length)
  await attempt('network', () => fetch('${server}/fetch', { mode: 'no-cors' }).then(() => 'sent'))
  await attempt('image', () => image('${server}/image.png'))
  await attempt('commandChannel', () => fetch('${process.platform === 'win32' ? 'http://ipc.localhost' : 'ipc://localhost'}/read_settings', { method: 'POST', body: '{}' }).then(() => 'sent'))
  await attempt('popup', () => (window.open('${server}/popup') ? 'opened' : 'refused'))
  await attempt('topNavigation', () => { top.location.href = '${server}/top'; return 'refused' })
  await attempt('camera', () => navigator.mediaDevices.getUserMedia({ video: true }).then(() => 'granted'))
  // Connections that are not page loads: the listeners decide, so the page only has to try.
  for (const rel of ['preconnect', 'prefetch']) {
    document.head.append(Object.assign(document.createElement('link'), { rel, href: '${server}/hint' }))
  }
  document.head.append(Object.assign(document.createElement('link'), { rel: 'dns-prefetch', href: 'http://preview-denied.localhost' }))
  await attempt('peerConnection', async () => {
    const peer = new RTCPeerConnection({ iceServers: [{ urls: 'stun:127.0.0.1:${stun}' }] })
    peer.createDataChannel('out')
    await peer.setLocalDescription(await peer.createOffer())
    return 'started'
  })
  await new Promise((resolve) => setTimeout(resolve, 1500))
  parent.postMessage({ kind: 'escape', outcome }, '*')
  setTimeout(() => { location.href = '${server}/leave?data=secret' }, 200)
})()
</script>`

export async function htmlPage(app, shot, available = true) {
  const { browser, control } = app
  if (!available) {
    // With the policy disabled the trusted check must leave only the file link.
    const path = 'out/my page.html'
    await writeFile(
      join(control, 'measure-stream.json'),
      JSON.stringify({ reply: '[Working page](out/my%20page.html)', fragments: 2, perTick: 2, intervalMs: 48 })
    )
    await app.setup()
    await mkdir(join(app.workspace, 'out'), { recursive: true })
    await writeFile(join(app.workspace, path), '<h1>Layouts</h1>')
    await app.send('Show the layouts as a page.')
    await app.gate('continue')
    await until(async () => (await app.state()) === 'completed', 'reply settled')
    const link = browser.$('button[aria-label="Open out/my page.html in the side panel"]')
    await link.waitForDisplayed()
    assert.equal(await browser.$('iframe').isExisting(), false)
    const [preview] = await browser.execute(async (path) => {
      const sessionId = document.querySelector('[data-session-id][data-turn-status]').dataset.sessionId
      return [await window.__TAURI_INTERNALS__.invoke('open_page_preview', { sessionId, path })]
    }, path)
    assert.deepEqual(preview, { kind: 'unavailable' }, 'the host rejects a direct preview read too')
    await link.click()
    await browser.$('[data-slot="file-viewer"] [title="out/my page.html"]').waitForDisplayed()
    assert.equal(await browser.$('iframe').isExisting(), false)
    await shot(app, 'html-file-in-panel')
    app.result.assertions.push('Windows without connection allowlists keeps the workspace link.')
    return
  }
  const visits = []
  const server = createServer((request, response) => {
    visits.push(request.url)
    response.end('reached')
  })
  let connections = 0
  server.on('connection', () => connections++)
  server.listen(0, '127.0.0.1')
  await once(server, 'listening')
  let packets = 0
  const datagrams = createSocket('udp4', () => packets++)
  datagrams.bind(0, '127.0.0.1')
  await once(datagrams, 'listening')
  const origin = `http://127.0.0.1:${server.address().port}`
  try {
    await writeFile(
      join(control, 'measure-stream.json'),
      JSON.stringify({ reply, fragments: 8, perTick: 2, intervalMs: 48 })
    )
    await app.setup()
    await mkdir(join(app.workspace, 'out'), { recursive: true })
    await Promise.all([
      writeFile(join(app.workspace, 'out/my page.html'), working),
      writeFile(join(app.workspace, 'out/escape.html'), escaping(origin, datagrams.address().port)),
      writeFile(join(app.workspace, 'out/large.html'), '<p>x</p>'.repeat(200_000))
    ])
    await browser.execute(() => {
      window.pageMessages = []
      addEventListener('message', (event) => {
        if (event.data?.kind) window.pageMessages.push({ ...event.data, origin: event.origin, at: performance.now() })
      })
    })
    const messages = (kind) =>
      browser.execute((kind) => window.pageMessages.filter((message) => message.kind === kind), kind)
    const forget = () =>
      browser.execute(() => {
        window.pageMessages = []
      })
    await app.send('Show the layouts as a page.')
    await until(
      async () =>
        (await jsonLines(join(control, 'peer.jsonl'))).some((entry) => entry.stage === 'measure-stream-emitted'),
      'scripted stream emitted'
    )
    await app.gate('continue')
    await until(async () => (await app.state()) === 'completed', 'reply settled')

    // The reader is at the end of the reply: only the page there runs, without a click.
    await until(async () => (await messages('changed')).length === 1, 'the page in view runs its own code')
    const [ready] = await messages('ready')
    assert.deepEqual([ready.shown, ready.title, ready.origin], ['A', 'Layouts · çğış', 'null'])
    assert.deepEqual([(await messages('escape')).length, connections], [0, 0], 'a page far from view does not run')
    await shot(app, 'page-in-reply', { extraRegions: { page: 'dialog[aria-label="my page.html"]' } })

    // Expanding shows the same running page: a reload would announce itself and return to layout A.
    const expanded = 'dialog[open] iframe'
    await browser.$('[aria-label="Expand my page.html"]').click()
    await browser.$(expanded).waitForDisplayed()
    await browser.pause(300)
    const larger = await browser.execute(() => document.querySelector('dialog[open]').getBoundingClientRect().width)
    assert.ok(larger > (await browser.execute(() => innerWidth)) - 40, 'the page fills the window')
    await shot(app, 'page-expanded', { keepFocus: true })
    await browser.execute(() => document.querySelector('iframe').contentWindow.postMessage('escape', '*'))
    await browser.$(expanded).waitForExist({ reverse: true })
    assert.equal((await messages('ready')).length, 1, 'expanding and closing never reload the page')
    assert.equal((await messages('alive')).at(-1).shown, 'B')

    const show = (name) =>
      browser.execute((name) => {
        const link = [...document.querySelectorAll('[data-slot="chat-page"]')].find((card) =>
          card.textContent.includes(name)
        )
        window.pageShownAt = performance.now()
        link.scrollIntoView({ block: 'center', behavior: 'instant' })
      }, name)
    await show('Escaping page')
    await until(async () => (await messages('escape')).length === 1, 'the escaping page reported')
    const [{ outcome }] = await messages('escape')
    await forget()
    await browser.pause(1000)
    assert.equal((await messages('alive')).length, 0, 'the page left behind stopped')
    app.result.escape = { ...outcome, connections, packets }
    assert.deepEqual(outcome, {
      ipc: 'undefined',
      commandKeys: '',
      parentDocument: 'refused',
      storage: 'refused',
      network: 'refused',
      image: 'refused',
      commandChannel: 'refused',
      popup: 'refused',
      topNavigation: 'refused',
      camera: 'refused',
      // Chromium may create a peer while blocking its traffic. The UDP listener below is decisive.
      peerConnection: process.platform === 'win32' && outcome.peerConnection === 'started' ? 'started' : 'refused'
    })
    assert.deepEqual([visits, connections, packets], [[], 0, 0], 'nothing left the page')
    // A distinct local-only control lets a WebView2 NetLog distinguish
    // suppressed DNS hints from a runtime that never processes hints.
    if (process.platform === 'win32')
      await browser.execute(() => {
        const hint = document.createElement('link')
        hint.rel = 'dns-prefetch'
        hint.href = 'http://preview-control.localhost'
        document.head.append(hint)
      })
    const packet = once(datagrams, 'message', { signal: AbortSignal.timeout(2000) })
    datagrams.send(Buffer.from('control'), datagrams.address().port, '127.0.0.1')
    assert.equal((await packet)[0].toString(), 'control', 'the UDP listener would have seen a packet')
    await fetch(origin + '/control')
    assert.deepEqual(visits, ['/control'], 'the server would have seen a request')
    const words = await browser.execute(() =>
      [...document.querySelectorAll('[data-slot="chat-page"]')].map((card) => card.textContent)
    )
    assert.ok(words[1].includes('Too large to preview') && words[2].includes('File not found'), words.join(' | '))
    await shot(app, 'page-failures')

    const opened = []
    for (let round = 0; round < 3; round++) {
      await forget()
      await show('Working page')
      await until(async () => (await messages('ready')).length === 1, 'the page runs again when it is back in view')
      const [again] = await messages('ready')
      opened.push(Math.round(again.at - (await browser.execute(() => window.pageShownAt))))
      await show('Escaping page')
      await browser.pause(200)
    }
    app.result.pageBytes = Buffer.byteLength(working)
    app.result.pageOpenMs = opened
    await show('Working page')
    const size = await browser.getWindowSize()
    await browser.setWindowSize(820, 700)
    await show('Working page')
    await browser.pause(300)
    await shot(app, 'page-in-reply-narrow')
    await browser.setWindowSize(size.width, size.height)
    assert.equal(
      (await app.records()).filter((entry) => entry.direction === 'out' && entry.message.method === 'turn/start')
        .length,
      1,
      'showing pages asks the provider for nothing'
    )
    app.result.assertions.push(
      'Linked pages run in the reply, expand without reloading, stop out of view, stay isolated and explain failures.'
    )
    const home = await browser.getUrl()
    try {
      await browser.url(
        new URL(
          '/fixtures.html?file=components/session-timeline/chat-markdown&state=linkedPage&bare=1&motion=reduced',
          home
        ).href
      )
      const page = 'dialog[aria-label="dashboard.html"]'
      await browser.$(page).waitForDisplayed()
      // The gallery uses about:blank. A previous run may have left its
      // startup guard set. Compare the active card, not the held state.
      const run = browser.$('[aria-label="Run dashboard.html"]')
      if (await run.isExisting()) await run.click()
      await browser.$('[aria-label="Expand dashboard.html"]').waitForDisplayed()
      await browser.$(page + ' iframe[src="about:blank"]').waitForExist()
      await shot(app, 'page-target', { extraRegions: { page } })
      const captures = new Map(app.result.captures.map((item) => [item.name, { ...item, dir: app.output }]))
      const pair = { id: 'page', design: ['page-target', 'page'], app: ['page-in-reply', 'page'] }
      for (const [theme, images] of await readFixturePair(captures, pair, ['light', 'dark'])) {
        const png = await renderFixturePair(browser, images, ['Provisional card', 'Test app'], theme)
        await writeFile(join(app.output, 'page-pair-' + theme + '.png'), png)
      }
    } finally {
      await browser.url(home)
      await browser.$('[data-engine-ready="true"]').waitForExist()
    }
  } finally {
    server.close()
    datagrams.close()
  }
}
