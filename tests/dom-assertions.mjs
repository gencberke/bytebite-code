/**
 * Keeps a failed comparison of DOM nodes readable. Node describes both values of a failed
 * `assert.equal`, and a jsdom node reaches its whole window: a wrong focus target grew the test
 * process past 2 GB, so the runaway guard killed it and hid the assertion.
 */
import assert from 'node:assert'

const isNode = (value) => typeof value === 'object' && value !== null && typeof value.nodeType === 'number'
const describe = (value) => (isNode(value) ? (value.cloneNode?.(false).outerHTML ?? value.nodeName) : String(value))

for (const target of [assert, assert.strict])
  for (const name of target === assert ? ['strictEqual'] : ['equal', 'strictEqual']) {
    const original = target[name]
    target[name] = function compare(actual, expected, message) {
      if (!isNode(actual) && !isNode(expected)) return Reflect.apply(original, this, arguments)
      if (Object.is(actual, expected)) return
      if (message instanceof Error) throw message
      throw new assert.AssertionError({
        message: `${message ? `${message}: ` : ''}expected ${describe(expected)}, got ${describe(actual)}`,
        // Node appends its own diff of both values to a named strictEqual failure.
        operator: 'same node',
        stackStartFn: compare
      })
    }
  }
