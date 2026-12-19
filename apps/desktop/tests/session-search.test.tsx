import { strict as assert } from 'node:assert'
import { test } from 'node:test'
import { JSDOM } from 'jsdom'
import { findRange } from '@/components/session-search/find-range'

test('Find skips code newlines, hard breaks, image fallbacks and copy controls but keeps soft breaks and file links', () => {
  const dom = new JSDOM(
    '<article><div data-slot="chat-code-block"><span>alpha beta</span><pre>alpha\nbeta\nalpha  beta</pre></div>' +
      '<p>alpha<br>beta</p><p>alpha<span data-slot="chat-image-fallback">alpha beta</span>beta</p>' +
      '<p>alpha\n<button data-slot="chat-file-link">beta</button></p></article>'
  )
  try {
    const body = dom.window.document.querySelector('article')!
    assert.equal(findRange(body, 'alpha beta', 0)?.toString(), 'alpha  beta')
    assert.equal(findRange(body, 'alpha beta', 1)?.toString(), 'alpha\nbeta')
    assert.equal(findRange(body, 'alpha beta', 2), undefined)
    assert.equal(findRange(body, 'alphabeta', 0), undefined)
  } finally {
    dom.window.close()
  }
})

test('Find maps the requested occurrence across inline markup and skips controls and block breaks', () => {
  const dom = new JSDOM(
    "<article><p>🙂can’t <b>read</b> (a)</p><button>can’t read (a)</button><p>can't <em>read</em> (a)</p><p>café</p></article>"
  )
  try {
    const body = dom.window.document.querySelector('article')!
    const first = findRange(body, "CAN'T read (a)", 0)
    assert.equal(first?.toString(), 'can’t read (a)')
    assert.equal(first?.startOffset, 2)
    assert.equal(findRange(body, 'can’t read (a)', 1)?.toString(), "can't read (a)")
    assert.equal(findRange(body, 'can’t read (a)', 2), undefined)
    assert.equal(findRange(body, '(a) café', 0), undefined)
    assert.equal(findRange(body, 'cafe', 0), undefined)
    assert.equal(findRange(body, 'café', 0)?.toString(), 'café')
  } finally {
    dom.window.close()
  }
})
