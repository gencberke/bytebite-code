import assert from 'node:assert/strict'
import test, { mock } from 'node:test'
import type { ComponentType } from 'react'
import { JSDOM } from 'jsdom'
import { advanceMarkdownBlocks, type MarkdownBlocks } from '../src/components/session-timeline/markdown-blocks'

/**
 * Streaming into a long message costs the same per fragment as streaming into a short one
 * (GEN-176), and so do the word spans it leaves on the page and the render that finishes it
 * (GEN-178). Markdown work is read from React's commits through the DevTools hook: every
 * render of react-markdown's `Markdown` parses the text it is given. The clock is mocked, so
 * word spans are dropped only where a test advances it.
 */
type Fiber = {
  tag: number
  type: unknown
  flags: number
  memoizedProps: Record<string, unknown> | null
  child: Fiber | null
  sibling: Fiber | null
}
const PERFORMED_WORK = 1
const FUNCTION_TAGS = new Set([0, 11, 14, 15])
const FRAGMENTS = 60

const prefix = (paragraphs: number) =>
  Array.from(
    { length: paragraphs },
    (_, index) => `Paragraph ${index} explains the **reader** and its buffer.\n\n`
  ).join('')
// Words with a paragraph break every tenth fragment, so blocks keep closing and opening.
const fragment = (index: number) => (index % 10 === 9 ? ' end.\n\nNext' : ` word${index}`)

/** Characters handed to the Markdown parser per streamed fragment, after the prefix has rendered. */
const scannedPerFragment = (paragraphs: number) => {
  let text = prefix(paragraphs)
  let blocks: MarkdownBlocks | undefined = advanceMarkdownBlocks(undefined, text)
  let scanned = 0
  for (let index = 0; index < FRAGMENTS; index++) {
    text += fragment(index)
    scanned += text.length - blocks.openStart
    blocks = advanceMarkdownBlocks(blocks, text)
  }
  return scanned / FRAGMENTS
}

let parsed = 0
let parses = 0
let previous = new Set<Fiber>()
/** Counts the characters each newly performed `Markdown` render was given. */
const hook = {
  supportsFiber: true,
  isDisabled: false,
  renderers: new Map(),
  inject: () => 1,
  checkDCE() {},
  onScheduleFiberRoot() {},
  onCommitFiberUnmount() {},
  onPostCommitFiberRoot() {},
  onCommitFiberRoot(_id: number, root: { current: Fiber }) {
    const seen = new Set<Fiber>()
    const stack: Fiber[] = root.current.child ? [root.current.child] : []
    while (stack.length) {
      const fiber = stack.pop()!
      if (fiber.sibling) stack.push(fiber.sibling)
      if (fiber.child) stack.push(fiber.child)
      if (!FUNCTION_TAGS.has(fiber.tag)) continue
      seen.add(fiber)
      if (previous.has(fiber) || !(fiber.flags & PERFORMED_WORK)) continue
      if ((fiber.type as { name?: string } | undefined)?.name !== 'Markdown') continue
      parses++
      parsed += String(fiber.memoizedProps?.children ?? '').length
    }
    previous = seen
  }
}

/** A JSDOM page with React and the chat Markdown loaded, the DevTools hook installed and the clock mocked. */
async function chatMarkdownPage() {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['IS_REACT_ACT_ENVIRONMENT', true],
    ['__REACT_DEVTOOLS_GLOBAL_HOOK__', hook]
  ])
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  mock.timers.enable({ apis: ['setTimeout'] })
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const markdown = await import('../src/components/session-timeline/chat-markdown')
  const close = () => {
    mock.timers.reset()
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
  return { React, createRoot, markdown, container: window.document.getElementById('root')!, close }
}

test('per-fragment Markdown work does not grow with the message length', async () => {
  const { React, createRoot, markdown, container, close } = await chatMarkdownPage()
  const { ChatMarkdown, ChatMarkdownDocument, WORD_SPANS_KEPT_MS } = markdown

  type Props = { text: string; fadeWords?: boolean }
  const renderedPerFragment = async (Component: ComponentType<Props>, paragraphs: number) => {
    const root = createRoot(container)
    let text = prefix(paragraphs)
    await React.act(async () => root.render(<Component text={text} fadeWords />))
    // The prefix's words have faded in before the measured fragments arrive.
    await React.act(async () => mock.timers.tick(WORD_SPANS_KEPT_MS))
    parsed = 0
    for (let index = 0; index < FRAGMENTS; index++) {
      text += fragment(index)
      await React.act(async () => root.render(<Component text={text} fadeWords />))
    }
    await React.act(async () => root.unmount())
    return parsed / FRAGMENTS
  }

  try {
    const short = 20,
      long = 400
    const blocks = {
      short: await renderedPerFragment(ChatMarkdown, short),
      long: await renderedPerFragment(ChatMarkdown, long)
    }
    const whole = {
      short: await renderedPerFragment(ChatMarkdownDocument, short),
      long: await renderedPerFragment(ChatMarkdownDocument, long)
    }
    const scanned = { short: scannedPerFragment(short), long: scannedPerFragment(long) }
    console.log(JSON.stringify({ test: 'markdown characters parsed per fragment', blocks, scanned, whole }))

    // The measure sees the cost: one document parses the whole message for every fragment.
    assert.ok(whole.long > whole.short * 10, `the whole-document render grows (${whole.short} → ${whole.long})`)
    // Block by block, rendering and finding blocks both parse only the blocks that can still change
    // (the long prefix's paragraph numbers are a few digits wider, hence the small allowance).
    const same = (short: number, long: number) => Math.abs(long - short) <= 8
    assert.ok(same(blocks.short, blocks.long), `rendered characters per fragment (${blocks.short} → ${blocks.long})`)
    assert.ok(same(scanned.short, scanned.long), `scanned characters per fragment (${scanned.short} → ${scanned.long})`)
    assert.ok(blocks.long < 200, `a fragment renders only the open block (${blocks.long} characters)`)
  } finally {
    close()
  }
})

test('word spans on the page and the finishing render do not grow with the message length', async () => {
  const { React, createRoot, markdown, container, close } = await chatMarkdownPage()
  const { ChatMarkdown, WORD_SPANS_KEPT_MS } = markdown
  // Fragments arrive 50 ms apart, so blocks that closed early in the stream have faded in by its end.
  const streamed = async (paragraphs: number) => {
    const root = createRoot(container)
    let text = prefix(paragraphs)
    await React.act(async () => root.render(<ChatMarkdown text={text} fadeWords />))
    for (let index = 0; index < FRAGMENTS; index++) {
      text += fragment(index)
      await React.act(async () => {
        mock.timers.tick(50)
        root.render(<ChatMarkdown text={text} fadeWords />)
      })
    }
    const spans = container.querySelectorAll('[data-word]').length
    parsed = 0
    await React.act(async () => root.render(<ChatMarkdown text={text} />))
    const finishing = parsed
    await React.act(async () => mock.timers.tick(WORD_SPANS_KEPT_MS))
    await React.act(async () => root.unmount())
    return { spans, finishing }
  }
  try {
    const short = await streamed(20),
      long = await streamed(400)
    console.log(JSON.stringify({ test: 'word spans and finishing render', short, long }))
    // Only the blocks that changed within the fade keep word spans; the old renderer kept every word's span.
    assert.equal(long.spans, short.spans, `word spans on the page (${short.spans} → ${long.spans})`)
    assert.ok(long.spans < 40, `only recently changed blocks wrap their words (${long.spans} spans)`)
    // Text that arrived in one update fades as one run: one span, not one per word.
    const root = createRoot(container)
    await React.act(async () => root.render(<ChatMarkdown text={'Start.'} fadeWords />))
    await React.act(async () => mock.timers.tick(WORD_SPANS_KEPT_MS))
    const burst = 'Start.' + Array.from({ length: 50 }, (_, index) => ` word${index}`).join('')
    await React.act(async () => root.render(<ChatMarkdown text={burst} fadeWords />))
    const runSpans = [...container.querySelectorAll('[data-word]')].map((span) => span.textContent)
    await React.act(async () => root.unmount())
    assert.deepEqual(runSpans, [burst.slice('Start.'.length)], 'fifty words that arrived together fade as one span')
    // Finishing re-renders only blocks still fading, not every block of the message.
    assert.ok(
      Math.abs(long.finishing - short.finishing) <= 8,
      `finishing render (${short.finishing} → ${long.finishing})`
    )
    assert.ok(long.finishing < 200, `finishing parses only the blocks still fading (${long.finishing} characters)`)
  } finally {
    close()
  }
})

test('a growing paragraph or code block reuses its boundary parse for rendering', async () => {
  const { React, createRoot, markdown, container, close } = await chatMarkdownPage()
  const { ChatMarkdown, ChatMarkdownDocument, WORD_SPANS_KEPT_MS } = markdown
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const root = createRoot(container)
  const reference = container.ownerDocument.createElement('div')
  const referenceRoot = createRoot(reference)
  const plainPrefix = '# Heading\n\nEarlier paragraph.\n\n'
  const codePrefix = plainPrefix + '~~~ts\r\n'
  const paragraph = '🤖 see **bold text** and [link](https://example.com). '
  const code = 'if (active) console.log("🤖");\r\n'
  const show = (text: string, fadeWords = false) =>
    root.render(
      <TooltipProvider>
        <ChatMarkdown text={text} fadeWords={fadeWords} />
      </TooltipProvider>
    )
  const withoutFade = () => {
    const copy = container.cloneNode(true) as Element
    for (const span of copy.querySelectorAll('[data-word]')) span.replaceWith(...span.childNodes)
    return copy.innerHTML
  }
  try {
    for (const { start, fragment, end } of [
      { start: plainPrefix, fragment: paragraph, end: '\n\nEnd.' },
      { start: codePrefix, fragment: code, end: '~~~\r\n\r\nEnd.' }
    ]) {
      let text = start + fragment.repeat(100)
      await React.act(async () => show(text, true))
      const first = container.querySelector('h3')
      assert.ok(first)
      parsed = 0
      for (let index = 0; index < 20; index++) {
        text += fragment
        await React.act(async () => show(text, true))
      }
      console.log(
        JSON.stringify({
          test: 'long open block render parse',
          shape: start === codePrefix ? 'code' : 'paragraph',
          parsed
        })
      )
      assert.equal(parsed, 0, 'the renderer receives a parsed block, instead of parsing the open text again')
      if (start === plainPrefix) {
        assert.equal(container.querySelector('[data-word]:last-child')?.closest('h3')?.textContent, 'Heading')
        assert.ok([...container.querySelectorAll('[data-word]')].some((span) => span.textContent === 'bold text'))
      }
      await React.act(async () =>
        referenceRoot.render(
          <TooltipProvider>
            <ChatMarkdownDocument text={text} fadeWords />
          </TooltipProvider>
        )
      )
      const expected = reference.cloneNode(true) as Element
      for (const span of expected.querySelectorAll('[data-word]')) span.replaceWith(...span.childNodes)
      assert.equal(withoutFade(), expected.innerHTML)
      text += end
      await React.act(async () => {
        show(text)
        referenceRoot.render(
          <TooltipProvider>
            <ChatMarkdownDocument text={text} />
          </TooltipProvider>
        )
      })
      assert.equal(container.querySelector('h3'), first)
      await React.act(async () => mock.timers.tick(WORD_SPANS_KEPT_MS))
      assert.equal(container.innerHTML, reference.innerHTML)
    }
  } finally {
    await React.act(async () => {
      root.unmount()
      referenceRoot.unmount()
    })
    close()
  }
})

test('a final burst renders together while preserving already visible Markdown', async () => {
  const { React, createRoot, markdown, container, close } = await chatMarkdownPage()
  const { ChatMarkdown, ChatMarkdownDocument, WORD_SPANS_KEPT_MS } = markdown
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const root = createRoot(container)
  const reference = container.ownerDocument.createElement('div')
  const referenceRoot = createRoot(reference)
  const shown = prefix(70) + 'Follow [guide](https://example.com/) to'
  const full = [
    shown + ' finish.',
    ...Array.from({ length: 28 }, (_, index) => `New **paragraph ${index}** with \`code\`.`),
    '| Type | Value |\r\n| --- | --- |\r\n| Unicode | İ🙂 |',
    '~~~ts\r\nconst done = true\r\n~~~',
    '<!-- raw HTML stays literal -->',
    'Last [link](https://example.net/).'
  ].join('\r\n\r\n')
  const body = (element: Element) => element.querySelector('[data-slot="chat-markdown"]')!
  const show = (text: string, fadeWords = false, className?: string) =>
    root.render(
      <TooltipProvider>
        <ChatMarkdown text={text} fadeWords={fadeWords} className={className} />
      </TooltipProvider>
    )
  try {
    await React.act(async () => show(shown, true))
    const first = body(container).querySelector('p')!
    const link = body(container).querySelector('a')!
    link.focus()
    parses = 0
    await React.act(async () => show(full))
    assert.ok(parses <= 2, `${parses} Markdown parses for the final burst`)
    assert.equal(body(container).querySelector('p'), first)
    assert.equal(body(container).querySelector('a'), link)
    assert.equal(container.ownerDocument.activeElement, link)
    await React.act(async () => {
      mock.timers.tick(WORD_SPANS_KEPT_MS)
      referenceRoot.render(
        <TooltipProvider>
          <ChatMarkdownDocument text={full} />
        </TooltipProvider>
      )
    })
    assert.equal(body(container).innerHTML, body(reference).innerHTML)
    const last = body(container).lastElementChild
    await React.act(async () => show(full, false, 'text-sm'))
    assert.equal(body(container).lastElementChild, last)
  } finally {
    await React.act(async () => {
      root.unmount()
      referenceRoot.unmount()
    })
    close()
  }
})

test('fade cleanup reuses parsed blocks and unclosed fenced code extends without reparsing', async () => {
  const { React, createRoot, markdown, container, close } = await chatMarkdownPage()
  const { ChatMarkdown, ChatMarkdownDocument, WORD_SPANS_KEPT_MS } = markdown
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const root = createRoot(container)
  const reference = container.ownerDocument.createElement('div')
  const referenceRoot = createRoot(reference)
  const show = (text: string, streaming = true, fadeWords = streaming) =>
    root.render(
      <TooltipProvider>
        <ChatMarkdown text={text} streaming={streaming} fadeWords={fadeWords} />
      </TooltipProvider>
    )
  try {
    let text = '### Check 1\n\nFirst **paragraph**.\n\n### Check 2\n\nSecond paragraph.'
    await React.act(async () => show(text, true, true))
    parsed = 0
    await React.act(async () => mock.timers.tick(WORD_SPANS_KEPT_MS))
    assert.equal(container.querySelectorAll('[data-word]').length, 0)
    assert.equal(parsed, 0, 'dropping fade spans reuses cached MDAST blocks without reparsing Markdown')

    // Extending an unclosed fenced code block keeps exact DOM equality with zero Markdown reparses.
    text += '\n\n```ts\nconst line0 = 0\n'
    await React.act(async () => show(text, true, true))
    parsed = 0
    for (let index = 1; index <= 20; index++) {
      text += `const line${index} = ${index}\n`
      await React.act(async () => show(text, true, true))
    }
    assert.equal(parsed, 0, 'growing unclosed fenced code block does not reparse raw Markdown')
    text += '```\n\nDone.'
    await React.act(async () => {
      show(text, false, false)
      referenceRoot.render(
        <TooltipProvider>
          <ChatMarkdownDocument text={text} />
        </TooltipProvider>
      )
    })
    await React.act(async () => mock.timers.tick(WORD_SPANS_KEPT_MS))
    assert.equal(container.innerHTML, reference.innerHTML)
  } finally {
    await React.act(async () => {
      root.unmount()
      referenceRoot.unmount()
    })
    close()
  }
})
