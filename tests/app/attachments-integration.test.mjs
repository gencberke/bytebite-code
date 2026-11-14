import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionController } from '../../apps/desktop/src/app/session-controller.ts'
import { MockWorld } from '../../apps/desktop/src/mock/mock-world.ts'
import { createMockSessionSource } from '../../apps/desktop/src/mock/session-source.ts'

const platform = {
  chooseWorkspace: async () => {
    throw new Error('Unexpected platform operation')
  },
  quit: async () => {
    throw new Error('Unexpected platform operation')
  }
}
const file = (name, text = name) => ({ name, type: 'text/plain', size: 10, sample: { text } })

async function fixture(wrapSource = (source) => source) {
  const world = new MockWorld(81, 'ready', 'm1')
  const source = wrapSource(createMockSessionSource(world))
  const controller = new SessionController(source, platform)
  await setImmediate()
  return {
    world,
    controller,
    close: () => {
      controller.close()
      world.close()
    }
  }
}

async function stop(world, controller) {
  await controller.stop()
  world.clock.advance(500)
}

test('attachment-only first and follow-up messages retain their exact saved items through stop and restart', async () => {
  const { world, controller, close } = await fixture()
  try {
    const [image] = controller.intakeAttachments('select', [
      { name: 'photo.png', type: 'image/png', size: 27, sample: { imageDataUrl: 'data:image/png;base64,c2FtcGxl' } }
    ])
    assert.match(controller.attachmentBlockReason, /finish preparing/i)
    await controller.send()
    assert.equal(world.snapshot().sessions.length, 1)
    assert.equal(controller.draftAttachments[0].id, image)
    world.clock.advance(500)
    await controller.send()
    await setImmediate()
    const id = controller.read().selected
    const first = controller.read().detail.session
    const firstTurn = first.turns[0]
    const firstMessage = first.items.find((item) => item.turnId === firstTurn.id && item.kind === 'userMessage')
    assert.equal(first.title, 'New Session')
    assert.equal(firstMessage.text, '')
    assert.equal(controller.draftAttachments.length, 0)
    const firstSaved = controller.savedAttachments({ sessionId: id, turnId: firstTurn.id, messageId: firstMessage.id })
    assert.equal(firstSaved[0].draftAttachmentId, image)
    assert.equal(firstSaved[0].preview.imageDataUrl, 'data:image/png;base64,c2FtcGxl')
    assert.deepEqual(controller.savedAttachments({ sessionId: id, turnId: firstTurn.id, messageId: 'other' }), [])
    world.clock.advance(1200)
    assert.equal(world.sessions.get(id).title, 'New Session')
    await stop(world, controller)
    world.simulateRestart()
    assert.deepEqual(
      controller.savedAttachments({ sessionId: id, turnId: firstTurn.id, messageId: firstMessage.id }),
      firstSaved
    )

    const [document] = controller.intakeAttachments('paste', [file('notes.md', 'saved sample')])
    world.clock.advance(500)
    controller.setDraft('Follow up')
    await controller.send()
    const second = controller.read().detail.session
    const secondTurn = second.turns.at(-1)
    const secondMessage = second.items.find((item) => item.turnId === secondTurn.id && item.kind === 'userMessage')
    assert.equal(secondMessage.text, 'Follow up')
    const secondSaved = controller.savedAttachments({
      sessionId: id,
      turnId: secondTurn.id,
      messageId: secondMessage.id
    })
    assert.deepEqual(
      secondSaved.map((item) => [item.draftAttachmentId, item.name, item.preview.text]),
      [[document, 'notes.md', 'saved sample']]
    )
    assert.deepEqual(
      controller.savedAttachments({ sessionId: id, turnId: firstTurn.id, messageId: firstMessage.id }),
      firstSaved
    )
  } finally {
    close()
  }
})

test('preparation failure and rejected send retain text and all attachments until retry succeeds', async () => {
  const { world, controller, close } = await fixture()
  try {
    const [ready, bad] = controller.intakeAttachments('drop', [
      file('ready.txt'),
      { ...file('bad.txt'), profile: 'unreadable' }
    ])
    controller.setDraft('Keep this text')
    world.clock.advance(500)
    await controller.send()
    assert.match(controller.read().error, /retry or remove/i)
    assert.deepEqual(
      controller.draftAttachments.map((item) => item.id),
      [ready, bad]
    )
    assert.equal(controller.read().drafts[''], 'Keep this text')
    world.attachments.setAttachmentProfile(controller.attachmentTarget, bad, 'ready')
    controller.retryAttachment(bad)
    world.clock.advance(500)
    world.profile = 'unavailable'
    await controller.send()
    assert.match(controller.read().error, /unavailable/i)
    assert.equal(controller.read().drafts[''], 'Keep this text')
    assert.deepEqual(
      controller.draftAttachments.map((item) => item.id),
      [ready, bad]
    )
    assert.deepEqual(controller.read().attachments.saved, [])
    world.profile = 'ready'
    await controller.send()
    await setImmediate()
    assert.equal(controller.read().drafts[''], '')
    assert.equal(controller.read().attachments.saved.length, 2)
  } finally {
    close()
  }
})

test('a delayed send captures only its original attachments and preserves newer edits', async () => {
  let release
  const gate = new Promise((resolve) => {
    release = resolve
  })
  const { world, controller, close } = await fixture((source) => ({
    ...source,
    async submitWithAttachments(command, snapshotId, draft) {
      await gate
      return source.submitWithAttachments(command, snapshotId, draft)
    }
  }))
  try {
    const [first, retried] = controller.intakeAttachments('select', [file('first.txt'), file('retried.txt')])
    world.clock.advance(500)
    controller.setDraft('Captured text')
    const sending = controller.send()
    controller.retryAttachment(retried)
    const [later] = controller.intakeAttachments('paste', [file('later.txt')])
    controller.setDraft('Newer text')
    release()
    await sending
    await setImmediate()
    const session = controller.read().detail.session
    const turn = session.turns[0]
    const item = session.items.find((entry) => entry.turnId === turn.id && entry.kind === 'userMessage')
    assert.equal(item.text, 'Captured text')
    assert.deepEqual(
      controller
        .savedAttachments({ sessionId: session.id, turnId: turn.id, messageId: item.id })
        .map((entry) => entry.draftAttachmentId),
      [first, retried]
    )
    assert.equal(controller.read().drafts[''], 'Newer text')
    assert.deepEqual(
      world.attachments.draft({ kind: 'draft', id: 'new' }).map((entry) => entry.id),
      [retried, later]
    )
  } finally {
    close()
  }
})

test('queue and steering with attachments explain the limitation and preserve the draft', async () => {
  const { world, controller, close } = await fixture()
  try {
    controller.setDraft('Start work')
    await controller.send()
    await setImmediate()
    const id = controller.read().selected
    const [attachment] = controller.intakeAttachments('select', [file('queued.txt')])
    world.clock.advance(500)
    controller.setDraft('Keep for later')
    assert.match(controller.attachmentQueueReason, /cannot be queued or sent as steering/i)
    await controller.send('queue')
    assert.equal(controller.read().error, controller.attachmentQueueReason)
    await controller.send('steer')
    assert.equal(controller.read().error, controller.attachmentQueueReason)
    assert.equal(controller.read().drafts[id], 'Keep for later')
    assert.equal(controller.draftAttachments[0].id, attachment)
    assert.equal(controller.read().workControl.sessions[id].queue.length, 0)
    controller.removeAttachment(attachment)
    assert.equal(controller.attachmentQueueReason, undefined)
    await controller.send('queue')
    assert.equal(controller.read().workControl.sessions[id].queue[0].text, 'Keep for later')
  } finally {
    close()
  }
})

test('drafts follow project and Session identity; deletion removes only that Session attachments', async () => {
  const { world, controller, close } = await fixture()
  try {
    const [general] = controller.intakeAttachments('select', [file('general.txt')])
    const project = controller.read().snapshot.projects.find((entry) => entry.id === 'ledger')
    await controller.openDraft(project)
    assert.deepEqual(controller.draftAttachments, [])
    const [projectFile] = controller.intakeAttachments('paste', [file('project.txt')])
    await controller.openDraft()
    assert.equal(controller.draftAttachments[0].id, general)
    await controller.openDraft(project)
    assert.equal(controller.draftAttachments[0].id, projectFile)
    world.clock.advance(500)
    await controller.send()
    await setImmediate()
    const id = controller.read().selected
    const session = controller.read().detail.session
    const turn = session.turns[0]
    const item = session.items.find((entry) => entry.turnId === turn.id && entry.kind === 'userMessage')
    const destination = { sessionId: id, turnId: turn.id, messageId: item.id }
    assert.equal(controller.savedAttachments(destination).length, 1)
    const [pending] = controller.intakeAttachments('drop', [file('pending.txt')])
    controller.setDraft('Session text draft')
    await stop(world, controller)
    assert.equal(
      await controller.action({ kind: 'deleteSession', commandId: controller.commandId(), sessionId: id }),
      true
    )
    world.clock.advance(500)
    assert.deepEqual(controller.savedAttachments(destination), [])
    assert.deepEqual(world.attachments.draft({ kind: 'session', id }), [])
    assert.equal(controller.read().drafts[id], undefined)
    assert.equal(
      controller.read().attachments.saved.some((entry) => entry.draftAttachmentId === pending),
      false
    )
    await controller.openDraft()
    assert.equal(controller.draftAttachments[0].id, general)
  } finally {
    close()
  }
})

test('editor simulation uses committed settings only and preserves file target across failure and retry', async () => {
  const { world, controller, close } = await fixture()
  try {
    const relative = { path: 'src/app.ts', line: 42, column: 3 }
    const target = { path: '/mock/ledger-api/src/app.ts', line: 42, column: 3 }
    controller.openEditor(relative)
    assert.equal(controller.read().attachments.editor.attempt.status, 'error')
    assert.match(controller.read().attachments.editor.attempt.error, /open a session/i)
    world.clock.advance(500)
    assert.equal(controller.read().attachments.editor.attempt.status, 'error')
    await controller.select(controller.read().snapshot.sessions[0].id)
    world.settings.update({ editor: 'vscode' })
    controller.openEditor(relative)
    assert.equal(controller.read().attachments.editor.attempt.editor, 'system')
    assert.deepEqual(controller.read().attachments.editor.attempt.target, target)
    world.clock.advance(300)
    world.attachments.setEditorProfile('unavailable')
    controller.openEditor(target)
    world.clock.advance(500)
    assert.equal(controller.read().attachments.editor.attempt.editor, 'vscode')
    assert.equal(controller.read().attachments.editor.attempt.status, 'error')
    assert.deepEqual(controller.read().attachments.editor.attempt.target, target)
    world.settings.setProfile('save-failure')
    world.settings.update({ editor: 'cursor' })
    world.clock.advance(300)
    assert.equal(world.settings.read().status, 'error')
    world.attachments.setEditorProfile('ready')
    controller.retryEditor()
    world.clock.advance(500)
    assert.equal(controller.read().attachments.editor.attempt.status, 'success')
    assert.equal(controller.read().attachments.editor.attempt.editor, 'vscode')
    assert.deepEqual(controller.read().attachments.editor.attempt.target, target)
    world.settings.setProfile('ready')
    world.settings.retry()
    world.clock.advance(300)
    controller.openEditor(target)
    assert.equal(controller.read().attachments.editor.attempt.editor, 'cursor')
    assert.deepEqual(controller.read().attachments.editor.attempt.target, target)
    controller.openEditor({ path: '', line: 2 })
    assert.equal(controller.read().attachments.editor.attempt.status, 'error')
    assert.match(controller.read().attachments.editor.attempt.error, /invalid/i)
    world.clock.advance(500)
    assert.equal(controller.read().attachments.editor.attempt.status, 'error')
    controller.openEditor(target)
    world.close()
    const state = structuredClone(controller.read().attachments)
    world.clock.advance(500)
    assert.deepEqual(controller.read().attachments, state)
  } finally {
    close()
  }
})

test('metadata-only drop and paste use supplied mock samples while preserving original metadata', async () => {
  const { world, controller, close } = await fixture()
  try {
    const choices = controller.source.attachments.selectionChoices
    assert.equal(
      controller.source.attachments.selectionNotice,
      'Mock files. Choose a sample without opening your workspace.'
    )
    assert.ok(choices.some((item) => item.name === 'sidebar.png'))
    choices[0].name = 'mutated externally'
    assert.equal(controller.source.attachments.selectionChoices[0].name, 'sidebar.png')
    controller.intakeAttachments('drop', [
      { name: 'diagram.jpeg', type: 'image/jpeg', size: 123 },
      { name: 'report.pdf', type: 'application/pdf', size: 456 }
    ])
    controller.intakeAttachments('paste', [{ name: 'pasted.txt', type: 'text/plain', size: 5 }])
    world.clock.advance(500)
    const [image, pdf, text] = controller.draftAttachments
    assert.deepEqual([image.name, image.type, image.size], ['diagram.jpeg', 'image/jpeg', 123])
    assert.equal(image.preview.imageDataUrl, controller.source.attachments.selectionChoices[0].sample.imageDataUrl)
    assert.deepEqual([pdf.name, pdf.type, pdf.size], ['report.pdf', 'application/pdf', 456])
    assert.match(pdf.preview.text, /simulated extracted/i)
    assert.deepEqual([text.name, text.type, text.size], ['pasted.txt', 'text/plain', 5])
    assert.match(text.preview.text, /project notes/i)
  } finally {
    close()
  }
})

test('sources without mock attachment capability retain their ordinary text send path', async () => {
  const world = new MockWorld(82, 'ready', 'pilot')
  const source = createMockSessionSource(world)
  const controller = new SessionController(source, platform)
  try {
    await setImmediate()
    assert.equal(source.attachments, undefined)
    assert.equal(source.submitWithAttachments, undefined)
    assert.deepEqual(controller.intakeAttachments('select', [file('ignored.txt')]), [])
    controller.setDraft('Text-only message')
    await controller.send()
    await setImmediate()
    assert.equal(controller.read().detail.session.items[0].text, 'Text-only message')
  } finally {
    controller.close()
    world.close()
  }
})

test('deleting a Session fences a delayed attachment send and cannot restore its draft', async () => {
  let release
  const gate = new Promise((resolve) => {
    release = resolve
  })
  const { world, controller, close } = await fixture((source) => ({
    ...source,
    async submitWithAttachments(command, snapshotId, draft) {
      await gate
      return source.submitWithAttachments(command, snapshotId, draft)
    }
  }))
  try {
    const id = controller.read().snapshot.sessions[0].id
    await controller.select(id)
    controller.intakeAttachments('select', [file('pending.txt')])
    world.clock.advance(500)
    controller.setDraft('Must not be restored')
    const sending = controller.send()
    assert.equal(
      await controller.action({ kind: 'deleteSession', commandId: controller.commandId(), sessionId: id }),
      true
    )
    release()
    await sending
    assert.equal(world.sessions.has(id), false)
    assert.deepEqual(world.attachments.draft({ kind: 'session', id }), [])
    assert.equal(controller.read().drafts[id], undefined)
    assert.equal(
      controller.read().attachments.saved.some((item) => item.sessionId === id),
      false
    )
  } finally {
    close()
  }
})

test('a delayed first send cannot move captured attachments into a newly selected project', async () => {
  let release
  const gate = new Promise((resolve) => {
    release = resolve
  })
  const { world, controller, close } = await fixture((source) => ({
    ...source,
    async submitWithAttachments(command, snapshotId, draft) {
      await gate
      return source.submitWithAttachments(command, snapshotId, draft)
    }
  }))
  try {
    const project = controller.read().snapshot.projects.find((entry) => entry.id === 'ledger')
    await controller.openDraft(project)
    world.clock.advance(400)
    const [attachment] = controller.intakeAttachments('select', [file('project.txt')])
    world.clock.advance(500)
    controller.setDraft('Send to the ledger project')
    const sending = controller.send()
    await controller.openDraft()
    world.clock.advance(400)
    release()
    await sending
    assert.equal(world.snapshot().sessions.length, 1)
    assert.match(controller.read().error, /capture is unavailable/i)
    await controller.openDraft(project)
    assert.equal(controller.draftAttachments[0].id, attachment)
    assert.equal(controller.read().drafts[''], 'Send to the ledger project')
    assert.deepEqual(controller.read().attachments.saved, [])
  } finally {
    close()
  }
})

test('a captured draft cannot be sent to the wrong Session or reused for another message', async () => {
  const { world, controller, close } = await fixture()
  try {
    const id = controller.read().snapshot.sessions[0].id
    await controller.select(id)
    const [attachment] = controller.intakeAttachments('select', [file('bound.txt')])
    world.clock.advance(500)
    const capture = world.attachments.admit({ kind: 'session', id }).snapshot
    const wrong = await world.submitWithAttachments(
      { kind: 'startSession', commandId: world.id(), text: 'Wrong target' },
      capture.id
    )
    assert.equal(wrong.accepted, false)
    assert.equal(controller.draftAttachments[0].id, attachment)
    const accepted = await world.submitWithAttachments(
      { kind: 'sendMessage', commandId: world.id(), sessionId: id, text: 'Correct target' },
      capture.id
    )
    assert.equal(accepted.accepted, true)
    const duplicate = await world.submitWithAttachments(
      { kind: 'sendMessage', commandId: world.id(), sessionId: id, text: 'Must not repeat' },
      capture.id
    )
    assert.equal(duplicate.accepted, false)
    const item = world.sessions
      .get(id)
      .items.find((entry) => entry.turnId === accepted.turnId && entry.kind === 'userMessage')
    assert.equal(
      world.attachments.savedForMessage({ sessionId: id, turnId: accepted.turnId, messageId: item.id })[0]
        .draftAttachmentId,
      attachment
    )
  } finally {
    close()
  }
})

test('a picker bound to an earlier composer cannot attach to a new selection', async () => {
  const { controller, close } = await fixture()
  try {
    const target = controller.attachmentTarget
    await controller.select(controller.read().snapshot.sessions[0].id)
    assert.deepEqual(controller.intakeAttachments('select', [file('wrong-target.txt')], target), [])
    assert.deepEqual(controller.draftAttachments, [])
    assert.match(controller.read().error, /attachment target changed/i)
  } finally {
    close()
  }
})
