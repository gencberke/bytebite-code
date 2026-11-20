import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { ComposerFlow } from '../../apps/desktop/src/app/composer-flow.ts'
import { SessionController } from '../../apps/desktop/src/app/session-controller.ts'
import { MockWorld } from '../../apps/desktop/src/mock/mock-world.ts'
import { createMockSessionSource } from '../../apps/desktop/src/mock/session-source.ts'
import { RealAttachments } from '../../apps/desktop/src/real-source/attachment-source.ts'
import { partialWire } from './wire-fixture.ts'
/** @import { AttachmentDragEvent, AttachmentTarget } from '../../apps/desktop/src/app-source/attachment-source.ts' */
/** @import { Command, CommandReceipt, MessageAttachment } from '../../apps/desktop/src/generated/contracts.ts' */

const platform = { chooseWorkspace: async () => undefined }
/** What the Session screen shows: the composer error of the target in view, else the controller's. */
const shownError = (/** @type {SessionController} */ controller) =>
  controller.composerStatus.error ?? controller.read().error

/** @param {(base: ReturnType<typeof createMockSessionSource>) => Partial<ReturnType<typeof createMockSessionSource>>} [wrap] */
async function mockController(wrap = () => ({})) {
  const world = new MockWorld(108, 'ready', 'm1')
  const base = createMockSessionSource(world)
  const controller = new SessionController({ ...base, ...wrap(base) }, platform)
  await setImmediate()
  return {
    world,
    base,
    controller,
    close() {
      controller.close()
      world.close()
    }
  }
}

test('a refused send stays with its Session and a later action error in that Session is visible', async () => {
  const { world, controller, close } = await mockController((base) => ({
    /** @param {Command} command */
    submit(command) {
      if (command.kind === 'sendMessage' && command.sessionId === first)
        return Promise.resolve(partialWire({ commandId: command.commandId, accepted: false, error: 'Send refused.' }))
      if (command.kind === 'renameSession')
        return Promise.resolve(partialWire({ commandId: command.commandId, accepted: false, error: 'Rename refused.' }))
      return base.submit(command)
    }
  }))
  const first = world.snapshot().sessions[0].id
  try {
    await controller.openDraft()
    controller.setDraft('Start another Session')
    await controller.send()
    await setImmediate()
    const second = controller.read().selected
    assert.ok(second && second !== first)
    await controller.select(first)
    await setImmediate()
    controller.setDraft('Run the checks')
    await controller.send()
    assert.equal(shownError(controller), 'Send refused.')

    await controller.select(second)
    await setImmediate()
    assert.equal(shownError(controller), undefined)

    await controller.select(first)
    await setImmediate()
    assert.equal(shownError(controller), 'Send refused.')
    await controller.action({ kind: 'renameSession', commandId: controller.commandId(), sessionId: first, title: 'x' })
    assert.equal(shownError(controller), 'Rename refused.')
    assert.equal(controller.composer.readDraft(), 'Run the checks')
  } finally {
    close()
  }
})

test('Continue clicked twice while pending sends once', async () => {
  /** @type {Command[]} */
  const sent = []
  /** @type {(() => void)[]} */
  const releases = []
  const { world, controller, close } = await mockController((base) => ({
    history: undefined,
    historyReader: {
      ...base.historyReader,
      async control(sessionId) {
        const value = await base.historyReader.control(sessionId)
        return {
          ...value,
          latestTurn: { ...value.latestTurn, status: /** @type {const} */ ('interrupted') },
          runtimePresent: false,
          restartContinuation: {
            sessionId,
            turnId: value.latestTurn.id,
            reason: 'Work may have taken effect',
            canContinue: true,
            autoContinueAt: null
          }
        }
      }
    },
    /** @returns {Promise<CommandReceipt>} */
    submit(command) {
      if (command.kind !== 'continueInterruptedTurn') return base.submit(command)
      sent.push(command)
      // Like the engine, a second continuation of the same Turn is refused.
      const accepted = sent.length === 1
      return new Promise((resolve) => {
        releases.push(() =>
          resolve(
            partialWire({ commandId: command.commandId, accepted, error: accepted ? null : 'Already continued.' })
          )
        )
      })
    }
  }))
  const id = world.snapshot().sessions[0].id
  try {
    await controller.select(id)
    await setImmediate()
    const offer = controller.restartContinuation
    assert.ok(offer)
    const first = controller.continueRestart(id, offer.turnId)
    const second = controller.continueRestart(id, offer.turnId)
    await setImmediate()
    for (const release of releases) release()
    await Promise.all([first, second])
    assert.equal(sent.length, 1)
    assert.equal(shownError(controller), undefined)
  } finally {
    close()
  }
})

test('steering with a queued message clicked twice while pending sends once', async () => {
  const calls = []
  /** @type {((receipt: CommandReceipt) => void)[]} */
  const resolvers = []
  const { world, base, controller, close } = await mockController()
  const id = world.snapshot().sessions[0].id
  const work = /** @type {any} */ (base.workControl)
  work.steerQueued = (
    /** @type {string} */ sessionId,
    /** @type {string} */ messageId,
    /** @type {string} */ commandId
  ) => {
    calls.push({ sessionId, messageId, commandId })
    return new Promise((done) => {
      resolvers.push(done)
    })
  }
  const settleAll = () => {
    for (const [index, done] of resolvers.entries())
      done(partialWire({ commandId: calls[index].commandId, accepted: true }))
  }
  try {
    await controller.select(id)
    const first = controller.steerQueued(id, 'queued-1', 'turn-1')
    const second = controller.steerQueued(id, 'queued-1', 'turn-1')
    await setImmediate()
    settleAll()
    await Promise.all([first, second])
    assert.equal(calls.length, 1)
    // Once settled, steering again is a new deliberate action.
    const third = controller.steerQueued(id, 'queued-2', 'turn-1')
    await setImmediate()
    settleAll()
    await third
    assert.equal(calls.length, 2)
  } finally {
    close()
  }
})

/** @type {AttachmentTarget} */
const sessionA = { kind: 'session', id: 'a' }
/** @type {AttachmentTarget} */
const sessionB = { kind: 'session', id: 'b' }
/** @type {(id: string, name: string) => MessageAttachment} */
const metadata = (id, name) => ({ id, name, kind: 'text', mimeType: 'text/plain', sizeBytes: 5 })

/** A native composer over the real attachment intake; only the host port is replaced. */
function nativeComposer(
  /** @type {{ prepare?: (owner: string | null, input: any) => Promise<MessageAttachment> }} */ options = {}
) {
  /** @type {Set<(event: AttachmentDragEvent) => void>} */
  const dragListeners = new Set()
  let ids = 0
  const attachments = new RealAttachments(
    {
      pick: async () => [],
      listenDrag: async (listener) => {
        dragListeners.add(listener)
        return () => dragListeners.delete(listener)
      },
      prepare:
        options.prepare ??
        (async (_owner, input) => {
          const name = input.kind === 'selectedPath' ? (input.path.split('/').at(-1) ?? '') : input.name
          return metadata(`host-${name}`, name)
        }),
      remove: async () => {},
      readDraft: async () => assert.fail('no previews'),
      readMessage: async () => assert.fail('no previews'),
      readQueue: async () => assert.fail('no previews')
    },
    () => `client-${++ids}`
  )
  /** @type {Command[]} */
  const submitted = []
  const state = { target: sessionA }
  const flow = new ComposerFlow(
    {
      attachments,
      commandId: () => `command-${submitted.length + 1}`,
      submit: async (command) => {
        submitted.push(command)
        return partialWire({ commandId: command.commandId, accepted: true })
      }
    },
    () => ({ target: state.target, beforeSend: () => undefined, firstMessageAccepted: () => {} })
  )
  /** @param {AttachmentDragEvent} event */
  const drag = (event) => {
    for (const listener of dragListeners) listener(event)
  }
  return { attachments, flow, submitted, state, drag, dragListeners }
}

test('attachment preparation pending in one Session leaves another Session free to send and edit', async () => {
  /** @type {(value: MessageAttachment) => void} */
  let finish = () => {}
  const { attachments, flow, submitted, state } = nativeComposer({
    prepare: (_owner, input) =>
      input.name === 'slow.pdf'
        ? new Promise((done) => {
            finish = done
          })
        : Promise.resolve(metadata(`host-${input.name}`, input.name))
  })
  flow.files('paste', [new File(['pdf'], 'slow.pdf', { type: 'application/pdf' })])
  const sendingA = flow.send()
  await setImmediate()
  assert.equal(flow.status(sessionA).sending, true)

  state.target = sessionB
  assert.equal(flow.status().sending, undefined)
  flow.files('paste', [new File(['notes'], 'notes.txt', { type: 'text/plain' })])
  flow.files('paste', [new File(['extra'], 'extra.txt', { type: 'text/plain' })])
  await setImmediate()
  const extra = attachments.draft(sessionB).find((item) => item.name === 'extra.txt')
  assert.ok(extra)
  flow.removeAttachment(extra.id)
  await setImmediate()
  assert.deepEqual(
    attachments.draft(sessionB).map((item) => item.name),
    ['notes.txt']
  )
  flow.setDraft('Session B keeps working')
  await flow.send()
  assert.deepEqual(
    submitted.map((command) => [command.kind, command.kind === 'submitAttachedMessage' ? command.target : undefined]),
    [['submitAttachedMessage', { kind: 'session', sessionId: 'b' }]]
  )
  assert.equal(flow.readDraft(sessionB), '')

  finish(metadata('host-slow', 'slow.pdf'))
  await sendingA
  assert.equal(submitted.length, 2)
  assert.equal(flow.status(sessionA).sending, false)
  flow.close()
})

test('a native drop attaches only to a mounted composer that accepts it', async () => {
  const { attachments, flow, drag, dragListeners } = nativeComposer()
  const settle = () => setImmediate()

  // No composer in view (Settings open): nothing listens and nothing is attached.
  await settle()
  drag({ kind: 'enter', id: 1 })
  drag({ kind: 'drop', id: 1, paths: ['/tmp/ignored.txt'] })
  await settle()
  assert.equal(flow.status().dragging, undefined)
  assert.deepEqual(attachments.draft(sessionA), [])

  // A visible composer takes the drop for the target captured on entry.
  let accepts = true
  const release = flow.listenDrag(() => accepts)
  await settle()
  drag({ kind: 'enter', id: 2 })
  assert.equal(flow.status().dragging, true)
  drag({ kind: 'drop', id: 2, paths: ['/tmp/kept.txt'] })
  assert.equal(flow.status().dragging, false)
  await settle()
  assert.deepEqual(
    attachments.draft(sessionA).map((item) => item.name),
    ['kept.txt']
  )

  // Covered by a dialog or switching Sessions: no drop indicator and nothing attached.
  accepts = false
  drag({ kind: 'enter', id: 3 })
  assert.equal(flow.status().dragging, false)
  drag({ kind: 'drop', id: 3, paths: ['/tmp/covered.txt'] })
  // A dialog that opens mid-gesture also refuses the drop.
  accepts = true
  drag({ kind: 'enter', id: 4 })
  accepts = false
  drag({ kind: 'drop', id: 4, paths: ['/tmp/late-dialog.txt'] })
  await settle()
  assert.equal(attachments.draft(sessionA).length, 1)

  // Unmounting mid-gesture (Settings opened) clears the indicator and stops listening.
  accepts = true
  drag({ kind: 'enter', id: 5 })
  assert.equal(flow.status().dragging, true)
  release()
  assert.equal(flow.status().dragging, false)
  assert.equal(dragListeners.size, 0)
  drag({ kind: 'drop', id: 5, paths: ['/tmp/after-unmount.txt'] })
  await settle()
  assert.equal(attachments.draft(sessionA).length, 1)
  flow.close()
})
