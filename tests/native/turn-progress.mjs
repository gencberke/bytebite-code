import assert from 'node:assert/strict'
import { until } from './codex-app.mjs'

const turn = (app, position) => app.browser.$$('[data-turn-status]').then((turns) => turns[position])

function settled(app, position, label) {
  return until(
    async () => {
      const row = await turn(app, position)
      if (!row || (await row.getAttribute('data-turn-status')) !== 'completed') return
      return (await row.$('[data-slot="turn-line"]').getText()).endsWith(label) ? row : undefined
    },
    `Turn ${position + 1} completed with ${label}`
  )
}

async function captureBar(app, capture, name, row) {
  await row.$('[data-slot="turn-line"]').scrollIntoView({ block: 'center' })
  const id = await row.getAttribute('data-turn-id')
  await capture(app, name, { extraRegions: { progressBar: `[data-turn-id="${id}"] [data-slot="turn-line"]` } })
}

// The latest Turn's context is in the Session details (GEN-290), not on a ring beside the composer.
async function openDetails(app) {
  const trigger = app.browser.$('button[aria-label^="Session details"]')
  await trigger.waitForDisplayed()
  await trigger.click()
  const popup = app.browser.$('[data-slot="popover-content"][aria-label="Session details"]')
  await popup.waitForDisplayed()
  return popup
}

async function liveProgress(app, capture, { provider, tasks, current, contextText }) {
  await app.setup()
  await app.gate('hold-progress')
  await app.send('Show the task list and reported usage.')
  const live = app.browser.$(`[data-slot="session-turn"] [data-slot="live-task-list"][aria-label="${tasks}"]`)
  await live.waitForDisplayed({ timeout: 15000 })
  assert.equal(await live.getAttribute('aria-label'), tasks)
  assert.match(await live.getText(), new RegExp(current))
  const toggle = live.$('button')
  assert.equal(await toggle.getAttribute('aria-expanded'), 'true')
  await toggle.click()
  assert.equal(await toggle.getAttribute('aria-expanded'), 'false')
  assert.equal(await live.$('li').isExisting(), false)
  assert.match(await live.getText(), new RegExp(current))
  await toggle.click()
  assert.equal(await live.$('li:first-child [aria-label="In progress"]').isExisting(), true)
  await capture(app, `${provider}-live-tasks`)
  const popup = await openDetails(app)
  await until(async () => contextText.test(await popup.getText()), `${provider} context in the Session details`)
  if (provider === 'claude') assert.doesNotMatch(await popup.getText(), /% context used/)
  await capture(app, `${provider}-live-context`, { keepFocus: true })
  await app.browser.keys('Escape')
  assert.equal(await app.browser.$('[data-slot="turn-activity-line"]*=Finalizing changes').isExisting(), false)
  await app.gate('advance-progress')
  await live.waitForExist({ reverse: true })
}

/** The latest Turn's unfinished task list stays last in it (`listLast`); any other folds with the work. */
async function openWork(row, { listLast = false } = {}) {
  const line = row.$('[data-slot="turn-line"]')
  assert.equal(await line.getAttribute('aria-expanded'), 'false')
  assert.equal(await row.$('[data-slot="task-list"]').isExisting(), listLast)
  await line.click()
  await row.$('[data-slot="turn-work"]').waitForExist()
}

export async function codexTurnProgress(app, capture) {
  await liveProgress(app, capture, {
    provider: 'codex',
    tasks: 'Tasks 0/2',
    current: 'Inspect files',
    contextText: /18% context used\s*175 of 1,000/
  })
  const first = await settled(app, 0, '285 tokens')
  await until(async () => (await first.getText()).includes('Final written plan'), 'plan stays visible when folded')
  await openWork(first, { listLast: true })
  const tasks = first.$('[data-slot="task-list"]')
  assert.equal(await tasks.getAttribute('aria-label'), 'Tasks 1/2')
  assert.equal(await tasks.$('li:first-child [aria-label="Done"]').isExisting(), true)
  assert.equal(await tasks.$('li:last-child [aria-label="Completion not reported"]').isExisting(), true)
  await captureBar(app, capture, 'codex-complete-usage', first)
  await capture(app, 'codex-settled-tasks')
  const session = (await app.identity()).session
  await app.close()
  await app.open()
  await app.selectSession(session, { expand: false })
  const reopened = await settled(app, 0, '285 tokens')
  await openWork(reopened, { listLast: true })
  assert.equal(await reopened.$('[data-slot="task-list"]').getAttribute('aria-label'), 'Tasks 1/2')
  app.result.assertions.push(
    'Live Codex task states and context, saved unfinished tasks below the folded work and a visible plan, nonduplicated complete usage, and the same report after relaunch.'
  )
}

export async function claudeTurnProgress(app, capture) {
  await liveProgress(app, capture, {
    provider: 'claude',
    tasks: 'Tasks 0/1',
    current: 'Read source',
    contextText: /24 tokens, window size not reported/
  })
  const first = await settled(app, 0, '55 tokens')
  await openWork(first)
  assert.equal(await first.$('[data-slot="task-list"]').getAttribute('aria-label'), 'Tasks 1/1')
  const session = (await app.identity()).session
  await app.close()
  await app.open()
  await app.selectSession(session, { expand: false })
  await app.send('Continue with the next reported task.')
  const resumed = await settled(app, 1, '15 tokens reported (partial)')
  await openWork(resumed, { listLast: true })
  assert.equal(await resumed.$('[data-slot="task-list"]').getAttribute('aria-label'), 'Tasks 0/1')
  assert.equal(await resumed.$('[data-slot="task-list"] [aria-label="Completion not reported"]').isExisting(), true)
  await captureBar(app, capture, 'claude-partial-usage', resumed)
  await app.gate('no-progress')
  await app.send('Complete a Turn without a usable report.')
  const missing = await settled(app, 2, 'Usage not reported')
  await openWork(missing)
  assert.equal(await missing.$('[data-slot="task-list"]').isExisting(), false)
  const details = await openDetails(app)
  await until(
    async () => (await details.getText()).includes('Context not reported yet'),
    'no context reported for the latest Turn without a report'
  )
  await app.browser.keys('Escape')
  await captureBar(app, capture, 'claude-unavailable-usage', missing)
  await app.send('Keep the first reported Turn on the older history page.')
  await settled(app, 3, 'Usage not reported')
  await app.close()
  await app.open()
  const savedSession = app.browser.$(`[data-session-row-id="${session}"] [role="button"]`)
  await savedSession.waitForDisplayed()
  await savedSession.click()
  // The first page is the latest three Turns. While the view still sits at its top edge,
  // before its content settles, that edge loads the oldest Turn on its own (GEN-159); the
  // reader's scroll loads it otherwise. Either way all four reports are checked below.
  await until(async () => (await app.browser.$$('[data-turn-status]')).length >= 3, 'latest saved Turns')
  if ((await app.browser.$$('[data-turn-status]')).length === 3) {
    await settled(app, 0, '15 tokens reported (partial)')
    await settled(app, 1, 'Usage not reported')
    await app.browser.execute(() => {
      const history = document.querySelector('[data-slot="history-scroll"]')
      history.scrollTo({ top: 0, behavior: 'instant' })
      history.dispatchEvent(new WheelEvent('wheel', { deltaY: -100, bubbles: true }))
    })
  }
  await until(async () => (await app.browser.$$('[data-turn-status]')).length === 4, 'older Turn page loaded')
  const reports = await Promise.all(
    ['55 tokens', '15 tokens reported (partial)', 'Usage not reported'].map((label, position) =>
      settled(app, position, label)
    )
  )
  for (const report of reports) await openWork(report)
  assert.equal(await reports[0].$('[data-slot="task-list"]').getAttribute('aria-label'), 'Tasks 1/1')
  assert.equal(await reports[1].$('[data-slot="task-list"]').getAttribute('aria-label'), 'Tasks 0/1')
  assert.equal(await reports[2].$('[data-slot="task-list"]').isExisting(), false)
  app.result.assertions.push(
    'Live Claude task and context reports, complete first-Turn usage, partial resumed usage, and unavailable usage are distinct and remain attached to their Turns after relaunch and loading older work.'
  )
}
