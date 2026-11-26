import assert from 'node:assert/strict'
import test from 'node:test'
import { BranchFlow } from '../src/app/branch-flow'
import type { BranchSource } from '../src/app-source/branch-source'
import type { BranchList, BranchSwitchOutcome, SwitchBranchRequest } from '../src/generated/contracts'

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

test('a New session confirmation is dismissed when the draft moves to another target', async () => {
  const requests: SwitchBranchRequest[] = []
  const outcomes: BranchSwitchOutcome[] = [{ kind: 'needsConfirmation', workingSessions: ['Work in A'] }]
  const source: BranchSource = {
    read: async () => list,
    switch: async (request) => {
      requests.push(request)
      return outcomes.shift() ?? assert.fail('no second switch is sent')
    }
  }
  const flow = new BranchFlow(source, () => assert.fail('nothing switched'))
  await flow.pick({ kind: 'draft' }, 'feature', false)
  const launching = flow.prepareLaunch('revision-a')
  await tick()
  assert.deepEqual(flow.read().confirmation, { branch: 'feature', workingSessions: ['Work in A'] })

  // The draft now targets project B; the warning about A cannot authorize a switch there.
  flow.draftTargetChanged()
  assert.equal(flow.read().confirmation, undefined)
  flow.confirm(true)
  assert.deepEqual(await launching, { proceed: false })
  assert.deepEqual(requests, [
    {
      target: { kind: 'draft' },
      branch: 'feature',
      create: false,
      confirmed: false,
      expectedDraftRevision: 'revision-a'
    }
  ])
  flow.close()
})

test('a confirmation question that arrives after the draft moved on never opens', async () => {
  const reply = deferred<BranchSwitchOutcome>()
  const source: BranchSource = {
    read: async () => list,
    switch: () => reply.promise
  }
  const flow = new BranchFlow(source, () => assert.fail('nothing switched'))
  await flow.pick({ kind: 'draft' }, 'feature', false)
  const launching = flow.prepareLaunch('revision-a')
  await tick()

  // The draft moves to project B while A's switch is still being answered.
  flow.draftTargetChanged()
  reply.resolve({ kind: 'needsConfirmation', workingSessions: ['Work in A'] })
  assert.deepEqual(await launching, { proceed: false })
  assert.equal(flow.read().confirmation, undefined, "A's question is not asked over B")
  flow.close()
})

test('a late success or refusal for a draft that moved on never advances or fails the old send', async () => {
  for (const late of [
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
    assert.deepEqual(await launching, { proceed: false }, `a late ${late.kind} neither sends nor reports`)
    flow.close()
  }
})
