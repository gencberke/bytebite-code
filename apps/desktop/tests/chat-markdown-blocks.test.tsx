import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import { answer, fileLinksAnswer, richAnswer } from '../src/components/session-timeline/timeline-samples'

/**
 * Streamed Markdown renders block by block (GEN-176). At every point of a stream, and once it
 * has finished, its DOM must be exactly what rendering the whole text as one document gives.
 */
const samples: Record<string, string> = {
  rich: richAnswer.text,
  fileLinks: fileLinksAnswer.text,
  inline: answer.text,
  indentedContinuation: '🙂a\n\t🙂a\n\t🙂a\n',
  indentedAfterBlank: '🙂a\n\n\t🙂a\n',
  plain: 'Günaydın, nasılsın?\nİyi çalışıyorum.  ',
  ambiguous: 'This is a list\n1. Item\n2. Next\n\nwww.example.org',
  breaks: 'First  \nsecond\n third',
  codeWithNul: '~~~ts\nconst a = "a\u0000b"\nconsole.log(a)\n~~~\nDone.',
  windowsCode: 'Before\r\n\r\n````ts\r\n\tconst a = "🤖"\r\n```\r\n\r\n   ````\t\r\nAfter.',
  mixedCode: '~~~\nfirst\r\nsecond\rthird\n\n~~~\r\n**After.**',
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
  plainParagraphs: [
    '\uFEFFEscaped \\*stars\\* and \\<script>, &amp; &quot; &#60;, emoji 🙂 and an interior \uFEFF.',
    '',
    'Plain text before an autolink: https://example.com or www.example.org, and someone@example.com.',
    '',
    'First line',
    'then a soft line break.',
    '',
    'An explicit break.  ',
    'The next line.',
    '',
    '> Quoted plain text.',
    '',
    '- Plain list item.',
    '',
    'Last plain paragraph.'
  ].join('\r\n'),
  lateDefinition: ['Before [x].', '', 'More text.', '', '> quoted [x]', '', '[x]: https://example.com/x'].join('\n')
}

const chunkSizes = [1, 3, 2, 7, 5, 1, 11, 4, 2, 9]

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
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { ChatMarkdown, ChatMarkdownDocument } = await import('../src/components/session-timeline/chat-markdown')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const blocksContainer = window.document.getElementById('blocks')!
  const wholeContainer = window.document.getElementById('whole')!
  try {
    for (const [name, text] of Object.entries(samples)) {
      for (const whole of [false, true]) {
        const blocks = createRoot(blocksContainer)
        const reference = createRoot(wholeContainer)
        const show = async (shown: string, streaming: boolean) => {
          await React.act(async () => {
            blocks.render(
              <TooltipProvider>
                <ChatMarkdown text={shown} streaming={streaming} className="text-sm" />
              </TooltipProvider>
            )
            reference.render(
              <TooltipProvider>
                <ChatMarkdownDocument text={shown} className="text-sm" />
              </TooltipProvider>
            )
          })
          assert.equal(
            blocksContainer.innerHTML,
            wholeContainer.innerHTML,
            `${name} at ${shown.length} of ${text.length}`
          )
        }
        let length = 0
        for (let step = 0; length < text.length; step++) {
          length = whole ? text.length : Math.min(text.length, length + chunkSizes[step % chunkSizes.length]!)
          await show(text.slice(0, length), true)
        }
        await show(text, false)
        await React.act(async () => {
          blocks.unmount()
          reference.unmount()
        })
      }
    }
    const root = createRoot(blocksContainer)
    const reply = (text: string) => <ChatMarkdown text={text} streaming />
    await React.act(async () => root.render(reply('Visit')))
    const paragraph = blocksContainer.querySelector('p')
    assert.ok(paragraph)
    await React.act(async () => root.render(reply('Visit https://example.com')))
    assert.equal(blocksContainer.querySelector('p'), paragraph, 'an appended autolink preserves the current paragraph')
    assert.equal(paragraph.querySelector('a')?.getAttribute('href'), 'https://example.com')
    await React.act(async () => root.unmount())
  } finally {
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})
