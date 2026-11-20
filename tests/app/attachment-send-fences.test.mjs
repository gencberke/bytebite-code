import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ScriptedEngine, openRealController, settle } from './scripted-engine-connection.ts'

// A delayed attached send cannot land in, or restore state for, a target that
// changed meanwhile: the real controller, composer, attachment intake and source
// over a scripted engine.

const textFile = (/** @type {string} */ name) => new File([name], name, { type: 'text/plain' })
const messages = (/** @type {ScriptedEngine} */ engine) =>
  engine.dispatched.filter((command) => command.kind === 'submitAttachedMessage' || command.kind === 'startSession')

test('deleting a Session fences a delayed attachment send and cannot restore its draft', async () => {
  const engine = new ScriptedEngine()
  engine.addSession('s1')
  engine.addSession('s2')
  const f = await openRealController(engine)
  const target = { kind: /** @type {const} */ ('session'), id: 's1' }
  // The host accepted the message; its receipt is still on the way.
  const receipt = engine.hold((call) => call.name === 'dispatch' && call.args.command.kind === 'submitAttachedMessage')
  try {
    await f.controller.select('s1')
    await settle()
    f.controller.composer.files('paste', [textFile('pending.txt')])
    await settle()
    f.controller.setDraft('Must not be restored')
    const sending = f.controller.send()
    await settle()
    assert.equal(messages(engine).length, 1)
    assert.equal(
      await f.controller.action({ kind: 'deleteSession', commandId: f.controller.commandId(), sessionId: 's1' }),
      true
    )
    receipt.release()
    await sending
    assert.equal(
      f.controller.read().snapshot.sessions.some((session) => session.id === 's1'),
      false
    )
    assert.deepEqual(f.source.attachments.draft(target), [])
    assert.equal(f.controller.composer.readDraft(target), undefined)
    assert.deepEqual(f.controller.composer.status(target), {}, 'the deleted Session keeps no composer state')
  } finally {
    receipt.release()
    f.close()
  }
})

test('a delayed first send cannot move captured attachments into a newly selected draft', async () => {
  const engine = new ScriptedEngine({
    projects: [{ id: 'ledger', name: 'Ledger', root: '/ledger', pinned: false, position: 0 }]
  })
  const f = await openRealController(engine)
  const projectDraft = { kind: /** @type {const} */ ('draft'), id: 'project:ledger' }
  let preparing
  try {
    const project = f.controller.read().snapshot.projects[0]
    await f.controller.openDraft(project)
    assert.equal(f.controller.block, undefined)
    preparing = engine.hold('prepare_message_attachment')
    f.controller.composer.files('paste', [textFile('project.txt')])
    const [attachment] = f.controller.draftAttachments.map((item) => item.id)
    assert.ok(attachment)
    f.controller.setDraft('Send to the ledger project')
    const sending = f.controller.send()
    await settle()
    await f.controller.openDraft()
    preparing.release()
    await sending
    assert.deepEqual(messages(engine), [], 'nothing was sent from the changed draft')
    // The refusal belongs to the project draft that sent, not to the draft in view.
    assert.equal(f.controller.composerStatus.error, undefined)
    await f.controller.openDraft(project)
    assert.match(f.controller.composerStatus.error, /draft changed/i)
    assert.equal(f.controller.draftAttachments[0]?.id, attachment)
    assert.equal(f.controller.draftAttachments[0]?.status, 'ready')
    assert.equal(f.controller.composer.readDraft(projectDraft), 'Send to the ledger project')
  } finally {
    preparing?.release()
    f.close()
  }
})
