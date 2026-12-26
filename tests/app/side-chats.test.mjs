import assert from 'node:assert/strict'
import { test } from 'node:test'
import { SideChats } from '../../apps/desktop/src/app/side-chats.ts'
import { partialWire } from './wire-fixture.ts'
/** @import { Command, CommandReceipt, SessionControl, SessionSummary, Snapshot } from '../../apps/desktop/src/generated/contracts.ts' */
/** @import { HistoryReader } from '../../apps/desktop/src/app-source/history-reader.ts' */
/** @import { SessionSource } from '../../apps/desktop/src/app-source/session-source.ts' */

/** @returns {{ promise: Promise<void>, resolve: () => void }} */
function gate() {
  let resolve = () => {}
  /** @type {Promise<void>} */
  const promise = new Promise((done) => {
    resolve = () => done(undefined)
  })
  return { promise, resolve }
}

/** @type {(command: Command, accepted?: boolean, error?: string | null) => CommandReceipt} */
const receipt = (command, accepted = true, error = null) => ({
  commandId: command.commandId,
  accepted,
  sessionId: 'side',
  projectId: null,
  turnId: 'side-turn',
  error
})

/** @returns {SessionControl} */
function sideControl() {
  return partialWire({
    epoch: 'epoch',
    sequence: 1,
    sessionId: 'side',
    summary: partialWire({ id: 'side', latestTurnStatus: 'working', latestTurnStartedAtMs: 1 }),
    latestTurn: partialWire({ id: 'side-turn', sessionId: 'side', position: 1, status: 'working' }),
    runtimePresent: true,
    pendingRequests: []
  })
}

/** @returns {{ chats: SideChats, commands: Command[], setControl: (fn: () => Promise<SessionControl>) => void, close: () => void }} */
function fixture() {
  /** @type {Command[]} */
  const commands = []
  /** @type {SessionSummary} */
  const parent = partialWire({ id: 'parent', title: 'Parent', latestTurnStatus: 'completed' })
  /** @type {SessionSummary} */
  const side = partialWire({
    id: 'side',
    title: 'Side chat',
    sideChatParentId: 'parent',
    latestTurnStartedAtMs: 1,
    latestTurnStatus: 'working'
  })
  /** @type {() => Promise<SessionControl>} */
  let readControl = async () => sideControl()
  /** @type {HistoryReader} */
  const historyReader = partialWire({
    control: (sessionId) => {
      assert.equal(sessionId, 'side')
      return readControl()
    }
  })
  /** @type {SessionSource} */
  const source = partialWire({
    commandId: () => `command-${commands.length + 1}`,
    submit: async (command) => {
      commands.push(command)
      return receipt(command)
    },
    historyReader
  })
  const chats = new SideChats(source)
  /** @type {Snapshot} */
  const snapshot = partialWire({ sessions: [parent, side] })
  chats.project(snapshot)
  assert.equal(chats.read('parent').summary?.id, 'side')
  return {
    chats,
    commands,
    setControl: (fn) => {
      readControl = fn
    },
    close: () => chats.close()
  }
}

test('Stop interrupts the side turn even while its pane control read is still pending', async () => {
  const f = fixture()
  const held = gate()
  let reads = 0
  f.setControl(async () => {
    reads++
    await held.promise
    return sideControl()
  })
  try {
    const stopping = f.chats.stop('parent')
    assert.equal(f.chats.read('parent').stopping, true)
    assert.equal(reads, 1)
    assert.equal(f.commands.length, 0)
    const duplicate = f.chats.stop('parent')
    assert.equal(reads, 1, 'a second press while stopping starts no second read')
    held.resolve()
    await Promise.all([stopping, duplicate])
    assert.deepEqual(f.commands, [
      { kind: 'interrupt', sessionId: 'side', turnId: 'side-turn', commandId: 'command-1' }
    ])
    assert.equal(f.chats.read('parent').stopping, false)
    assert.equal(f.chats.read('parent').error, undefined)
  } finally {
    f.close()
  }
})

test('a failed control read is shown and a later Stop can still interrupt the side turn', async () => {
  const f = fixture()
  let fail = true
  f.setControl(async () => {
    if (fail) throw new Error('History unavailable')
    return sideControl()
  })
  try {
    await f.chats.stop('parent')
    assert.match(f.chats.read('parent').error ?? '', /History unavailable/)
    assert.equal(f.chats.read('parent').stopping, false)
    assert.equal(f.commands.length, 0)

    fail = false
    await f.chats.stop('parent')
    assert.equal(f.chats.read('parent').error, undefined)
    assert.deepEqual(f.commands, [
      { kind: 'interrupt', sessionId: 'side', turnId: 'side-turn', commandId: 'command-1' }
    ])
  } finally {
    f.close()
  }
})
