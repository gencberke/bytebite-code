import assert from 'node:assert/strict'
import test from 'node:test'
import type { CommandReceipt, RemoteAgentCall } from '../src/generated/contracts'
import type { Request } from '../src/remote-source/history-reader'
import type { RemotePeer } from '../src/remote-source/peer'
import {
  editQueueAction,
  queueActionCall,
  remoteQueueControl,
  removeQueueAction,
  resumeQueueAction,
  steerQueueAction,
  submitRemoteQueueAction
} from '../src/remote-source/queue-actions'

function peer(overrides: Partial<RemotePeer> = {}): RemotePeer {
  const unsupported = async () => assert.fail('unexpected host access')
  return {
    accountId: 'account',
    hostId: 'host',
    deviceId: 'device',
    grantId: 'grant',
    label: 'Host',
    cursor: 'cursor',
    online: true,
    scopes: ['read', 'operate'],
    features: ['sessionControls'],
    agent: unsupported as RemotePeer['agent'],
    io: unsupported as RemotePeer['io'],
    ...overrides
  }
}

function context(
  calls: RemoteAgentCall[],
  options: {
    peer?: RemotePeer
    revision?: string | undefined
    text?: Record<string, string>
    fail?: Error
    refreshes?: number
  } = {}
) {
  return {
    request: (async (call: RemoteAgentCall, kind: 'accepted') => {
      calls.push(call)
      if (options.fail) throw options.fail
      assert.equal(kind, 'accepted')
      return { kind: 'accepted' }
    }) as unknown as Request,
    peer: () => options.peer ?? peer(),
    turn: () => 'turn',
    revision: (sessionId: string) =>
      'revision' in options ? options.revision : sessionId === 'session' ? 'rev' : undefined,
    expectedText: (sessionId: string, entryId: string) =>
      sessionId === 'session' ? options.text?.[entryId] : undefined,
    refresh: () => {
      options.refreshes = (options.refreshes ?? 0) + 1
    }
  }
}

function accepted(receipt: CommandReceipt, commandId = 'command') {
  assert.equal(receipt.accepted, true)
  assert.equal(receipt.error, null)
  assert.equal(receipt.commandId, commandId)
  assert.equal(receipt.sessionId, 'session')
}

test('queue action builders use the compact host wire shape', () => {
  assert.deepEqual(editQueueAction('entry', 'old', 'new'), {
    kind: 'edit',
    entryId: 'entry',
    expectedText: 'old',
    text: 'new'
  })
  assert.deepEqual(removeQueueAction('entry', 'old'), {
    kind: 'remove',
    entryId: 'entry',
    expectedText: 'old'
  })
  assert.deepEqual(resumeQueueAction(), { kind: 'resume' })
  assert.deepEqual(steerQueueAction('entry', 'old'), {
    kind: 'steer',
    entryId: 'entry',
    expectedText: 'old'
  })
  assert.deepEqual(queueActionCall('session', 'rev', 'intent', resumeQueueAction()), {
    kind: 'queueAction',
    sessionId: 'session',
    revision: 'rev',
    intentId: 'intent',
    action: { kind: 'resume' }
  })
})

test('submitting a queue action requires scope, revision and reachable host, then refreshes', async () => {
  const calls: RemoteAgentCall[] = []
  for (const [overrides, message] of [
    [{ online: false }, /reconnect/],
    [{ features: [] }, /permission/],
    [{ scopes: ['read', 'respond'] }, /permission/]
  ] as const) {
    const refused = await submitRemoteQueueAction(
      context(calls, { peer: peer(overrides) }),
      'session',
      'command',
      resumeQueueAction()
    )
    assert.equal(refused.accepted, false)
    assert.match(refused.error ?? '', message)
  }
  assert.deepEqual(calls, [])
  const missing = await submitRemoteQueueAction(
    context(calls, { revision: undefined }),
    'session',
    'command',
    resumeQueueAction()
  )
  assert.equal(missing.accepted, false)
  assert.match(missing.error ?? '', /Reopen this session/)
  assert.deepEqual(calls, [])

  let refreshes = 0
  const ctx = context(calls, {})
  const originalRefresh = ctx.refresh
  ctx.refresh = () => {
    refreshes++
    originalRefresh()
  }
  const result = await submitRemoteQueueAction(ctx, 'session', 'command', editQueueAction('entry', 'old', 'new'))
  accepted(result)
  assert.equal(refreshes, 1)
  assert.deepEqual(calls, [
    {
      kind: 'queueAction',
      sessionId: 'session',
      revision: 'rev',
      intentId: 'command',
      action: { kind: 'edit', entryId: 'entry', expectedText: 'old', text: 'new' }
    }
  ])

  const failedCalls: RemoteAgentCall[] = []
  const failed = await submitRemoteQueueAction(
    context(failedCalls, { fail: new Error('State changed. Refresh before trying again.') }),
    'session',
    'command',
    resumeQueueAction()
  )
  assert.equal(failed.accepted, false)
  assert.equal(failed.error, 'State changed. Refresh before trying again.')
  assert.equal(failedCalls.length, 1)

  const empty = await submitRemoteQueueAction(
    context(calls),
    'session',
    'command',
    editQueueAction('entry', 'old', '   ')
  )
  assert.equal(empty.accepted, false)
  assert.match(empty.error ?? '', /Enter a message/)
  assert.equal(calls.length, 1)
})

test('remote queue control dispatches plain edits, removals, resumes and steers once', async () => {
  const calls: RemoteAgentCall[] = []
  const texts = { first: 'first text', second: 'second text' }
  const ctx = context(calls, { text: texts })
  const queue = remoteQueueControl(ctx)

  const edit = queue.editCommand('session', 'first', 'edited text', [], 'edit-command')
  assert.ok('command' in edit)
  assert.deepEqual(edit.command, {
    kind: 'editQueuedMessage',
    commandId: 'edit-command',
    sessionId: 'session',
    messageId: 'first',
    text: 'edited text',
    attachmentIds: []
  })
  // The edit keeps the expected text captured when editing began.
  texts.first = 'changed meanwhile'
  const conflict = queue.editCommand('session', 'first', 'replacement', [], 'conflict', undefined, 'first text')
  assert.ok('refused' in conflict)
  assert.match(conflict.refused.error ?? '', /changed/)
  accepted(await queue.submitCommand(edit.command)!, 'edit-command')
  texts.first = 'first text'
  assert.deepEqual(calls.pop(), {
    kind: 'queueAction',
    sessionId: 'session',
    revision: 'rev',
    intentId: 'edit-command',
    action: { kind: 'edit', entryId: 'first', expectedText: 'first text', text: 'edited text' }
  })

  const refusedEdit = queue.editCommand('session', 'first', 'x', ['attachment'], 'attached')
  assert.ok('refused' in refusedEdit)
  assert.equal(refusedEdit.refused.accepted, false)
  assert.match(refusedEdit.refused.error ?? '', /attachments and Skills/)

  accepted(await queue.remove('session', 'second', 'remove-command'), 'remove-command')
  assert.deepEqual(calls.pop(), {
    kind: 'queueAction',
    sessionId: 'session',
    revision: 'rev',
    intentId: 'remove-command',
    action: { kind: 'remove', entryId: 'second', expectedText: 'second text' }
  })

  accepted(await queue.resume('session', 'resume-command'), 'resume-command')
  assert.deepEqual(calls.pop(), {
    kind: 'queueAction',
    sessionId: 'session',
    revision: 'rev',
    intentId: 'resume-command',
    action: { kind: 'resume' }
  })

  assert.equal((await queue.steerQueued('session', 'first', 'old-turn', 'expired')).accepted, false)
  assert.equal(calls.length, 0)
  accepted(await queue.steerQueued('session', 'first', 'steer-command', 'turn'), 'steer-command')
  assert.deepEqual(calls.pop(), {
    kind: 'queueAction',
    sessionId: 'session',
    revision: 'rev',
    intentId: 'steer-command',
    action: { kind: 'steer', entryId: 'first', expectedText: 'first text' }
  })

  const command = {
    kind: 'removeQueuedMessage' as const,
    commandId: 'local-remove',
    sessionId: 'session',
    messageId: 'first'
  }
  accepted(await queue.submitCommand(command)!, 'local-remove')
  assert.deepEqual(calls.pop(), {
    kind: 'queueAction',
    sessionId: 'session',
    revision: 'rev',
    intentId: 'local-remove',
    action: { kind: 'remove', entryId: 'first', expectedText: 'first text' }
  })
  assert.equal(
    queue.submitCommand({
      kind: 'sendMessage',
      commandId: 'send',
      sessionId: 'session',
      text: 'hello'
    }),
    undefined
  )

  const gone = await queue.remove('session', 'missing', 'gone-command')
  assert.equal(gone.accepted, false)
  assert.match(gone.error ?? '', /no longer waiting/)
  assert.equal(calls.length, 0)
})
