import assert from 'node:assert/strict'
import { dirname, join } from 'node:path'
import { readFile, realpath, rm, writeFile } from 'node:fs/promises'
import { until } from './codex-app.mjs'
import { inspect } from './durable-history.mjs'

export const imageBase64 =
  'iVBORw0KGgoAAAANSUhEUgAAAGAAAABACAIAAABqVuVZAAAAiUlEQVR4nO3QMQ2AQADAwLeEFFZmRkSgAEkYwgQOnpEOl1RAc2NZT00avx/EAwQIECBA4QABAgQIUDhAgAABAhQOECBAgACFG8+9axIgQIAAAQoHCBAgQIDCAQIECBCgcIAAAQIEKBygL6DtOjQJECBAgACFAwQIECBA4QABAgQIUDhAgAAB+rMXbPQzzpETn4EAAAAASUVORK5CYII='
const mime = 'image/png'
const imageName = 'reference.png'
const pastedName = 'pasted-text.txt'
const pastedText = 'GEN-23 captured plain-text paste\n'.repeat(3400)
const csvName = 'budget.csv'
const csvText = 'value,amount\nCoffee,3\n'
const queuedImage = 'queued.png'
const queuedText = 'Follow up with the queued image'
const discardedName = 'discard.txt'
const claudeFile = 'prepared.md'
const claudeText = 'Captured Markdown from a disposable fixture.'
const attachmentList = 'ul[aria-label="Attachments"]'
const savedList = '[data-slot="saved-attachments"]'
const message = (app) => app.browser.$('textarea[aria-label="Message"]')
const send = (app) => app.browser.$('button[aria-label="Send"]')
const inspectButton = (name) => `button[aria-label="Inspect ${name}"]`
const inspection = (app, selector, name) => app.browser.$(`${selector} ${inspectButton(name)}`)

const image = (name) => ({ name, type: mime, base64: imageBase64 })
export async function pastePhoto(app, name) {
  await browserFiles(app, 'paste', [image(name)])
  await inspection(app, attachmentList, name).waitForDisplayed()
  await until(async () => !(await app.browser.$('[data-slot="attachment-feedback"]').isExisting()), 'photo ready')
}

export const acpImage = { type: 'image', mimeType: mime, data: imageBase64 }

const plainFile = (name, text) => ({ name, type: 'text/plain', base64: Buffer.from(text).toString('base64') })

/** Browser-synthetic bytes enter through actual WebKit event handling and real host preparation. */
export function browserFiles(app, event, files) {
  return app.browser.execute(
    (kind, fixtures) => {
      const transfer = new DataTransfer()
      for (const { name, type, base64 } of fixtures) {
        const bytes = Uint8Array.from(atob(base64), (character) => character.charCodeAt(0))
        transfer.items.add(new File([bytes], name, { type }))
      }
      const target = document.querySelector('textarea[aria-label="Message"]')
      const options = { bubbles: true, cancelable: true }
      const event =
        kind === 'paste'
          ? new ClipboardEvent(kind, { ...options, clipboardData: transfer })
          : new DragEvent(kind, { ...options, dataTransfer: transfer })
      target.dispatchEvent(event)
      return event.defaultPrevented
    },
    event,
    files
  )
}

function browserPlainPaste(app, text) {
  return app.browser.execute((text) => {
    const transfer = new DataTransfer()
    transfer.setData('text/plain', text)
    const event = new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData: transfer })
    document.querySelector('textarea[aria-label="Message"]').dispatchEvent(event)
    return event.defaultPrevented
  }, text)
}

/** Delay one fixture's genuine IPC request. Never mint a grant, fake a response or alter arguments. */
async function holdPreparation(app, name) {
  const held = await app.browser.execute((file) => {
    const original = window.fetch
    const endpoint = window.__TAURI_INTERNALS__.convertFileSrc('prepare_message_attachment', 'ipc')
    let release
    const gate = new Promise((resolve) => {
      release = resolve
    })
    const state = { original, release, waiting: false }
    window.__attachmentAcceptance = state
    window.fetch = async function (...args) {
      let input
      try {
        input = JSON.parse(args[1]?.body ?? '{}').input
      } catch {
        /* not JSON IPC */
      }
      if (String(args[0]) === endpoint && input?.kind === 'bytes' && input.name === file) {
        state.waiting = true
        await gate
      }
      return original.apply(this, args)
    }
    return window.fetch !== original
  }, name)
  assert.equal(held, true)
  return () =>
    app.browser.execute(() => {
      const state = window.__attachmentAcceptance
      if (state) {
        window.fetch = state.original
        state.release()
        delete window.__attachmentAcceptance
      }
    })
}

async function inlineImage(app, selector, width, height) {
  const button = app.browser.$(selector)
  await button.waitForDisplayed()
  await until(
    () =>
      app.browser.execute(
        (selector, width, height) => {
          const img = document.querySelector(selector)?.querySelector('img')
          return img?.complete && img.naturalWidth === width && img.naturalHeight === height && img.width > 0
        },
        selector,
        width,
        height
      ),
    `uncropped inline image in ${selector}`
  )
  return button
}

export async function imagePreview(app, within, name) {
  const inspectButton = inspection(app, within, name)
  await inspectButton.waitForDisplayed()
  await inspectButton.click()
  const preview = app.browser.$(`img[alt="Preview of ${name}"]`)
  await preview.waitForDisplayed()
  await until(
    () =>
      app.browser.execute((name) => {
        const picture = [...document.images].find((picture) => picture.alt === `Preview of ${name}`)
        return picture?.complete && picture.naturalWidth === 96 && picture.naturalHeight === 64
      }, name),
    `decoded ${name} preview`
  )
}

export async function textPreview(app, within, name, text) {
  const inspectButton = inspection(app, within, name)
  await inspectButton.waitForDisplayed()
  await inspectButton.click()
  const preview = app.browser.$('[aria-label="Prepared attachment text"]')
  await preview.waitForDisplayed()
  assert.ok((await preview.getText()).includes(text), `${name} shows prepared text`)
}

export async function closePreview(app) {
  await app.browser.keys('Escape')
  await app.browser.$('[role="dialog"]').waitForExist({ reverse: true })
}

export async function codexInputs(app) {
  return (await app.records())
    .filter(({ direction, message }) => direction === 'out' && message.method === 'turn/start')
    .map(({ message }) => message.params.input)
}

export const codexImage = { type: 'image', url: `data:${mime};base64,${imageBase64}` }
export const codexText = (text) => ({ type: 'text', text, text_elements: [] })

export async function assertSavedAttachment(app, block, kind, name, contents) {
  assert.equal(block.type, 'text')
  const prefix = `[Attached ${kind} "${name}" is saved at: `
  assert.ok(block.text.startsWith(prefix) && block.text.endsWith(']'), `provider gets a saved path for ${name}`)
  const path = await realpath(block.text.slice(prefix.length, -1))
  assert.equal(dirname(path), await realpath(join(app.dataDir, 'attachments')))
  assert.deepEqual(await readFile(path), Buffer.from(contents))
}

const stored = (app, id) => inspect(app).history.sessions.find((session) => session.id === id)
const queued = (app, name) => app.browser.$(`[data-slot="queued-messages"] > ul > li:has(${inspectButton(name)})`)

async function enqueue(app, name, text) {
  await inspection(app, attachmentList, name).waitForDisplayed()
  await until(
    async () => !(await app.browser.$('[data-slot="attachment-feedback"]').isExisting()),
    `${name} prepared before queuing`
  )
  await message(app).setValue(text)
  await message(app).click()
  await app.browser.keys('Enter')
  const row = queued(app, name)
  await row.waitForDisplayed()
  assert.ok((await row.getText()).includes(text), `${name} is queued with its message text`)
}

export async function codexAttachments(app, capture) {
  await app.setup()
  await app.browser.$('button[aria-label="Attach file"]').waitForDisplayed()
  const source = join(app.output, imageName)
  await writeFile(source, Buffer.from(imageBase64, 'base64'))
  const sourceImage = { ...image(imageName), base64: (await readFile(source)).toString('base64') }
  await browserFiles(app, 'dragenter', [sourceImage])
  await app.browser.$('[data-slot="attachment-drop-overlay"]').waitForDisplayed()
  await capture('attachments-drop-overlay')
  await browserFiles(app, 'drop', [sourceImage])
  await app.browser.$('[data-slot="attachment-drop-overlay"]').waitForExist({ reverse: true })
  await imagePreview(app, attachmentList, imageName)
  await closePreview(app)

  const retained = 'Keep this draft while adding a spreadsheet.'
  await message(app).setValue(retained)
  await browserFiles(app, 'paste', [plainFile(csvName, csvText)])
  await textPreview(app, attachmentList, csvName, 'Coffee,3')
  await closePreview(app)
  assert.equal(await message(app).getValue(), retained)
  await capture('attachments-csv')
  await message(app).setValue('')

  const feedback = app.browser.$('[data-slot="attachment-feedback"]')
  const release = await holdPreparation(app, pastedName)
  try {
    assert.equal(await browserPlainPaste(app, pastedText), true, 'long plain-text paste is kept as an attachment')
    await until(() => app.browser.execute(() => window.__attachmentAcceptance.waiting), 'real preparation request held')
    await until(async () => (await feedback.getText()).includes(pastedName), 'pending attachment shown')
    assert.equal(await message(app).getValue(), '', 'long paste did not replace the empty composer text')
    await capture('attachments-preparing')
    assert.equal(await send(app).isEnabled(), true, 'Send can reserve the pending attachments')
    await send(app).click()
    assert.equal((await codexInputs(app)).length, 0, 'no provider input before preparation settles')
    assert.equal(await app.browser.$('[data-turn-status]').isExisting(), false)
  } finally {
    await release()
  }

  await app.partial()
  const id = (await app.identity()).session
  const [firstInput] = await codexInputs(app)
  assert.equal(firstInput.length, 4)
  await assertSavedAttachment(app, firstInput[0], 'image', imageName, Buffer.from(imageBase64, 'base64'))
  assert.deepEqual(firstInput[1], codexImage)
  await assertSavedAttachment(app, firstInput[2], 'file', csvName, csvText)
  await assertSavedAttachment(app, firstInput[3], 'file', pastedName, pastedText)
  await inlineImage(app, `${savedList} ${inspectButton(imageName)}`, 96, 64)
  const first = stored(app, id)
  assert.equal(first.turns.length, 1)

  await browserFiles(app, 'paste', [image(queuedImage)])
  await enqueue(app, queuedImage, queuedText)
  const firstQueue = stored(app, id).queue.entries[0]
  assert.deepEqual(
    firstQueue.attachments.map(({ name }) => name),
    [queuedImage]
  )
  await until(() => queued(app, queuedImage).$('button=Steer').isEnabled(), 'Codex can steer the queued image')
  await capture('attachments-queued')
  await browserFiles(app, 'paste', [plainFile(discardedName, 'This attachment must be removed.')])
  await enqueue(app, discardedName, 'Remove this queued attachment')
  assert.equal(stored(app, id).queue.entries.length, 2)
  const discard = queued(app, discardedName)
  assert.equal(await discard.$('button=Steer').isEnabled(), false, 'ordinary files stay queued')
  await discard.$('button[aria-label="Delete queued message"]').click()
  await discard.waitForExist({ reverse: true })
  assert.deepEqual(stored(app, id).queue.entries, [firstQueue])

  await app.browser.$('button[aria-label="Stop the agent"]').click()
  await app.gate('interrupt-terminal')
  await app.terminal('interrupted', { expand: false })
  await app.close()
  await rm(source)
  await app.open()
  await app.selectSession(id)
  assert.deepEqual(stored(app, id).queue.entries, [firstQueue])
  assert.equal(stored(app, id).queue.paused, true)
  assert.equal((await codexInputs(app)).length, 1, 'reopening a queued Session does not start work')
  await inlineImage(app, `${savedList} ${inspectButton(imageName)}`, 96, 64)
  await capture('attachments-sent')
  const details = '[role="dialog"][aria-label="Session details"]'
  const trigger = 'button[aria-label^="Session details"]'
  await app.browser.$(trigger).click()
  await inspection(app, details, csvName).waitForDisplayed()
  assert.equal(await inspection(app, details, queuedImage).isExisting(), false)
  await app.browser.$(`${details} ${inspectButton(imageName)} img`).waitForDisplayed()
  await capture('attachments-inspector')
  await textPreview(app, details, csvName, 'Coffee,3')
  await closePreview(app)
  await app.browser.$(trigger).click()
  await imagePreview(app, details, imageName)
  await closePreview(app)
  await imagePreview(app, savedList, imageName)
  await capture('attachments-saved-image')
  await closePreview(app)
  await textPreview(app, savedList, pastedName, 'GEN-23 captured plain-text paste')
  await closePreview(app)
  await imagePreview(app, '[data-slot="queued-messages"]', queuedImage)
  await closePreview(app)

  const icon = await readFile(new URL('../../apps/desktop/src/fixtures/assets/akinti-ClearDark.png', import.meta.url))
  await writeFile(join(app.workspace, 'app icon.png'), icon)
  await app.gate('image-reply')
  await app.gate('continue')
  await app.browser.$('button=Resume').click()
  await until(() => stored(app, id).turns[1]?.status === 'completed', 'queued attachments resume after restart')
  await inlineImage(app, `${savedList} ${inspectButton(queuedImage)}`, 96, 64)
  const reply = await inlineImage(app, '[aria-label="Open image: App icon"]', 256, 256)
  // Inspecting the earlier attachment can leave the reader above the new reply.
  // Jump after the image has taken its space, then check the whole tile is clear of the dock.
  const jump = app.browser.$('button=Jump to latest')
  if (await jump.isExisting()) await jump.click()
  await until(
    () =>
      app.browser.execute(() => {
        const image = document.querySelector('[data-slot="chat-image"]').getBoundingClientRect()
        const composer = document.querySelector('textarea[aria-label="Message"]').getBoundingClientRect()
        return (
          image.top >= 0 &&
          image.bottom < composer.top &&
          document
            .elementFromPoint(image.left + image.width / 2, image.bottom - 2)
            ?.closest('[data-slot="chat-image"]') != null
        )
      }),
    'whole reply image above composer'
  )
  await capture('attachments-reply')
  await reply.click()
  const expanded = app.browser.$('[role="dialog"] img[alt="App icon"]')
  await expanded.waitForDisplayed()
  assert.ok((await expanded.getSize()).width > (await reply.getSize()).width)
  await capture('attachments-expanded-reply')
  const fitted = await app.browser.execute(
    () => document.querySelector('[role="dialog"] img').getBoundingClientRect().width
  )
  await expanded.click()
  await until(
    () =>
      app.browser.execute(
        (width) => document.querySelector('[role="dialog"] img').getBoundingClientRect().width > width * 1.9,
        fitted
      ),
    'reply zooms around the click'
  )
  await capture('attachments-zoomed-reply')
  await checkImageCaption(app.browser, capture)
  await app.browser.keys('ArrowLeft')
  await app.browser.$(`[role="dialog"] img[alt="Preview of ${queuedImage}"]`).waitForDisplayed()
  await app.browser.keys('ArrowLeft')
  await app.browser.$(`[role="dialog"] img[alt="Preview of ${imageName}"]`).waitForDisplayed()
  await app.browser.keys('ArrowRight')
  await app.browser.$(`[role="dialog"] img[alt="Preview of ${queuedImage}"]`).waitForDisplayed()
  await app.browser.keys('ArrowRight')
  await app.browser.$('[role="dialog"] img[alt="App icon"]').waitForDisplayed()
  assert.equal(
    await app.browser.execute(() => document.querySelector('[role="dialog"] img').getBoundingClientRect().width),
    fitted
  )
  await app.browser.keys('ArrowRight')
  await app.browser.$(`[role="dialog"] img[alt="Preview of ${imageName}"]`).waitForDisplayed()
  await closePreview(app)
  await until(() => reply.isFocused(), 'focus returns to the reply image')
  await expandReplyFile(app.browser, capture)
  const inputs = await codexInputs(app)
  assert.equal(inputs.length, 2)
  const followUp = inputs[1]
  assert.equal(followUp.length, 3)
  assert.deepEqual(followUp[0], codexText(queuedText))
  await assertSavedAttachment(app, followUp[1], 'image', queuedImage, Buffer.from(imageBase64, 'base64'))
  assert.deepEqual(followUp[2], codexImage)
  assert.deepEqual(stored(app, id).queue.entries, [])
  await sendLargeImageBatch(app, id)
  app.result.attachmentInput = 'WebKit synthetic DragEvent and ClipboardEvent; real renderer, IPC and external peer'
  app.result.assertions.push(
    'Codex receives a native image and saved paths with exact bytes for the image, CSV and long paste. Send waits for preparation. A retained queue image survives Stop and Quit and dispatches once. Saved previews decode after reopening without the fixture original.'
  )
}

// Generate one opaque, poorly compressible PNG inside WebKit. Four copies
// exceed the frame before delivery optimization, without a large fixture.
async function sendLargeImageBatch(app, id) {
  const size = await app.browser.execute(() => {
    const canvas = document.createElement('canvas')
    canvas.width = 900
    canvas.height = 600
    const ctx = canvas.getContext('2d')
    const pixels = ctx.createImageData(canvas.width, canvas.height)
    let seed = 42
    for (let i = 0; i < pixels.data.length; i++) {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0
      pixels.data[i] = i % 4 === 3 ? 255 : seed >>> 24
    }
    ctx.putImageData(pixels, 0, 0)
    const bytes = Uint8Array.from(atob(canvas.toDataURL().split(',')[1]), (character) => character.charCodeAt(0))
    const transfer = new DataTransfer()
    for (let n = 1; n <= 4; n++) transfer.items.add(new File([bytes], 'batch-' + n + '.png', { type: 'image/png' }))
    document
      .querySelector('textarea[aria-label="Message"]')
      .dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }))
    return bytes.length
  })
  assert.ok(size * 4 > 6 * 1024 * 1024)
  await inspection(app, attachmentList, 'batch-4.png').waitForDisplayed()
  await send(app).click()
  await until(() => stored(app, id).turns[2]?.status === 'completed', 'oversized image batch delivered')
  const inputs = await codexInputs(app)
  assert.equal(inputs.length, 3)
  const images = inputs[2].filter((block) => block.type === 'image')
  assert.equal(images.length, 4)
  assert.ok(images.some(({ url }) => url.startsWith('data:image/jpeg;base64,')))
  assert.ok(Buffer.byteLength(JSON.stringify(inputs[2])) < 8 * 1024 * 1024)
}

// A pointer can reveal the file information without shifting a zoomed image.
async function checkImageCaption(browser, capture) {
  const caption = () =>
    browser.execute(() => {
      const dialog = document.querySelector('[role="dialog"]')
      const header = dialog.querySelector('[data-slot="dialog-header"]')
      const image = dialog.querySelector('img').getBoundingClientRect()
      return {
        opacity: Number(getComputedStyle(header).opacity),
        text: header.textContent,
        position: [image.x, image.y, image.width, image.height]
      }
    })
  if (!(await browser.execute(() => matchMedia('(hover: hover)').matches))) return
  await until(async () => (await caption()).opacity === 0, 'unobstructed image at rest')
  const { position } = await caption()
  await browser.execute(() => {
    document
      .querySelector('[role="dialog"] img')
      .dispatchEvent(new PointerEvent('pointermove', { bubbles: true, pointerType: 'mouse', clientY: innerHeight / 2 }))
  })
  await until(async () => (await caption()).opacity === 1, 'image information appears on motion')
  const visible = await caption()
  assert.match(visible.text, /app icon.png · 256 × 256/)
  assert.deepEqual(visible.position, position)
  await capture('attachments-reply-info')
  await until(async () => (await caption()).opacity === 0, 'image information fades when idle')
  // The embedded driver dispatches key events without the browser's default Tab traversal.
  await browser.keys('Tab')
  await until(async () => (await caption()).opacity === 1, 'Tab reveals image information')
}

// Open the same verified picture through Files, independently of the conversation gallery.
async function expandReplyFile(browser, capture) {
  await browser.$('button[aria-label="Show side panel"]').click()
  await browser.$('[data-slot="panel-open-page"]').$('button*=Files').click()
  await browser.$('[role="treeitem"][title="app icon.png"]').click()
  const image = browser.$('[data-slot="file-viewer"]')
  const picture = image.$('button[aria-label="Open image: app icon.png"]')
  await picture.click()
  const expanded = browser.$('[role="dialog"] img[alt="app icon.png"]')
  await expanded.waitForDisplayed()
  await capture('workspace-files-expanded-image')
  const width = () => browser.execute(() => document.querySelector('[role="dialog"] img').getBoundingClientRect().width)
  const fitted = await width()
  await expanded.click()
  await until(async () => (await width()) > fitted * 1.9, 'expanded file zooms')
  await expanded.click()
  await until(async () => (await width()) === fitted, 'file returns to fit')
  await browser.keys('Escape')
  await until(() => picture.isFocused(), 'focus returns to the file image')
}

export async function claudeAttachments(app) {
  await app.setup()
  await browserFiles(app, 'paste', [image(imageName)])
  await imagePreview(app, attachmentList, imageName)
  await closePreview(app)
  await browserFiles(app, 'drop', [plainFile(claudeFile, claudeText)])
  await textPreview(app, attachmentList, claudeFile, claudeText)
  await closePreview(app)
  assert.equal(await message(app).getValue(), '')
  await send(app).click()
  await app.terminal('completed')
  const user = (await app.records()).filter(({ direction, message }) => direction === 'out' && message.type === 'user')
  assert.equal(user.length, 1)
  const blocks = user[0].message.message.content
  assert.equal(blocks.length, 3)
  await assertSavedAttachment(app, blocks[0], 'image', imageName, Buffer.from(imageBase64, 'base64'))
  assert.deepEqual(blocks[1], { type: 'image', source: { type: 'base64', media_type: mime, data: imageBase64 } })
  await assertSavedAttachment(app, blocks[2], 'file', claudeFile, claudeText)
  await inlineImage(app, `${savedList} ${inspectButton(imageName)}`, 96, 64)
  await textPreview(app, savedList, claudeFile, claudeText)
  await closePreview(app)
  app.result.attachmentInput = 'WebKit synthetic ClipboardEvent and DragEvent; real renderer, IPC and external peer'
  app.result.assertions.push('Claude receives a native base64 image and saved paths with exact bytes for both files.')
}
