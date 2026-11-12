import assert from 'node:assert/strict'
import { SessionDetailState } from '../apps/desktop/src/screens/session-detail-state.ts'

// Review regression: a content fragment must not notify/reparse earlier Markdown
// or rebuild the timeline. The native N3 case separately proves the actual UI path.
const source = new SessionDetailState()
const items = Array.from({ length: 1000 }, (_, i) => ({
  id: `i${i}`,
  turnId: 't',
  kind: 'assistantMessage',
  text: 'h'.repeat(2048),
  completed: true
}))
items.push({ id: 'active', turnId: 't', kind: 'assistantMessage', text: '', completed: false })
source.reset({ sequence: 10, session: { id: 's', items, turns: [], requests: [] } })
let oldNotifications = 0
let activeNotifications = 0
for (let i = 0; i < 1000; i++) source.subscribe(`i${i}`, () => oldNotifications++)
source.subscribe('active', () => activeNotifications++)
const first = source.item('i0')
const start = performance.now()
for (let i = 0; i < 300; i++) {
  assert.equal(
    source.apply({
      sequence: 11 + i,
      update: { kind: 'contentAppended', sessionId: 's', itemId: 'active', field: 'text', fragment: 'd'.repeat(32) }
    }),
    false
  )
}
assert.equal(source.item('i0'), first)
assert.equal(oldNotifications, 0)
assert.equal(activeNotifications, 300)
assert.equal(source.item('active').text.length, 9600)
assert.equal(
  source.apply({
    sequence: 10,
    update: { kind: 'contentAppended', sessionId: 's', itemId: 'active', field: 'text', fragment: 'duplicate' }
  }),
  false
)
assert.equal(source.item('active').text.length, 9600)
console.log(
  JSON.stringify({
    test: 'indexed detail fragment regression',
    historyItems: 1000,
    deltas: 300,
    elapsedMs: performance.now() - start,
    oldNotifications,
    activeNotifications,
    timelineInvalidations: 0
  })
)
const refreshed = {
  sequence: 400,
  session: { id: 's', items: [{ id: 'active', text: 'refreshed' }], turns: [], requests: [] }
}
source.reset()
source.reset(refreshed)
assert.equal(activeNotifications, 302, 'same-id resync must notify retained Item subscribers')
assert.equal(source.item('active').text, 'refreshed')
