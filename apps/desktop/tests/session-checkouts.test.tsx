import assert from 'node:assert/strict'
import test from 'node:test'
import type { EngineEvent, SessionSummary, WorkspaceCheckoutEntry } from '../src/generated/contracts'
import { RealSessionCheckouts } from '../src/real-source/session-checkouts-source'

const entry = (workspace: string, label: string, isWorktree = false): WorkspaceCheckoutEntry => ({
  workspace,
  checkout: { label, isWorktree, detached: false }
})

const settle = () => new Promise((resolve) => setImmediate(resolve))

function harness() {
  let answer: WorkspaceCheckoutEntry[] = []
  const pending: (() => void)[] = []
  let reads = 0
  let held = false
  const focus = new Set<() => void>()
  const source = new RealSessionCheckouts({
    read: () => {
      reads++
      const result = answer
      if (!held) return Promise.resolve(result)
      return new Promise((resolve) => pending.push(() => resolve(result)))
    },
    onFocus: (listener) => {
      focus.add(listener)
      return () => focus.delete(listener)
    }
  })
  let published = 0
  source.subscribe(() => published++)
  return {
    source,
    focus,
    answer: (next: WorkspaceCheckoutEntry[]) => (answer = next),
    hold: (value: boolean) => (held = value),
    release: () => pending.splice(0).forEach((resolve) => resolve()),
    reads: () => reads,
    published: () => published
  }
}

const listed = (...workspaces: string[]) => ({ sessions: workspaces.map((workspace) => ({ workspace }) as SessionSummary) })
const turn = (status: string) =>
  ({ sequence: 1, update: { kind: 'turnChanged', sessionId: 'a', turn: { status } } }) as unknown as EngineEvent

test('checkouts are read only while watched, once per trigger, and an unchanged read publishes nothing', async () => {
  const h = harness()
  h.answer([entry('/app', 'main'), entry('/wt', 'feature', true)])
  h.source.snapshot(listed('/app'))
  h.source.event({ sequence: 2, update: { kind: 'checkoutSwitched', sessionIds: ['a'] } } as EngineEvent)
  await settle()
  assert.equal(h.reads(), 0, 'Projects view costs no reads')

  const stop = h.source.watch()
  await settle()
  assert.equal(h.reads(), 1)
  assert.equal(h.published(), 1)
  const first = h.source.read()
  assert.equal(first.get('/wt')?.label, 'feature')

  for (const listener of h.focus) listener()
  await settle()
  assert.equal(h.reads(), 2, 'focus reads again: a branch may have changed in a terminal')
  assert.equal(h.published(), 1, 'the same checkouts publish nothing')
  assert.equal(h.source.read(), first)

  h.answer([entry('/app', 'release'), entry('/wt', 'feature', true)])
  h.source.event({ sequence: 3, update: { kind: 'checkoutSwitched', sessionIds: ['a'] } } as EngineEvent)
  await settle()
  assert.equal(h.published(), 2)
  assert.equal(h.source.read().get('/app')?.label, 'release')
  assert.equal(h.source.read().get('/wt'), first.get('/wt'), 'an unchanged checkout keeps its object')

  h.source.snapshot(listed('/app'))
  await settle()
  assert.equal(h.reads(), 3, 'the same listed workspaces read nothing')
  h.source.snapshot(listed('/app', '/new'))
  await settle()
  assert.equal(h.reads(), 4, 'a new workspace is read')

  for (const status of ['working', 'stopping', 'working']) h.source.event(turn(status))
  await settle()
  assert.equal(h.reads(), 4, 'a Turn that is still working reads nothing, however often it changes')
  h.source.event(turn('completed'))
  await settle()
  assert.equal(h.reads(), 5, 'a settled Turn reads once: its agent may have switched branches')

  // The last Session of /new is archived, then restored: its workspace is read again.
  h.source.snapshot(listed('/app'))
  await settle()
  assert.equal(h.reads(), 5)
  h.source.snapshot(listed('/app', '/new'))
  await settle()
  assert.equal(h.reads(), 6, 'a workspace that left and came back is read again')

  stop()
  assert.equal(h.focus.size, 0)
  h.source.event({ sequence: 4, update: { kind: 'checkoutSwitched', sessionIds: ['a'] } } as EngineEvent)
  await settle()
  assert.equal(h.reads(), 6, 'nothing is read once no one watches')
})

test('requests during a read run as one read after it', async () => {
  const h = harness()
  h.hold(true)
  h.answer([entry('/app', 'main')])
  h.source.watch()
  assert.equal(h.reads(), 1)
  for (const listener of h.focus) listener()
  h.source.event({ sequence: 1, update: { kind: 'checkoutSwitched', sessionIds: ['a'] } } as EngineEvent)
  for (const listener of h.focus) listener()
  assert.equal(h.reads(), 1, 'no read overlaps another')
  h.answer([entry('/app', 'next')])
  h.hold(false)
  h.release()
  await settle()
  await settle()
  assert.equal(h.reads(), 2, 'three requests made during the read become one')
  assert.equal(h.source.read().get('/app')?.label, 'next')
})
