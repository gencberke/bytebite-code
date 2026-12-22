import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'

test('settled fences enhance in place, keep source available and never activate diagram links', async () => {
  const { window } = new JSDOM('<!doctype html><div id="root"></div>', {
    url: 'http://localhost/',
    pretendToBeVisual: true
  })
  const saved = new Map<string, PropertyDescriptor | undefined>()
  function install(name: string, value: unknown) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  for (const name of [
    'window',
    'document',
    'navigator',
    'Node',
    'Document',
    'Element',
    'HTMLElement',
    'SVGElement',
    'DocumentFragment',
    'customElements',
    'NodeFilter',
    'MutationObserver',
    'CustomEvent',
    'getComputedStyle',
    'requestAnimationFrame',
    'cancelAnimationFrame'
  ] as const)
    install(name, window[name])
  class LayoutObserver {
    observe() {}
    unobserve() {}
    disconnect() {}
  }
  install('ResizeObserver', LayoutObserver)
  const enter = new Map<Element, () => void>()
  class Viewport {
    constructor(private deliver: (entries: { target: Element; isIntersecting: boolean }[]) => void) {}
    observe(target: Element) {
      enter.set(target, () => this.deliver([{ target, isIntersecting: true }]))
    }
    unobserve(target: Element) {
      enter.delete(target)
    }
    disconnect() {
      enter.clear()
    }
  }
  install('IntersectionObserver', Viewport)
  install('IS_REACT_ACT_ENVIRONMENT', true)
  // Use Pele's non-canvas text measurement in the headless window.
  Object.defineProperty(window.HTMLCanvasElement.prototype, 'getContext', { value: () => null })
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { ChatCodeBlock } = await import('../src/components/session-timeline/chat-code-block')
  const { ClipboardWriter } = await import('../src/components/session-timeline/copy-button')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  const code = 'const n = 2\r\nconst tag = "<img src=x>"'
  const diagram = 'flowchart LR\nA[Start] --> B[End]\nclick A "https://example.com"'
  const formula = '\\frac{1}{2}'
  let copied = ''
  async function show(enhance: boolean, drawing = diagram) {
    await React.act(async () => {
      root.render(
        <TooltipProvider>
          <ClipboardWriter.Provider
            value={async (text) => {
              copied = text
            }}
          >
            <ChatCodeBlock code={code} language="ts" enhance={enhance} />
            <ChatCodeBlock code={drawing} language="mermaid" enhance={enhance} />
            <ChatCodeBlock code={formula} language="math" enhance={enhance} />
            <ChatCodeBlock code={'\\notARealCommand'} language="latex" enhance={enhance} />
            <ChatCodeBlock code={'A'.repeat(40000)} language="ts" enhance={enhance} />
            <ChatCodeBlock code={'\\def\\repeat#1{#1#1}\\repeat{x}'} language="math" enhance={enhance} />
          </ClipboardWriter.Provider>
        </TooltipProvider>
      )
    })
  }
  try {
    await show(false)
    assert.equal(container.querySelectorAll('pre').length, 6)
    assert.equal(container.querySelector('code span, math, [aria-label="Expand diagram"]'), null)
    await show(true)
    const blocks = container.querySelectorAll('[data-slot="chat-code-block"]')
    const syntax = blocks[0]!
    const graph = blocks[1]!
    await React.act(async () => {
      for (const [target, reveal] of enter) if (target !== syntax) reveal()
    })
    for (let i = 0; i < 200; i++) {
      if (
        graph.querySelector('[aria-label="Expand diagram"] svg') &&
        container.querySelector('mfrac') &&
        blocks[5]!.textContent?.includes('Preview unavailable')
      )
        break
      await React.act(async () => {
        await new Promise((resolve) => setTimeout(resolve, 20))
      })
    }
    assert.equal(syntax.querySelector('code span'), null, 'offscreen source stays plain while visible blocks render')
    await React.act(async () => enter.get(syntax)?.())
    for (let i = 0; i < 200 && !syntax.querySelector('code span'); i++) {
      await React.act(async () => {
        await new Promise((resolve) => setTimeout(resolve, 20))
      })
    }
    assert.equal(syntax.querySelector('code')?.textContent, code)
    assert.match(syntax.querySelector('code span')?.getAttribute('style') ?? '', /--syntax-/)
    assert.equal(syntax.querySelector('img'), null)
    assert.ok(blocks[2]!.querySelector('math mfrac'))
    assert.equal(blocks[3]!.querySelector('code')?.textContent, '\\notARealCommand')
    assert.equal(blocks[4]!.querySelector('code')?.textContent?.length, 40000)
    assert.match(blocks[5]!.textContent ?? '', /Preview unavailable/)
    const svg = graph.querySelector('[aria-label="Expand diagram"] svg')
    assert.ok(svg)
    assert.match(svg.textContent ?? '', /Start/)
    assert.equal(svg.querySelector('a, image, foreignObject, script, [href], [onclick]'), null)
    async function click(label: string) {
      const button = graph.querySelector<HTMLButtonElement>(`[aria-label="${label}"]`)
      assert.ok(button)
      await React.act(async () => button.click())
    }
    await click('Copy code')
    assert.equal(copied, diagram)
    await click('Show code')
    assert.equal(graph.querySelector('code')?.textContent, diagram)
    await click('Show diagram')
    assert.ok(graph.querySelector('[aria-label="Expand diagram"] svg'))
    await show(true, 'unknown diagram')
    assert.equal(graph.querySelector('code')?.textContent, 'unknown diagram')
    assert.equal(graph.querySelector('[aria-label="Expand diagram"]'), null)
  } finally {
    await React.act(async () => root.unmount())
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})
