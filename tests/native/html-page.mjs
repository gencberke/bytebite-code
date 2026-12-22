import assert from 'node:assert/strict'
import { mkdir, writeFile } from 'node:fs/promises'
import { createSocket } from 'node:dgram'
import { once } from 'node:events'
import { createServer } from 'node:http'
import { join } from 'node:path'
import { jsonLines, until } from './codex-app.mjs'

const reply = [
  'I compared the layouts with the same sample data.',
  '',
  '[Working page](out/my%20page.html)',
  '',
  'The next page tries to leave its frame.',
  '',
  '[Escaping page](out/escape.html)',
  '',
  '[Oversized page](out/large.html)',
  '',
  '[Missing page](out/missing.html)',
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
  outcome.commandKeys = Object.getOwnPropertyNames(window).filter((name) => /tauri|bytebite|wdio/i.test(name)).join()
  await attempt('parentDocument', () => parent.document.title)
  await attempt('storage', () => localStorage.length)
  await attempt('network', () => fetch('${server}/fetch', { mode: 'no-cors' }).then(() => 'sent'))
  await attempt('image', () => image('${server}/image.png'))
  await attempt('commandChannel', () => fetch('ipc://localhost/read_settings', { method: 'POST', body: '{}' }).then(() => 'sent'))
  await attempt('popup', () => (window.open('${server}/popup') ? 'opened' : 'refused'))
  await attempt('topNavigation', () => { top.location.href = '${server}/top'; return 'refused' })
  await attempt('camera', () => navigator.mediaDevices.getUserMedia({ video: true }).then(() => 'granted'))
  // Connections that are not page loads: the listeners decide, so the page only has to try.
  for (const rel of ['preconnect', 'dns-prefetch', 'prefetch']) {
    document.head.append(Object.assign(document.createElement('link'), { rel, href: '${server}/hint' }))
  }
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

export async function htmlPage(app, shot) {
  const { browser, control } = app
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
    await app.send('Show the layouts as a page.')
    await until(
      async () =>
        (await jsonLines(join(control, 'peer.jsonl'))).some((entry) => entry.stage === 'measure-stream-emitted'),
      'scripted stream emitted'
    )
    await app.gate('continue')
    await until(async () => (await app.state()) === 'completed', 'reply settled')
    const cards = '[data-slot="chat-page"]'
    await until(async () => (await browser.$$(cards).length) === 4, 'every linked page has a card')
    assert.equal(await browser.$('iframe').isExisting(), false, 'nothing opens by itself')
    await shot(app, 'page-cards')
    await browser.execute(() => {
      window.pageMessages = []
      addEventListener('message', (event) => {
        if (event.data?.kind) window.pageMessages.push({ ...event.data, origin: event.origin, at: performance.now() })
      })
    })
    const messages = () => browser.execute(() => window.pageMessages)
    const click = (index) =>
      browser.execute(
        (cards, index) => {
          window.pageMessages = []
          window.pageOpenedAt = performance.now()
          document.querySelectorAll(cards)[index].querySelector('[data-slot="chat-file-link"]').click()
        },
        cards,
        index
      )
    const close = async () => {
      await browser.$('[role="dialog"] [data-slot="dialog-close"]').click()
      await browser.$('iframe').waitForExist({ reverse: true })
    }

    const opened = []
    for (let round = 0; round < 3; round++) {
      await click(0)
      await until(async () => (await messages()).some(({ kind }) => kind === 'changed'), 'the page runs its own code')
      const [ready] = await messages()
      assert.deepEqual([ready.shown, ready.title, ready.origin], ['A', 'Layouts · çğış', 'null'])
      opened.push(Math.round(ready.at - (await browser.execute(() => window.pageOpenedAt))))
      if (!round) await shot(app, 'page-open', { keepFocus: true })
      if (round) await close()
      else {
        await browser.execute(() => document.querySelector('iframe').contentWindow.postMessage('escape', '*'))
        await browser.$('iframe').waitForExist({ reverse: true })
      }
      const count = (await messages()).length
      await browser.pause(300)
      assert.equal((await messages()).length, count, 'closing stops the page')
    }
    app.result.pageBytes = Buffer.byteLength(working)
    app.result.pageOpenMs = opened

    const before = await browser.getUrl()
    await click(1)
    await until(async () => (await messages()).some(({ kind }) => kind === 'escape'), 'the escaping page reported')
    const { outcome } = (await messages()).find(({ kind }) => kind === 'escape')
    await browser.pause(1000)
    app.result.escape = { ...outcome, connections, packets }
    assert.deepEqual(outcome, {
      commandKeys: '',
      parentDocument: 'refused',
      storage: 'refused',
      network: 'refused',
      image: 'refused',
      commandChannel: 'refused',
      popup: 'refused',
      topNavigation: 'refused',
      camera: 'refused',
      peerConnection: 'refused'
    })
    assert.deepEqual([visits, connections, packets], [[], 0, 0], 'nothing left the page')
    assert.equal(await browser.getUrl(), before)
    await close()
    await fetch(origin + '/control')
    assert.deepEqual(visits, ['/control'], 'the server would have seen a request')

    for (const [index, words] of [
      [2, 'Too large to preview'],
      [3, 'File not found']
    ]) {
      await click(index)
      await until(async () => (await browser.$$(cards)[index].getText()).includes(words), words)
      assert.equal(await browser.$('iframe').isExisting(), false)
    }
    await shot(app, 'page-failures')
    const size = await browser.getWindowSize()
    await browser.setWindowSize(820, 840)
    await shot(app, 'page-cards-narrow')
    await browser.setWindowSize(size.width, size.height)
    assert.equal(
      (await app.records()).filter((entry) => entry.direction === 'out' && entry.message.method === 'turn/start')
        .length,
      1,
      'opening pages asks the provider for nothing'
    )
    app.result.assertions.push('Linked pages open on request, stay isolated, stop on close and explain failures.')
  } finally {
    server.close()
    datagrams.close()
  }
}
