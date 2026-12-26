import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'

test('linked recordings play one at a time, seek on release and can be retried', async (t) => {
  const dom = new JSDOM('<main></main>', { url: 'http://localhost/', pretendToBeVisual: true })
  const { window } = dom
  const saved = new Map<string, PropertyDescriptor | undefined>()
  const provide = (name: string, value: unknown) => {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  for (const name of [
    'window',
    'document',
    'navigator',
    'HTMLElement',
    'HTMLInputElement',
    'HTMLFormElement',
    'Node',
    'NodeFilter',
    'Element',
    'MutationObserver',
    'CustomEvent',
    'Event',
    'DocumentFragment',
    'getComputedStyle',
    'requestAnimationFrame',
    'cancelAnimationFrame'
  ])
    provide(name, Reflect.get(window, name))
  provide('IS_REACT_ACT_ENVIRONMENT', true)
  provide('localStorage', window.localStorage)
  window.localStorage.setItem('bytebite-code.audio-volume', '0.5')
  provide(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  )
  // The parts of a media element jsdom leaves out.
  const calls: string[] = []
  Object.assign(window.HTMLMediaElement.prototype, {
    play(this: HTMLAudioElement) {
      calls.push('play ' + this.getAttribute('src'))
      this.dispatchEvent(new window.Event('play'))
      return Promise.resolve()
    },
    pause(this: HTMLAudioElement) {
      calls.push('pause ' + this.getAttribute('src'))
      this.dispatchEvent(new window.Event('pause'))
    },
    load(this: HTMLAudioElement) {
      calls.push('load ' + this.getAttribute('src'))
    }
  })
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { ChatMarkdown } = await import('../src/components/session-timeline/chat-markdown')
  const { ChatAudioContext } = await import('../src/components/session-timeline/chat-audio')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const main = document.querySelector('main')!
  const root = createRoot(main)
  t.after(async () => {
    await React.act(async () => root.unmount())
    window.close()
    for (const [name, original] of saved) {
      if (original) Object.defineProperty(globalThis, name, original)
      else Reflect.deleteProperty(globalThis, name)
    }
  })
  const render = (text: string, { enhance = true, plays = true } = {}) =>
    React.act(async () =>
      root.render(
        <TooltipProvider>
          <ChatAudioContext.Provider value={plays ? (path) => 'audio:' + path : undefined}>
            <ChatMarkdown text={text} enhance={enhance} />
          </ChatAudioContext.Provider>
        </TooltipProvider>
      )
    )
  const cards = () => [...main.querySelectorAll('[data-slot="chat-audio"]')]
  const press = (label: string) =>
    React.act(async () => main.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)!.click())

  await render('[a](a.mp3)', { enhance: false })
  assert.equal(cards().length, 0)
  await render('[a](a.mp3)', { plays: false })
  assert.equal(cards().length, 0)
  for (const text of ['Hear [a](a.mp3)', '[a](a.mp3:4)', '[a](a.flac)', '[a](https://example.org/a.mp3)']) {
    await render(text)
    assert.equal(cards().length, 0, text)
  }

  await render('[First](out/a.mp3)\n\n[Second](out/b.WAV)')
  assert.equal(cards().length, 2)
  assert.equal(cards()[0]!.querySelector('[title="out/a.mp3"]')?.textContent, 'a.mp3')
  const [first, second] = [...main.querySelectorAll('audio')]
  assert.equal(first!.getAttribute('preload'), 'none')
  assert.deepEqual(calls, [], 'nothing loads before Play')
  const thumb = () => cards()[0]!.querySelector<HTMLElement>('[role="slider"]')!
  assert.ok(thumb().hasAttribute('data-disabled'), 'no position to move to while the length is unknown')

  await press('Play a.mp3')
  await press('Play b.WAV')
  assert.deepEqual(calls, ['play audio:out/a.mp3', 'pause audio:out/a.mp3', 'play audio:out/b.WAV'])
  assert.ok(main.querySelector('[aria-label="Play a.mp3"]') && main.querySelector('[aria-label="Pause b.WAV"]'))

  Object.defineProperty(first!, 'duration', { configurable: true, value: 195 })
  await React.act(async () => first!.dispatchEvent(new window.Event('durationchange')))
  t.mock.timers.enable({ apis: ['setTimeout'] })
  first!.currentTime = 42
  await React.act(async () => first!.dispatchEvent(new window.Event('timeupdate')))
  assert.match(cards()[0]!.textContent!, /0:42 \/ 3:15/)
  await React.act(async () => {
    thumb().focus()
    thumb().dispatchEvent(new window.KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }))
  })
  assert.equal(first!.currentTime, 43)
  for (let i = 0; i < 4; i++) {
    await React.act(async () => {
      thumb().dispatchEvent(new window.KeyboardEvent('keydown', { key: 'PageUp', bubbles: true }))
    })
  }
  assert.equal(first!.currentTime, 43, 'intermediate keys do not start new range requests')
  assert.equal(thumb().getAttribute('aria-valuenow'), '83')
  await React.act(async () => t.mock.timers.tick(200))
  assert.equal(first!.currentTime, 83)
  first!.currentTime = 84
  await React.act(async () => first!.dispatchEvent(new window.Event('timeupdate')))
  assert.equal(thumb().getAttribute('aria-valuenow'), '84', 'playback moves the thumb again')
  t.mock.timers.reset()

  // One volume for every player, kept for the next start; Unmute returns to it.
  const volumes = () => [
    first!.volume,
    second!.volume,
    Number(window.localStorage.getItem('bytebite-code.audio-volume'))
  ]
  assert.deepEqual(volumes(), [0.5, 0.5, 0.5])
  await React.act(async () => {
    const volume = cards()[1]!.querySelector<HTMLElement>('[role="slider"][aria-label="Volume"]')!
    volume.focus()
    volume.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'ArrowLeft', bubbles: true }))
  })
  assert.deepEqual(volumes(), [0.45, 0.45, 0.45])
  await press('Mute')
  assert.deepEqual(volumes(), [0, 0, 0])
  await press('Unmute')
  assert.deepEqual(volumes(), [0.45, 0.45, 0.45])
  assert.ok(!cards()[0]!.querySelector('button:enabled[data-slot="chat-file-link"]'), 'the link takes no focus')

  Object.defineProperty(second!, 'duration', { configurable: true, value: 90 })
  second!.currentTime = 12
  await React.act(async () => {
    second!.dispatchEvent(new window.Event('durationchange'))
    second!.dispatchEvent(new window.Event('timeupdate'))
  })
  assert.match(cards()[1]!.textContent!, /0:12 \/ 1:30/)
  await React.act(async () => second!.dispatchEvent(new window.Event('error')))
  assert.equal(cards()[1]!.querySelector('[aria-label="Position in b.WAV"]'), null)
  assert.equal(cards()[1]!.querySelector('[role="status"]')?.textContent, 'Could not play this file')
  calls.length = 0
  await press('Play b.WAV')
  assert.deepEqual(calls, ['load audio:out/b.WAV', 'play audio:out/b.WAV'])
  assert.match(cards()[1]!.textContent!, /0:00$/)
  assert.ok(cards()[1]!.querySelector('[aria-label="Position in b.WAV"]')?.hasAttribute('data-disabled'))

  Object.defineProperty(second!, 'ended', { configurable: true, value: true })
  second!.currentTime = 40
  await React.act(async () => {
    second!.dispatchEvent(new window.Event('pause'))
    second!.dispatchEvent(new window.Event('ended'))
  })
  calls.length = 0
  await press('Play b.WAV')
  assert.deepEqual(calls, ['play audio:out/b.WAV'], 'seeking back after end keeps the position without reloading')
  await press('Pause b.WAV')
  second!.currentTime = 90
  calls.length = 0
  await press('Play b.WAV')
  assert.deepEqual(calls, ['load audio:out/b.WAV', 'play audio:out/b.WAV'])

  calls.length = 0
  await render('Gone')
  assert.match(calls.join(), /pause audio:out\/b.WAV/, 'a removed player stops')

  await render('[a](file:///C:/work/a%20b.mp3)')
  assert.equal(main.querySelector('audio')?.getAttribute('src'), 'audio:C:/work/a b.mp3')

  // An emoji and the file's own path add nothing the player does not say. Words and other files do.
  const file = '[a.mp3](file:///C:/work/a.mp3)'
  for (const text of [
    `🎧 ${file}`,
    `▶️ **${file}** →`,
    `🎧 ${file}\n\`C:\\work\\a.mp3\``,
    `${file} \`a.mp3\``,
    '[](file:///home/me/a.mp3) `/home/me/a.mp3`'
  ]) {
    await render(text)
    assert.equal(cards().length, 1, text)
  }
  for (const text of [
    `🎧 Take 2 ${file}`,
    `${file} \`ffplay a.mp3 -loop\``,
    `${file} \`ffplay out/a.mp3\``,
    `${file} \`D:\\other\\a.mp3\``,
    '[a](file:///home/me/a.mp3) `/home\\me/a.mp3`',
    `${file} ${file}`,
    `${file} [b](b.md)`,
    `- 🎧 ${file}`
  ]) {
    await render(text)
    assert.equal(cards().length, 0, text)
  }
})
