import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'

/**
 * Streamed text is revealed over animation frames. A hidden window draws none, so there the
 * text shows at once instead of staying at what was revealed before the window hid.
 */
test('streamed text paces over frames in a visible window and shows at once in a hidden one', async () => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const window = dom.window
  // Motion is allowed, so streamed text is paced (jsdom has no media queries).
  window.document.documentElement.dataset.motion = 'full'
  // Animation frames run only when the test says a frame has passed.
  let frames = new Map<number, FrameRequestCallback>()
  let nextFrame = 0
  let frameTime = 0
  const runFrame = () => {
    frameTime += 50
    const due = frames
    frames = new Map()
    for (const callback of due.values()) callback(frameTime)
  }
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['requestAnimationFrame', (callback: FrameRequestCallback) => (frames.set(++nextFrame, callback), nextFrame)],
    ['cancelAnimationFrame', (id: number) => frames.delete(id)],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { usePacedText, ReplyCoveredContext } = await import('../src/components/session-timeline/use-paced-text')
  function Paced({ text, streaming = true }: { text: string; streaming?: boolean }) {
    const reply = usePacedText(text, streaming)
    return <p data-fade={reply.fadeWords}>{reply.text}</p>
  }
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  const shown = () => container.textContent ?? ''
  const text = 'Codex peer is working on the fixture and will report back shortly.'
  try {
    await React.act(async () => root.render(<Paced text={text} />))
    assert.equal(shown(), '', 'a visible window reveals streamed text over frames')
    await React.act(async () => runFrame())
    assert.ok(shown().length > 0 && shown().length < text.length, `one frame reveals part of it: ${shown()}`)

    const covered = (value: boolean, text: string, streaming = true) => (
      <ReplyCoveredContext.Provider value={value}>
        <Paced text={text} streaming={streaming} />
      </ReplyCoveredContext.Provider>
    )
    await React.act(async () => root.render(covered(false, text)))
    await React.act(async () => runFrame())
    const visible = shown()
    await React.act(async () => root.render(covered(true, text + ' More text behind Settings.')))
    assert.equal(frames.size, 0, 'covered prose schedules no reveal frames')
    assert.equal(shown(), visible)
    await React.act(async () => root.render(covered(true, 'Authoritative replacement', false)))
    assert.equal(shown(), visible, 'settlement under the modal preserves the last painted text')
    await React.act(async () => root.render(covered(false, text + ' More text behind Settings.')))
    assert.equal(shown(), text + ' More text behind Settings.', 'closing the modal catches up immediately')
    assert.equal(container.querySelector('p')?.dataset.fade, 'false', 'missed words do not start animations on return')

    const { AssistantMessage } = await import('../src/components/session-timeline/assistant-message')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const backlog = Array.from({ length: 20 }, (_, index) => `Paragraph ${index} with **emphasis**.\n\n`).join('')
    for (const initial of ['', 'Visible before Settings.\n\n']) {
      const renderReply = (covered: boolean, text: string, streaming = true) =>
        React.act(async () =>
          root.render(
            <TooltipProvider key={initial}>
              <ReplyCoveredContext.Provider value={covered}>
                <AssistantMessage streaming={streaming} message={{ text, timeLabel: '' }} />
              </ReplyCoveredContext.Provider>
            </TooltipProvider>
          )
        )
      await renderReply(!initial, initial)
      await React.act(async () => runFrame())
      await renderReply(true, initial + backlog)
      assert.ok(!shown().includes('Paragraph 19'))
      await renderReply(false, initial + backlog)
      const messages = () => [...container.querySelectorAll('[data-slot="chat-markdown"] p')]
      const caughtUp = messages()
      assert.ok(caughtUp.at(-1)?.textContent?.includes('Paragraph 19 with emphasis.'))
      await renderReply(false, initial + backlog + 'Fresh arrival.')
      assert.ok(
        caughtUp.every((node, i) => messages()[i] === node),
        'the first append keeps the revealed paragraphs'
      )
      assert.ok(caughtUp.at(-1)?.querySelector('[data-word]') === null, 'caught-up text does not fade again')
      await React.act(async () => runFrame())
      assert.ok(messages().at(-1)?.querySelector('[data-word]')?.textContent?.includes('Fresh arrival.'))
      const referenced = 'See [docs][id].\n\n' + backlog
      await renderReply(true, referenced)
      await renderReply(true, referenced + '[id]: https://example.com\n', false)
      await renderReply(false, referenced + '[id]: https://example.com\n', false)
      assert.equal(container.querySelector('a')?.href, 'https://example.com/')
      await renderReply(true, initial + backlog)
      await renderReply(true, 'Settled replacement.', false)
      await renderReply(false, 'Settled replacement.', false)
      assert.equal(shown(), 'Settled replacement.')
    }

    Object.defineProperty(window.document, 'hidden', { configurable: true, value: true })
    const more = `${text} More text arrives while hidden.`
    await React.act(async () => root.render(<Paced text={more} />))
    assert.equal(shown(), more, 'a hidden window shows the streamed text at once')
    assert.equal(container.querySelector('p')?.dataset.fade, 'false', 'a hidden window does not schedule word fades')

    Reflect.deleteProperty(window.document, 'hidden')
    window.document.documentElement.dataset.motion = 'reduced'
    const reduced = `${more} Reduced motion shows immediately.`
    await React.act(async () => root.render(<Paced text={reduced} />))
    assert.equal(shown(), reduced, 'reduced motion shows streamed text immediately')
    assert.equal(container.querySelector('p')?.dataset.fade, 'false', 'reduced motion skips word fade spans')
  } finally {
    Reflect.deleteProperty(window.document, 'hidden')
    await React.act(async () => root.unmount())
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})

/**
 * Each reveal re-renders and re-parses the streaming block and starts a fade, so on a 60 Hz
 * display the reveal steps every third frame rather than on every frame (GEN-193), and a burst
 * of about 560 characters still finishes in under half a second, as it did when it stepped every frame.
 */
test('streamed text is revealed in steps of about 48 ms, not on every frame', async () => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const window = dom.window
  window.document.documentElement.dataset.motion = 'full'
  let frames = new Map<number, FrameRequestCallback>()
  let nextFrame = 0
  let clock = 0
  // One display frame: 16 ms later, every requested callback runs with the frame's time.
  const runFrame = () => {
    clock += 16
    const due = frames
    frames = new Map()
    for (const callback of due.values()) callback(clock)
  }
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['requestAnimationFrame', (callback: FrameRequestCallback) => (frames.set(++nextFrame, callback), nextFrame)],
    ['cancelAnimationFrame', (id: number) => frames.delete(id)],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { usePacedText } = await import('../src/components/session-timeline/use-paced-text')
  function Paced({ text }: { text: string }) {
    return <p>{usePacedText(text, true).text}</p>
  }
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  const shown = () => container.textContent ?? ''
  const text = Array.from({ length: 80 }, (_, index) => `word${index}`).join(' ')
  try {
    await React.act(async () => root.render(<Paced text={text} />))
    const reveals: number[] = []
    let last = shown().length
    for (let frame = 0; frame < 120 && shown().length < text.length; frame++) {
      await React.act(async () => runFrame())
      if (shown().length !== last) reveals.push(clock)
      last = shown().length
    }
    assert.equal(shown(), text, 'the burst is revealed in full')
    for (let index = 1; index < reveals.length; index++)
      assert.ok(
        reveals[index]! - reveals[index - 1]! >= 48,
        `reveals at ${reveals.join(', ')} ms are at least 48 ms apart`
      )
    const shortArrival = text + ' Here are three words.'
    await React.act(async () => root.render(<Paced text={shortArrival} />))
    for (let frame = 0; frame < 3; frame++) await React.act(async () => runFrame())
    assert.equal(shown(), shortArrival, 'a short arrival fits in one reveal')
    assert.equal(frames.size, 0, 'nothing schedules layout after catching up')
    assert.ok(clock <= 500, `the burst finishes within 500 ms (took ${clock} ms)`)
  } finally {
    await React.act(async () => root.unmount())
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})
