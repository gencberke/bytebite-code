import '../dom-assertions.mjs'
import assert from 'node:assert/strict'
import test from 'node:test'

const element = (label) => {
  const node = { nodeType: 1, outerHTML: `<button aria-label="${label}">` }
  return Object.assign(node, { cloneNode: () => ({ outerHTML: node.outerHTML }) })
}

test('a failed DOM comparison names both nodes without holding or printing their documents', () => {
  const save = element('Save')
  assert.equal(save, save)
  assert.throws(
    () => assert.equal(element('Close'), save, 'focus returns'),
    (error) => {
      assert.ok(error instanceof assert.AssertionError)
      assert.equal(error.message, 'focus returns: expected <button aria-label="Save">, got <button aria-label="Close">')
      assert.ok(error.actual === undefined && error.expected === undefined)
      return true
    }
  )
  assert.throws(() => assert.equal(null, save), { message: 'expected <button aria-label="Save">, got null' })
})

test('other comparisons keep Node’s own report', () => {
  assert.throws(() => assert.equal(1, 2), { actual: 1, expected: 2, code: 'ERR_ASSERTION' })
  assert.throws(() => assert.strictEqual('a', 'b', 'names differ'), { message: /^names differ/, actual: 'a' })
})
