import assert from 'node:assert/strict'
import { randomUUID } from 'node:crypto'
import { readFile, realpath, rename, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'
import {
  assertSavedAttachment,
  closePreview,
  codexImage,
  codexInputs,
  imageBase64,
  imagePreview,
  textPreview
} from './attachments.mjs'

const message = (app) => app.browser.$('textarea[aria-label="Message"]')

/** The operator supplies native input. Only the actual picker/drop path can acquire the file grants. */
async function nativeInput(app, action, file, activate, verify, observed) {
  const requestPath = process.env.BYTEBITE_CODE_PICKER_REQUEST
  const responsePath = process.env.BYTEBITE_CODE_PICKER_RESPONSE
  const bundlePath = process.env.BYTEBITE_CODE_PICKER_BUNDLE
  if (!requestPath || !responsePath || !bundlePath) throw new Error('Manual attachment input staging paths are missing')
  const request = { requestId: randomUUID(), case: app.id, action, file, bundlePath, status: 'pending' }
  const temporary = `${requestPath}.${request.requestId}.tmp`
  await writeFile(temporary, JSON.stringify(request, null, 2))
  await rename(temporary, requestPath)
  const evidence = join(app.output, `${action}.json`)
  await writeFile(evidence, JSON.stringify({ request }, null, 2))
  await activate?.()
  const response = await until(
    async () => {
      if (await observed?.()) return { requestId: request.requestId, status: 'observed' }
      try {
        const value = JSON.parse(await readFile(responsePath, 'utf8'))
        return value.requestId === request.requestId && value.status === 'applied'
          ? { requestId: value.requestId, status: value.status }
          : undefined
      } catch (error) {
        if (error.code === 'ENOENT' || error instanceof SyntaxError) return undefined
        throw error
      }
    },
    `${action} through native input (${request.requestId})`,
    180000
  )
  await writeFile(evidence, JSON.stringify({ request, response, rendererVerified: false }, null, 2))
  const verification = await verify()
  await writeFile(evidence, JSON.stringify({ request, response, rendererVerified: true, ...verification }, null, 2))
}

/** Passive listener for the same host event the actual composer uses. Store only the fixture match. */
async function observeScratchDrop(app, path) {
  await app.browser.execute(async (expected) => {
    const event = 'message-attachment-drop'
    const tauri = window.__TAURI_INTERNALS__
    const state = { observed: false }
    const handler = tauri.transformCallback(({ payload }) => {
      if (payload.kind === 'drop' && payload.paths.includes(expected)) state.observed = true
    })
    let eventId
    try {
      eventId = await tauri.invoke('plugin:event|listen', { event, handler, target: { kind: 'Any' } })
    } catch (error) {
      tauri.unregisterCallback(handler)
      throw error
    }
    state.stop = async () => {
      try {
        window.__TAURI_EVENT_PLUGIN_INTERNALS__.unregisterListener(event, eventId)
        await tauri.invoke('plugin:event|unlisten', { event, eventId })
      } finally {
        tauri.unregisterCallback(handler)
      }
    }
    window.__nativeAttachmentDrop = state
  }, path)
  return () =>
    app.browser.execute(async () => {
      const state = window.__nativeAttachmentDrop
      delete window.__nativeAttachmentDrop
      await state?.stop()
    })
}

async function observeScratchPaste(app, text) {
  await message(app).click()
  await app.browser.execute((expected) => {
    const target = document.querySelector('textarea[aria-label="Message"]')
    const state = { observed: false, stop: () => target.removeEventListener('paste', observe, true) }
    function observe(event) {
      const data = event.clipboardData
      // Keep accidental paste data out of the disposable Session and its artifacts.
      // The exact scratch input proceeds through the original renderer event unmodified.
      if (!event.isTrusted || !data || data.files.length || data.getData('text/plain') !== expected) {
        event.preventDefault()
        event.stopImmediatePropagation()
        return
      }
      state.observed = true
    }
    target.addEventListener('paste', observe, true)
    window.__nativeAttachmentPaste = state
  }, text)
  return () =>
    app.browser.execute(() => {
      window.__nativeAttachmentPaste?.stop()
      delete window.__nativeAttachmentPaste
    })
}

export async function nativeAttachmentInput(app, kind) {
  const pick = kind === 'all' || kind === 'pick'
  const drop = kind === 'all' || kind === 'drop'
  const paste = kind === 'all' || kind === 'paste'
  // A covered WebKit window can stop producing animation frames during operator input.
  // Best-effort screenshots leave the independent renderer, peer, and history checks in charge.
  const capture = (name) =>
    app.capture(name).catch((error) => {
      app.result.captureErrors ??= []
      app.result.captureErrors.push({ name, error: String(error) })
    })
  await app.setup()
  const output = await realpath(app.output)
  const pictureName = 'native-picked.png'
  const textName = 'native-dropped.txt'
  const text = 'Text carried by a real Finder file drop.'
  const pasteName = 'pasted-text.txt'
  const pasteSample = 'GEN-23 scratch text for a native macOS paste.'
  const pasteText = Array(2500).fill(pasteSample).join(' ')
  const picture = join(output, pictureName)
  const dropped = join(output, textName)
  const pasteFile = join(output, 'native-paste-source.txt')
  const draft = 'ul[aria-label="Attachments"]'
  const saved = '[data-slot="saved-attachments"]'

  if (pick) {
    await writeFile(picture, Buffer.from(imageBase64, 'base64'))
    await nativeInput(
      app,
      'pick-attachment',
      picture,
      () => app.browser.$('button[aria-label="Attach file"]').click(),
      async () => {
        await app.browser.$(draft).$(`button[aria-label="Inspect ${pictureName}"]`).waitForDisplayed()
        await imagePreview(app, draft, pictureName)
        await capture('attachments-native-picked')
        await closePreview(app)
      }
    )
  }
  if (drop) {
    await writeFile(dropped, text)
    const stopObserving = await observeScratchDrop(app, dropped)
    try {
      const hostDrop = () => app.browser.execute(() => window.__nativeAttachmentDrop?.observed === true)
      await nativeInput(
        app,
        'drop-attachment',
        dropped,
        undefined,
        async () => {
          await textPreview(app, draft, textName, text)
          const preview = await app.browser.$('[role="dialog"]').getText()
          app.result.nativeDrop = {
            hostEvent: await hostDrop(),
            previewOrigin: /Dropped file/.test(preview) ? 'drop' : /Pasted file/.test(preview) ? 'paste' : 'unknown'
          }
          assert.deepEqual(app.result.nativeDrop, { hostEvent: true, previewOrigin: 'drop' })
          await capture('attachments-native-dropped')
          await closePreview(app)
          return { nativeDrop: app.result.nativeDrop }
        },
        hostDrop
      )
    } finally {
      await stopObserving()
    }
  }

  if (paste) {
    await writeFile(pasteFile, pasteText)
    const stopObserving = await observeScratchPaste(app, pasteText)
    try {
      await nativeInput(app, 'paste-attachment', pasteFile, undefined, async () => {
        await until(
          () => app.browser.execute(() => window.__nativeAttachmentPaste?.observed === true),
          'a trusted macOS paste of the exact scratch text reaches the composer'
        )
        assert.equal(await message(app).getValue(), '', 'long pasted text stays out of the message body')
        await textPreview(app, draft, pasteName, pasteSample)
        await capture('attachments-native-pasted')
        await closePreview(app)
        return { trustedPaste: true }
      })
    } finally {
      await stopObserving()
    }
  }

  await app.gate('continue')
  assert.equal(await message(app).getValue(), '')
  await app.browser.$('button[aria-label="Send"]').click()
  await app.terminal('completed', { expand: false })
  const session = (await app.identity()).session
  const inputs = await codexInputs(app)
  assert.equal(inputs.length, 1)
  const blocks = inputs[0].slice()
  if (pick) {
    await assertSavedAttachment(app, blocks.shift(), 'image', pictureName, Buffer.from(imageBase64, 'base64'))
    assert.deepEqual(blocks.shift(), codexImage)
  }
  if (drop) await assertSavedAttachment(app, blocks.shift(), 'file', textName, text)
  if (paste) await assertSavedAttachment(app, blocks.shift(), 'file', pasteName, pasteText)
  assert.deepEqual(blocks, [])
  await app.close()
  if (pick) await rm(picture)
  if (drop) await rm(dropped)
  if (paste) await rm(pasteFile)
  await app.open()
  await app.selectSession(session)
  if (pick) {
    await imagePreview(app, saved, pictureName)
    await capture('attachments-native-saved-image')
    await closePreview(app)
  }
  if (drop) {
    await textPreview(app, saved, textName, text)
    await capture('attachments-native-saved-drop')
    await closePreview(app)
  }
  if (paste) {
    await textPreview(app, saved, pasteName, pasteSample)
    await capture('attachments-native-saved-paste')
    await closePreview(app)
  }
  assert.equal((await codexInputs(app)).length, 1, 'reading history does not send a provider message')
  app.result.attachmentInput = {
    pick: 'macOS file chooser',
    paste: 'Trusted macOS system clipboard paste',
    drop: 'Native Finder file drop',
    all: 'macOS file chooser, Finder drop, and trusted system clipboard paste'
  }[kind]
  app.result.assertions.push(
    {
      pick: 'The macOS picker attached and sent the exact image once. Its saved preview reopened after the scratch source was removed.',
      paste:
        'Trusted native paste sent the exact scratch text once. Its saved preview reopened after the scratch source was removed.',
      drop: 'Finder drop used the host event with the real filename, sent the exact named payload once and reopened the preview from history after the scratch source was removed.',
      all: 'Native pick, drop, and paste prepared and sent exact payloads once. All three previews reopened after the scratch sources were removed.'
    }[kind]
  )
}
