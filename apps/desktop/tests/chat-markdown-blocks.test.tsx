import assert from 'node:assert/strict'
import test, { mock } from 'node:test'
import { JSDOM } from 'jsdom'
import { answer, fileLinksAnswer, richAnswer } from '../src/components/session-timeline/timeline-samples'

/**
 * Streamed Markdown renders block by block (GEN-176). At every point of a stream, and once it
 * has finished, its DOM must be exactly what rendering the whole text as one document gives.
 * Fade spans are presentation only: streamed text fades in by the run that arrived together and
 * a block drops them once its text has faded in (GEN-178), so DOMs are compared with the spans
 * unwrapped. The clock is mocked so spans drop only where the test advances it.
 */
const samples: Record<string, string> = {
  rich: richAnswer.text,
  fileLinks: fileLinksAnswer.text,
  inline: answer.text,
  structure: [
    '# Plan',
    '',
    'Setext heading',
    '==============',
    '',
    '### Steps',
    '',
    '1. Run the build:',
    '   ```bash',
    '   pnpm build',
    '',
    '   pnpm test',
    '   ```',
    '2. Check `apps/desktop/src/main.tsx:12` and [main](apps/desktop/src/main.tsx#L3).',
    '',
    '3. A loose item after a blank line',
    '   - nested *one*',
    '   - nested **two**',
    '',
    '     continued paragraph in the nested item',
    '',
    '10. Numbered on',
    '',
    '2024 was a year, not a list item.',
    '',
    '- [ ] a task',
    '- [x] done ~~struck~~',
    '',
    '* another bullet list',
    '',
    '---',
    '',
    '    indented code',
    '',
    '    still code',
    '',
    '> A quote',
    'with a lazy line',
    '>',
    '> - a list in the quote',
    '',
    '> A second quote.',
    '',
    '<details>',
    '<summary>Raw HTML</summary>',
    '',
    'Text inside.',
    '</details>',
    '',
    '<!-- a comment',
    '',
    'spanning a blank line -->',
    '',
    'Para one',
    'para one continued',
    '| a | b |',
    '| - | - |',
    '| 1 | 2 |',
    '',
    '~~~ts',
    'const fence = "```"',
    '',
    '~~~',
    '',
    'Visit https://example.com or <https://example.org>.',
    '',
    '````',
    'unclosed fence at the end',
    '',
    'keeps going'
  ].join('\n'),
  references: [
    'See [the docs][docs] and the note.[^1]',
    '',
    '- A list item with [docs] too',
    '',
    '[docs]: https://example.com/docs "Docs"',
    '',
    '[^1]: A footnote with `code`.'
  ].join('\n'),
  lateDefinition: ['Before [x].', '', 'More text.', '', '> quoted [x]', '', '[x]: https://example.com/x'].join('\n')
}

const chunkSizes = [1, 3, 2, 7, 5, 1, 11, 4, 2, 9]

/** The markup with every fade span replaced by its text. */
const unwrapped = (container: Element) => {
  const copy = container.cloneNode(true) as Element
  for (const span of copy.querySelectorAll('span[data-word]')) span.replaceWith(...span.childNodes)
  copy.normalize()
  return copy.innerHTML
}

test('streamed Markdown renders the same DOM as the whole document, while streaming and once finished', async () => {
  const dom = new JSDOM('<!doctype html><div id="blocks"></div><div id="whole"></div>', { url: 'http://localhost/' })
  const window = dom.window
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  mock.timers.enable({ apis: ['setTimeout'] })
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { ChatMarkdown, ChatMarkdownDocument, WORD_SPANS_KEPT_MS } = await import(
    '../src/components/session-timeline/chat-markdown'
  )
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const blocksContainer = window.document.getElementById('blocks')!
  const wholeContainer = window.document.getElementById('whole')!
  try {
    for (const [name, text] of Object.entries(samples)) {
      for (const whole of [false, true]) {
        const blocks = createRoot(blocksContainer)
        const reference = createRoot(wholeContainer)
        const show = async (shown: string, fadeWords: boolean) => {
          await React.act(async () => {
            blocks.render(
              <TooltipProvider>
                <ChatMarkdown text={shown} fadeWords={fadeWords} className="text-sm" />
              </TooltipProvider>
            )
            reference.render(
              <TooltipProvider>
                <ChatMarkdownDocument text={shown} fadeWords={fadeWords} className="text-sm" />
              </TooltipProvider>
            )
          })
          assert.equal(unwrapped(blocksContainer), unwrapped(wholeContainer), `${name} at ${shown.length} of ${text.length}`)
        }
        let length = 0
        for (let step = 0; length < text.length; step++) {
          length = whole ? text.length : Math.min(text.length, length + chunkSizes[step % chunkSizes.length]!)
          await show(text.slice(0, length), true)
        }
        // After the fade, the still-streaming blocks hold the same DOM as a plain document.
        await React.act(async () => {
          mock.timers.tick(WORD_SPANS_KEPT_MS)
          reference.render(
            <TooltipProvider>
              <ChatMarkdownDocument text={text} className="text-sm" />
            </TooltipProvider>
          )
        })
        const body = (container: Element) => container.querySelector('[data-slot="chat-markdown"]')!.innerHTML
        assert.equal(blocksContainer.querySelectorAll('[data-word]').length, 0, `${name}: no word spans after the fade`)
        assert.equal(body(blocksContainer), body(wholeContainer), `${name} after its words faded in`)
        await show(text, false)
        await React.act(async () => {
          blocks.unmount()
          reference.unmount()
        })
      }
    }
  } finally {
    mock.timers.reset()
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})
