import assert from 'node:assert/strict'
import test from 'node:test'
import { visualFragment } from '../src/components/session-timeline/visual-fragment'
import { visualExpression } from '../src/components/session-timeline/visual-expression'

test('a visual is restricted to local numeric controls and a bounded set of views', () => {
  const { initial, tabs } = visualFragment(
    [
      '<label>Connections<input type="range" name="pool" min="1" max="12" value="5"></label>',
      '<section data-tab="Queue"><output data-expr="max(0,18-pool/0.4)"></output></section>',
      '<section data-tab="Capacity"><meter max="30" data-expr="pool/0.4"></meter></section>'
    ].join('')
  )
  assert.deepEqual([...tabs.keys()], ['Queue', 'Capacity'])
  const queue = tabs.get('Queue')?.[0]
  assert.ok(queue && typeof queue !== 'string' && queue.tag === 'output')
  assert.equal(queue.value(initial), 5.5)
  assert.equal(queue.value(new Map([['pool', 8]])), 0)
  assert.equal(visualExpression('min(-2, -3) * (4+2)', new Set())(initial), -18)
})

test('unsupported active content, unresolved names and unbounded input cannot create a preview', () => {
  for (const source of [
    '<script>alert(1)</script>',
    '<img src="http://127.0.0.1/">',
    '<iframe srcdoc="bad"></iframe>',
    '<svg><a href="https://example.org">URL</a></svg>',
    '<p style="background:url(https://example.org)">x</p>',
    '<details ontoggle="alert(1)">text</details>',
    '<form><input name="x"></form>',
    '<input type="text" name="x">',
    '<input type="range" name="x" step="0">',
    '<output data-expr="x"><input type="range" name="x"></output>',
    '<output data-expr="x"></output>',
    '<output data-expr="Math.random()"></output>',
    '<output data-expr="constructor.constructor(1)"></output>',
    '<output data-expr="1+"></output>',
    '<section data-tab="A"></section>'.repeat(2),
    '<div>'.repeat(16) + 'x' + '</div>'.repeat(16),
    '<br>'.repeat(400),
    'x'.repeat(16385)
  ])
    assert.throws(() => visualFragment(source), Error, source.slice(0, 50))
  assert.throws(() => visualExpression('1+'.repeat(48) + '1', new Set()))
})
