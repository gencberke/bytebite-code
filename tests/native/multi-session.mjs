import assert from 'node:assert/strict'
import { until } from './codex-app.mjs'
import { ready } from './paged-history.mjs'

const row = (id) => `[data-session-row-id="${id}"] [role="button"]`
const tab = (id) => `[data-tab-id="${id}"]`
const pane = (id) => `[data-session-pane]:has([data-session-id="${id}"])`
const field = 'textarea[aria-label="Message"]'
const draft = (id) => `${pane(id)} ${field}`
const starts = async (app) =>
  (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/start')

async function createSession(app, prompt, count) {
  if (count > 1) await app.newSession()
  await app.send(prompt)
  await until(
    async () => (await app.state()) === 'completed' && (await starts(app)).length === count,
    `scripted Turn ${count} completed`,
    45000
  )
  return (await app.identity()).session
}

// WebDriver omits pointerdown in the embedded app. Use DOM pointer events at measured
// coordinates, pausing between move and release so the live target can be inspected.
export async function drag(app, from, to, x, y, preview, cancel = false) {
  const { browser } = app
  const point = await browser.execute(
    (from, to, x, y) => {
      const source = document.querySelector(from)
      const start = source.getBoundingClientRect()
      const end = document.querySelector(to).getBoundingClientRect()
      const options = { bubbles: true, pointerId: 1, pointerType: 'mouse', isPrimary: true, button: 0, buttons: 1 }
      source.dispatchEvent(
        new PointerEvent('pointerdown', { ...options, clientX: start.left + 8, clientY: start.top + 8 })
      )
      const point = { clientX: end.left + x * end.width, clientY: end.top + y * end.height }
      source.dispatchEvent(new PointerEvent('pointermove', { ...options, ...point }))
      if (source.closest('[data-slot="sidebar-peek"]')) {
        source.dispatchEvent(
          new PointerEvent('pointerout', { ...options, ...point, relatedTarget: document.querySelector(to) })
        )
      }
      return point
    },
    from,
    to,
    x,
    y
  )
  const canSelect = () =>
    browser.execute(() =>
      document
        .querySelector('[data-slot="app-panel"] main')
        .dispatchEvent(new Event('selectstart', { bubbles: true, cancelable: true }))
    )
  assert.equal(await canSelect(), false, 'selection is blocked during a Session drag')
  if (to.endsWith(field)) {
    await browser.$('[data-reference-drop]').waitForExist()
    await app.appearance('composer-drop')
  }
  if (preview) {
    await browser.$(`[data-split-preview="${preview}"]`).waitForExist()
    if (!cancel) await app.appearance(`split-preview-${preview}`)
  }
  await browser.execute(
    (from, point, cancel) => {
      const source = document.querySelector(from)
      if (cancel) window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', cancelable: true }))
      // A temporary sidebar may already have withdrawn the source. Release over the live destination.
      const release = source ?? document.elementFromPoint(point.clientX, point.clientY)
      release.dispatchEvent(
        new PointerEvent('pointerup', { ...point, bubbles: true, pointerId: 1, pointerType: 'mouse', isPrimary: true })
      )
      source?.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 }))
    },
    from,
    point,
    cancel
  )
  await browser.$('[data-split-preview], [data-dragging-tab]').waitForExist({ reverse: true })
  assert.equal(await canSelect(), true, 'selection is restored after dropping or escaping')
}

async function previews(app, id, prompt) {
  const { browser } = app
  const activity = 'aside button[aria-label="Activity view"]'
  const hover = async (name) => {
    await browser.execute((selector) => {
      const surface = document.querySelector(selector)
      const box = surface.getBoundingClientRect()
      const options = { bubbles: true, pointerType: 'mouse', clientX: box.left + 20, clientY: box.top + 8 }
      surface.dispatchEvent(new PointerEvent('pointerover', options))
      surface.dispatchEvent(new PointerEvent('pointermove', options))
    }, row(id))
    await until(
      () =>
        browser.execute(
          (prompt) => document.querySelector('[data-slot="session-preview"]')?.textContent.includes(prompt),
          prompt
        ),
      `${name} preview shows the saved prompt`
    )
    await app.appearance(name)
    await browser.keys('Escape')
    await browser.$('[data-slot="session-preview"]').waitForExist({ reverse: true })
  }
  await hover('projects-preview')
  await browser.$(activity).click()
  await until(async () => (await browser.$(activity).getAttribute('aria-pressed')) === 'true', 'Activity selected')
  await hover('activity-preview')
  await browser.$('aside button[aria-label="Projects view"]').click()
  await until(async () => (await browser.$(activity).getAttribute('aria-pressed')) === 'false', 'Projects selected')
  await browser.$('button[aria-label="Hide sidebar"]').click()
  const edge = '[data-slot="sidebar-edge"]'
  await browser.$(edge).waitForExist()
  const width = () => browser.execute(() => document.querySelector('[data-slot="app-panel"] main').clientWidth)
  const before = await width()
  await browser.$(edge).moveTo()
  await browser.execute((selector) => {
    document
      .querySelector(selector)
      ?.dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' }))
  }, edge)
  await browser.$('[data-slot="sidebar-peek"]').waitForExist()
  await browser.$('[role="tooltip"]').waitForExist({ reverse: true })
  await app.appearance('sidebar-peek')
  await hover('temporary-projects-preview')
  assert.equal(await width(), before, 'temporary sidebar does not resize the conversation')
  await browser.keys('Escape')
  await browser.$(edge).waitForExist()
  await browser.$('button[aria-label="Show sidebar"]').click()
  await browser.$(row(id)).waitForDisplayed()
}

async function textInteractions(browser, prompt) {
  const message = '[data-slot="user-message"] [data-slot="chat-markdown"]'
  await browser.$(message).waitForDisplayed()
  // Start inside a passage, as this driver cannot synthesize WebKit's mouse text selection.
  const styles = await browser.execute((message) => {
    document.activeElement?.blur?.()
    const text = document.querySelector(message)
    getSelection().collapse(text.querySelector('p').firstChild, 1)
    const select = (node) => getComputedStyle(node).webkitUserSelect || getComputedStyle(node).userSelect
    return [select(text), select(document.querySelector('[data-slot="turn-line"] span'))]
  }, message)
  assert.notEqual(styles[0], 'none')
  assert.equal(styles[1], 'none', 'the work header is a control, not part of the passage')
  await browser.keys([process.platform === 'darwin' ? 'Meta' : 'Control', 'a'])
  assert.equal(await browser.execute(() => getSelection().toString()), prompt, 'only this message is selected')
  const mixed = await browser.execute((message) => {
    const response = document.querySelector('[data-slot="assistant-message"] [data-slot="chat-markdown"]')
    getSelection().setBaseAndExtent(document.querySelector(message), 0, response, response.childNodes.length)
    return getSelection().toString()
  }, message)
  assert.ok(mixed.includes(prompt))
  assert.doesNotMatch(mixed, /Worked for/, 'dragging across a turn skips its controls')
  const editor = browser.$(field)
  await editor.setValue('one\ntwo')
  await browser.execute((selector) => document.querySelector(selector).setSelectionRange(0, 7), field)
  await browser.keys('Tab')
  await until(async () => (await editor.getValue()) === '    one\n    two', 'Tab indents both selected lines')
  // WebDriver keys do not perform the OS Edit menu's default action. Use WebKit's actual undo stack.
  await browser.execute(() => document.execCommand('undo'))
  assert.equal(await editor.getValue(), 'one\ntwo', 'Undo removes the indentation without losing the text')
  await browser.execute(() => document.execCommand('redo'))
  assert.equal(await editor.getValue(), '    one\n    two')
  await editor.clearValue()
}

export async function multiSession(app) {
  const { browser } = app
  await app.setup()
  await app.gate('continue')
  const prompt = 'Review the parser changes'
  const a = await createSession(app, prompt, 1)
  await textInteractions(browser, prompt)
  const b = await createSession(app, 'Check the release notes', 2)
  const checklist = Array.from({ length: 48 }, (_, i) => `- Review workspace change ${i + 1} before release.`).join(
    '\n'
  )
  const c = await createSession(app, 'Inspect the workspace\n\n' + checklist, 3)
  const baseline = await starts(app)
  const drafts = { [a]: 'Check edge cases', [b]: 'Include the parser notes', [c]: 'Keep this workspace draft' }
  const assertDraft = async (id) => assert.equal(await browser.$(draft(id)).getValue(), drafts[id])
  await browser.$(field).setValue(drafts[c])
  await previews(app, a, prompt)
  assert.equal((await app.identity()).session, c)
  const main = '[data-slot="app-panel"] main'
  await drag(app, row(a), main, 0.07, 0.4, 'left', true)
  assert.equal((await app.identity()).session, c)
  assert.equal(await browser.$(field).getValue(), drafts[c])
  await drag(app, row(a), main, 0.93, 0.4, 'right')
  await browser.$(draft(a)).waitForDisplayed()
  await browser.$(draft(a)).setValue(drafts[a])
  await assertDraft(c)
  await ready(app)
  await app.appearance('two-panes')

  const conversation = `${pane(a)} [data-slot="session-conversation"]`
  await drag(app, `${tab(c)} button`, conversation, 0.02, 0.99, 'bottom', true)
  await assertDraft(c)
  await assertDraft(a)
  // Two panes are the limit: a third Session takes the whole pane it is dropped on, as a tab.
  await drag(app, row(b), conversation, 0.5, 0.09, 'pane')
  await browser.$(draft(b)).waitForDisplayed()
  assert.equal((await browser.$$('[data-session-pane]')).length, 2, 'a third Session opens no third pane')
  await browser.$(`${pane(b)} ${tab(a)}`).waitForExist()
  await browser.$(draft(b)).setValue(drafts[b])
  await ready(app)
  await assertDraft(c)
  await assertDraft(b)
  await app.appearance('third-session')
  await browser.$(`${tab(a)} button`).click()
  await browser.$(draft(a)).waitForDisplayed()
  await assertDraft(a)
  await browser.$(pane(c)).$('button*=Show full message').click()
  await browser.$(pane(c)).$('button*=Show less').waitForDisplayed()
  const panel = (id) => `${pane(id)} [data-slot="panel-open-page"]`
  for (const id of [c, a]) {
    await browser.$(`${pane(id)} button[aria-label="Show side panel"]`).click()
    await browser.$(panel(id)).waitForDisplayed()
  }
  assert.ok(await browser.$(panel(c)).isDisplayed())
  for (const [id, tool] of [
    [c, 'Changes'],
    [a, 'Files']
  ]) {
    await browser
      .$(panel(id))
      .$('button*=' + tool)
      .click()
    await browser.$(`${pane(id)} [data-panel-tab="${tool.toLowerCase()}"][aria-current]`).waitForDisplayed()
  }
  for (const id of [c, a]) {
    const { conversation, side, send } = await browser.execute((selector) => {
      const pane = document.querySelector(selector)
      const box = (part) => {
        const { left, right, width } = pane.querySelector(part).getBoundingClientRect()
        return { left, right, width }
      }
      return {
        conversation: box('[data-slot="session-conversation"]'),
        side: box('[data-slot="side-panel"]'),
        send: box('button[aria-label="Send"]')
      }
    }, pane(id))
    assert.ok(conversation.width >= 199 && conversation.right <= side.left + 1, 'tools narrow the conversation')
    assert.ok(send.width > 0 && send.right <= side.left, 'Send stays beside the tools')
  }
  await app.appearance('two-panels')
  const toggleChanges = () =>
    browser.execute(() => {
      const mac = /Mac/.test(navigator.platform)
      document.activeElement.dispatchEvent(
        new KeyboardEvent('keydown', {
          key: 'D',
          shiftKey: true,
          metaKey: mac,
          ctrlKey: !mac,
          bubbles: true,
          cancelable: true
        })
      )
    })
  const changes = `${pane(c)} button[data-panel-tab="changes"]`
  await browser.execute((selector) => document.querySelector(selector).focus(), changes)
  await toggleChanges()
  await until(
    () =>
      browser.execute(
        (selector) => document.activeElement === document.querySelector(selector),
        `${pane(c)} button[aria-label="Show side panel"]`
      ),
    'closing Changes by shortcut returns focus to this pane’s toggle',
    3000
  )
  await browser.$(`${pane(a)} [data-panel-tab="files"][aria-current]`).waitForDisplayed()
  await toggleChanges()
  await browser.$(changes).waitForDisplayed()
  const history = `${pane(c)} [data-slot="history-scroll"]`
  const offset = await browser.execute((selector) => {
    const element = document.querySelector(selector)
    element.scrollTop = 140
    element.dispatchEvent(new Event('scroll'))
    return element.scrollTop
  }, history)
  assert.equal(offset, 140, 'the long message has a reading position away from the end')
  await browser.$(`${pane(a)} button[aria-label="Hide side panel"]`).click()

  await drag(app, `${tab(b)} button`, tab(c), 0.9, 0.5)
  await browser.$(`${pane(b)} ${tab(c)}`).waitForExist()
  assert.equal((await browser.$$('[data-session-pane]')).length, 2, 'a pane with another tab stays')
  assert.equal((await browser.$$(tab(b))).length, 1, 'the moved tab is unique')
  await assertDraft(b)
  await assertDraft(a)
  await browser.$(`${tab(c)} button`).click()
  await browser.$(draft(c)).waitForDisplayed()
  await browser.$(`${pane(c)} [data-panel-tab="changes"][aria-current]`).waitForDisplayed()
  await until(
    () =>
      browser.execute(
        (selector, expected) => Math.abs(document.querySelector(selector).scrollTop - expected) < 2,
        history,
        offset
      ),
    'returning to C restores the reading position and panel'
  )
  await browser.$(`${pane(c)} button[aria-label="Hide side panel"]`).click()
  await assertDraft(c)
  await browser.$(`${tab(b)} button`).click()
  await browser.$(draft(b)).waitForDisplayed()
  await assertDraft(b)

  const links = '[aria-label="Session references"]'
  const reference = `${pane(b)} [data-slot="composer"] ${links} button[aria-label^="Open session "]`
  await browser.$('button[aria-label="Hide sidebar"]').click()
  await browser.execute(() =>
    document
      .querySelector('[data-slot="sidebar-edge"]')
      .dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' }))
  )
  await browser.$('[data-slot="sidebar-peek"]').waitForDisplayed()
  await browser.$('aside button[aria-label="Activity view"]').click()
  await browser.$(row(a)).waitForDisplayed()
  await drag(app, row(a), draft(b), 0.8, 0.5)
  await browser.$('[data-slot="sidebar-peek"]').waitForExist({ reverse: true })
  await browser.$(reference).waitForDisplayed()
  await assertDraft(b)
  await browser.$('button[aria-label="Show sidebar"]').click()
  await app.appearance('draft-reference')
  await browser.$(reference).click()
  await browser.$(`${pane(a)}[data-pane-active="true"]`).waitForExist()
  await until(
    () => browser.execute((selector) => document.activeElement === document.querySelector(selector), draft(a)),
    'keyboard focus follows the reference'
  )
  await assertDraft(a)
  await browser.$(draft(b)).click()
  assert.equal((await starts(app)).length, baseline.length, 'preview, navigation, edits and drops start no Turn')
  await browser.$(`${pane(b)} button[aria-label="Send"]`).click()
  await until(
    async () => (await browser.$$(`${pane(b)} [data-turn-status="completed"]`)).length === 2,
    'only the explicit send adds a completed Turn',
    45000
  )
  await browser.$(`${pane(b)} [data-slot="user-message"] ${links}`).waitForDisplayed()
  const sent = await starts(app)
  assert.equal(sent.length, baseline.length + 1)
  assert.equal(sent.at(-1).message.params.threadId, baseline[1].message.params.threadId)
  assert.equal(sent.at(-1).message.params.input[0].text, `${drafts[b]}\n\n[[read_session session_id="${a}"]]`)
  assert.equal(await browser.$(draft(b)).getValue(), '')
  await assertDraft(a)
  await app.appearance('sent-reference')
  // The last tab leaving its source promotes the remaining pane before it splits.
  await drag(app, `${tab(a)} button`, `${pane(b)} [data-slot="session-conversation"]`, 0.02, 0.99, 'bottom')
  await until(
    () =>
      browser.execute(
        (top, bottom) => {
          const upper = document.querySelector(top)?.getBoundingClientRect()
          const lower = document.querySelector(bottom)?.getBoundingClientRect()
          return upper && lower && upper.bottom <= lower.top + 1 && Math.abs(upper.width - lower.width) < 1
        },
        pane(b),
        pane(a)
      ),
    'moving the last tab promotes its neighbor and splits it across the full width'
  )
  await assertDraft(a)
  await app.appearance('moved-bottom')
  await drag(app, `${tab(a)} button`, `${pane(b)} [data-slot="session-conversation"]`, 0.03, 0.4, 'left')
  await until(
    () =>
      browser.execute(
        (left, right) => {
          const first = document.querySelector(left)?.getBoundingClientRect()
          const second = document.querySelector(right)?.getBoundingClientRect()
          return first && second && first.right <= second.left + 1 && Math.abs(first.height - second.height) < 1
        },
        pane(a),
        pane(b)
      ),
    'the tab moves to the entire left half'
  )
  await assertDraft(a)
  await app.appearance('moved-left')
  assert.equal((await starts(app)).length, baseline.length + 1)
  app.result.assertions.push(
    'Projects and Activity previews, sidebar peek, Escape, two panes, drafts, panels and a cross-pane tab move.',
    'A clickable reference reached the intended thread in one explicit Turn. DOM events do not prove physical dragging.'
  )
}
