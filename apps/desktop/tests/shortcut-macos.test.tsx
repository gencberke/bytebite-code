import assert from 'node:assert/strict'
import test from 'node:test'

test('Turkish macOS punctuation needs Command even when Option or Shift produces the character', async () => {
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'navigator')
  Object.defineProperty(globalThis, 'navigator', { configurable: true, value: { platform: 'MacIntel' } })
  try {
    const { matchesShortcut } = await import('../src/lib/shortcuts')
    for (const [key, id] of [['[', 'navigate-back'], ['/', 'show-shortcuts']] as const) {
      const event = { key, metaKey: true, altKey: key === '[', shiftKey: key === '/', ctrlKey: false }
      assert.ok(matchesShortcut(event, id))
      assert.equal(matchesShortcut({ ...event, metaKey: false }, id), false)
    }
  } finally {
    if (previous) Object.defineProperty(globalThis, 'navigator', previous)
    else Reflect.deleteProperty(globalThis, 'navigator')
  }
})
