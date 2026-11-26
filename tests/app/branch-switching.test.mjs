import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ScriptedEngine, openRealController, settle } from './scripted-engine-connection.ts'
/** @import { BranchList, BranchSwitchOutcome, BranchTarget, ReadWorkspaceFileRequest, SwitchBranchRequest } from '../../apps/desktop/src/generated/contracts.ts' */

// The branch picker's switch through the real controller and source over a
// scripted engine (branch-switching spec): New session switches before its first
// message, and an open Session's label follows a switch at once.

const main = { label: 'main', isWorktree: false, detached: false }
/** @type {BranchList} */
const list = {
  workspace: '/workspace',
  current: 'main',
  branches: [
    { name: 'main', current: true, worktree: null },
    { name: 'feature', current: false, worktree: null }
  ],
  unavailable: null
}

/** The host's branch commands: each switch answers with the next scripted outcome. */
function branchHost(engine, /** @type {BranchSwitchOutcome[]} */ outcomes) {
  /** @type {SwitchBranchRequest[]} */
  const requests = []
  engine.handlers.set('read_branches', () => list)
  engine.handlers.set('switch_branch', (args) => {
    requests.push(args.request)
    return outcomes.shift() ?? assert.fail('unexpected switch')
  })
  return requests
}

/** The order in which the host saw switches and first messages. */
const launchOrder = (/** @type {ScriptedEngine} */ engine) =>
  engine.calls
    .filter(
      (call) => call.name === 'switch_branch' || (call.name === 'dispatch' && call.args.command.kind === 'startSession')
    )
    .map((call) => (call.name === 'dispatch' ? 'startSession' : 'switch'))

async function openDraft(outcomes) {
  const engine = new ScriptedEngine()
  engine.snapshot.draft = { ...engine.snapshot.draft, checkout: main }
  const requests = branchHost(engine, outcomes)
  const f = await openRealController(engine)
  return { engine, requests, f }
}

test('New session switches to the picked branch before it sends the first message', async () => {
  const { engine, requests, f } = await openDraft([{ kind: 'switched', checkout: { ...main, label: 'feature' } }])
  try {
    const branches = f.controller.branches
    branches.setOpen({ kind: 'draft' }, true)
    await settle()
    await branches.pick({ kind: 'draft' }, 'feature', false)
    // Picking only records the choice.
    assert.deepEqual(branches.read().draftChoice, { branch: 'feature', create: false })
    assert.equal(engine.callsOf('switch_branch').length, 0)

    f.controller.setDraft('Start here')
    await f.controller.send('send')
    await settle()
    assert.deepEqual(launchOrder(engine), ['switch', 'startSession'])
    assert.deepEqual(requests, [
      { target: { kind: 'draft' }, branch: 'feature', create: false, confirmed: false, expectedDraftRevision: 'r1' }
    ])
    assert.equal(branches.read().draftChoice, undefined)
  } finally {
    f.close()
  }
})

test('a refused New session switch sends nothing and keeps the draft with the reason', async () => {
  const refusal = 'error: Your local changes would be overwritten by checkout'
  const { engine, f } = await openDraft([{ kind: 'refused', message: refusal }])
  try {
    await f.controller.branches.pick({ kind: 'draft' }, 'topic', true)
    f.controller.setDraft('Start here')
    await f.controller.send('send')
    await settle()
    assert.deepEqual(launchOrder(engine), ['switch'])
    assert.equal(f.controller.composer.readDraft(), 'Start here')
    assert.equal(f.controller.composer.status().error, refusal)
    assert.deepEqual(f.controller.branches.read().draftChoice, { branch: 'topic', create: true })
  } finally {
    f.close()
  }
})

test('New session asks before switching under working Sessions, then switches and sends', async () => {
  const { engine, requests, f } = await openDraft([
    { kind: 'needsConfirmation', workingSessions: ['Other work'] },
    { kind: 'switched', checkout: { ...main, label: 'feature' } }
  ])
  try {
    await f.controller.branches.pick({ kind: 'draft' }, 'feature', false)
    f.controller.setDraft('Start here')
    const sending = f.controller.send('send')
    await settle()
    assert.deepEqual(f.controller.branches.read().confirmation, { branch: 'feature', workingSessions: ['Other work'] })
    assert.deepEqual(launchOrder(engine), ['switch'])
    f.controller.branches.confirm(true)
    await sending
    await settle()
    assert.deepEqual(launchOrder(engine), ['switch', 'switch', 'startSession'])
    assert.deepEqual(
      requests.map((request) => [request.confirmed, request.expectedDraftRevision]),
      [
        [false, 'r1'],
        [true, 'r1']
      ]
    )
  } finally {
    f.close()
  }
})

test('a New session reconfigured while its branch switches sends nothing to the new setup', async () => {
  const { engine, f } = await openDraft([])
  /** @type {(outcome: BranchSwitchOutcome) => void} */
  let answer = () => {}
  engine.handlers.set(
    'switch_branch',
    () =>
      new Promise((resolve) => {
        answer = resolve
      })
  )
  try {
    await f.controller.branches.pick({ kind: 'draft' }, 'feature', false)
    f.controller.setDraft('Start here')
    const sending = f.controller.send('send')
    await settle()
    assert.deepEqual(launchOrder(engine), ['switch'])
    // The user changes the draft's setup while the switch is still answering.
    void f.controller.configure('other-model')
    answer({ kind: 'switched', checkout: { ...main, label: 'feature' } })
    await sending
    await settle()
    assert.deepEqual(launchOrder(engine), ['switch'], 'no first message reaches the new setup')
    assert.equal(f.controller.composer.readDraft(), 'Start here')
    assert.match(f.controller.composer.status().error ?? '', /draft changed/)
  } finally {
    f.close()
  }
})

test('cancelling the confirmation keeps the New session draft unsent', async () => {
  const { engine, f } = await openDraft([{ kind: 'needsConfirmation', workingSessions: ['Other work'] }])
  try {
    await f.controller.branches.pick({ kind: 'draft' }, 'feature', false)
    f.controller.setDraft('Start here')
    const sending = f.controller.send('send')
    await settle()
    f.controller.branches.confirm(false)
    await sending
    assert.deepEqual(launchOrder(engine), ['switch'])
    assert.equal(f.controller.composer.readDraft(), 'Start here')
    assert.equal(f.controller.composer.status().error, undefined)
  } finally {
    f.close()
  }
})

test('moving New session to another folder dismisses a confirmation asked for the old one', async () => {
  const { engine, f } = await openDraft([{ kind: 'needsConfirmation', workingSessions: ['Work in A'] }])
  try {
    await f.controller.branches.pick({ kind: 'draft' }, 'feature', false)
    f.controller.setDraft('Start here')
    const sending = f.controller.send('send')
    await settle()
    assert.ok(f.controller.branches.read().confirmation)
    await f.controller.chooseTarget('/elsewhere', null)
    assert.equal(f.controller.branches.read().confirmation, undefined)
    // A late Switch on the dismissed dialog authorizes nothing.
    f.controller.branches.confirm(true)
    await sending
    await settle()
    assert.deepEqual(launchOrder(engine), ['switch'])
  } finally {
    f.close()
  }
})

test('changing the New session folder forgets the picked branch', async () => {
  const { f } = await openDraft([])
  try {
    await f.controller.branches.pick({ kind: 'draft' }, 'feature', false)
    await f.controller.chooseTarget('/elsewhere', null)
    assert.equal(f.controller.branches.read().draftChoice, undefined)
  } finally {
    f.close()
  }
})

test("an open Session's checkout label follows its switch at once", async () => {
  const engine = new ScriptedEngine()
  engine.addSession('s1')
  branchHost(engine, [{ kind: 'switched', checkout: { ...main, label: 'feature' } }])
  const f = await openRealController(engine)
  try {
    await f.controller.select('s1')
    await settle()
    /** @type {BranchTarget} */
    const target = { kind: 'session', sessionId: 's1' }
    f.controller.branches.setOpen(target, true)
    await settle()
    assert.equal(f.controller.branches.read().list?.status, 'ready')
    await f.controller.branches.pick(target, 'feature', false)
    assert.equal(f.controller.composerView.read().checkout?.label, 'feature')
    assert.equal(f.controller.branches.read().open, undefined)
  } finally {
    f.close()
  }
})

test('a switch reads the open file and Changes again from the new branch', async () => {
  const engine = new ScriptedEngine()
  engine.addSession('s1')
  // Another Session in a folder inside the same worktree sees the same checkout.
  engine.addSession('s2', { summary: { workspace: '/workspace/src' } })
  branchHost(engine, [{ kind: 'switched', checkout: { ...main, label: 'feature' } }])
  const answer = engine.handlers.get('switch_branch')
  // The engine names the Sessions of the switched worktree before it answers.
  engine.handlers.set('switch_branch', (args) => {
    engine.emit({ kind: 'checkoutSwitched', sessionIds: ['s1', 's2'] })
    return answer(args)
  })
  let branch = 'main'
  engine.handlers.set('read_workspace_file', (args) => {
    const request = /** @type {ReadWorkspaceFileRequest} */ (args.request)
    return {
      sessionId: request.sessionId,
      workspaceBinding: 'binding',
      path: request.path,
      revision: branch,
      sizeBytes: branch.length,
      content: {
        kind: 'textComplete',
        text: `${branch}\n`,
        startByte: 0,
        endByte: branch.length + 1,
        startLine: 1,
        endLine: 1,
        totalLines: 1,
        eof: true,
        clampedLine: null,
        nextCursor: null
      }
    }
  })
  const changesRead = []
  engine.handlers.set('read_workspace_changes', ({ sessionId }) => {
    changesRead.push(branch)
    return { epoch: engine.snapshot.epoch, sessionId, workspace: '/workspace', data: { kind: 'noGit' } }
  })
  const f = await openRealController(engine)
  try {
    await f.controller.select('s1')
    const files = f.source.workspaceFiles
    const fileText = (sessionId) => {
      const content = files.file(sessionId, 'notes.md')?.result?.content
      return content?.kind === 'textComplete' ? content.text : undefined
    }
    files.setVisible({ kind: 'file', sessionId: 's2', path: 'notes.md' })
    await settle()
    files.setVisible({ kind: 'file', sessionId: 's1', path: 'notes.md' })
    f.source.workspaceChanges.open('s1', true)
    await settle()
    assert.equal(fileText('s1'), 'main\n')
    assert.equal(fileText('s2'), 'main\n')
    assert.deepEqual(changesRead, ['main'])

    branch = 'feature'
    /** @type {BranchTarget} */
    const target = { kind: 'session', sessionId: 's1' }
    await f.controller.branches.pick(target, 'feature', false)
    await settle()
    assert.equal(fileText('s1'), 'feature\n', 'the open file shows the new branch')
    assert.deepEqual(changesRead, ['main', 'feature'], 'Changes are read again')

    // The other Session's file, read before the switch, is read again when it is shown.
    files.setVisible({ kind: 'file', sessionId: 's2', path: 'notes.md' })
    await settle()
    assert.equal(fileText('s2'), 'feature\n')
  } finally {
    f.close()
  }
})
