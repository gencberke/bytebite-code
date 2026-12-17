import assert from 'node:assert/strict'
import test from 'node:test'
import { BranchFlow } from '../src/app/branch-flow'
import type { BranchSource } from '../src/app-source/branch-source'
import type { BranchList, BranchSwitchOutcome } from '../src/generated/contracts'

// The branch picker's flow over a scripted branch source (branch-switching spec): late
// list reads after the picker closed, and a New session confirmation whose draft moved on.

const list: BranchList = {
  workspace: '/workspace',
  current: 'main',
  branches: [
    { name: 'main', current: true, worktree: null },
    { name: 'feature', current: false, worktree: null }
  ],
  unavailable: null
}

function deferred<T>() {
  let resolve!: (value: T) => void
  const promise = new Promise<T>((done) => {
    resolve = done
  })
  return { promise, resolve }
}

const tick = () => new Promise((resolve) => setTimeout(resolve, 0))

test('a branch list read that answers after the picker closed is dropped', async () => {
  const read = deferred<BranchList>()
  const source: BranchSource = {
    read: () => read.promise,
    switch: () => assert.fail('nothing switches')
  }
  const flow = new BranchFlow(source, () => {})
  const target = { kind: 'session', sessionId: 's1' } as const
  flow.setOpen(target, true)
  assert.deepEqual(flow.read().list, { status: 'loading' })
  flow.setOpen(target, false)
  read.resolve(list)
  await tick()
  assert.equal(flow.read().open, undefined)
  assert.equal(flow.read().list, undefined, 'the late answer is neither shown nor kept')
  flow.close()
})

test('a late switch result never confirms, advances or fails a draft that moved on', async () => {
  for (const late of [
    { kind: 'needsConfirmation', workingSessions: ['Work in A'] },
    { kind: 'switched', checkout: { label: 'feature', isWorktree: false, detached: false } },
    { kind: 'refused', message: 'No local branch named “feature”.' },
    { kind: 'interrupted', message: 'Git did not finish switching branch.' }
  ] satisfies BranchSwitchOutcome[]) {
    const reply = deferred<BranchSwitchOutcome>()
    const source: BranchSource = {
      read: async () => list,
      switch: () => reply.promise
    }
    const flow = new BranchFlow(source, () => assert.fail(`a late ${late.kind} adopted a checkout`))
    await flow.pick({ kind: 'draft' }, 'feature', false)
    const launching = flow.prepareLaunch('revision-a')
    await tick()

    // The draft moves to project B while A's switch is still being answered.
    flow.draftTargetChanged()
    reply.resolve(late)
    await tick()
    assert.equal(flow.read().confirmation, undefined)
    assert.deepEqual(await launching, { proceed: false }, `a late ${late.kind} neither sends nor reports`)
    flow.close()
  }
})
