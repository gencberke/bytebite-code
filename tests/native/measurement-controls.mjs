/**
 * GEN-62 controls under load: three Sessions stream at once; two answers and a
 * Stop are each timed from the click to the engine's durable acceptance and to
 * that acceptance on screen, with the provider's confirmation apart.
 */
import { mkdir, writeFile } from 'node:fs/promises'
import { basename, join } from 'node:path'
import { until } from './codex-app.mjs'
import { MeasuredApp, hostEvents, lockMetrics, slowestLockSites } from './measurement-app.mjs'
import { armWatch, composerReady, watched } from './measurement-page.mjs'

/** A steady stream far longer than the workload: 64-byte fragments every tick. */
export const CONTROLS_STREAM = { totalBytes: 2 * 1024 * 1024, fragments: 32768, perTick: 1, approval: true }

const inSession = (id) => document.querySelector('[data-session-id]')?.getAttribute('data-session-id') === id

// Accepted on screen: the answer's buttons are disabled (the engine recorded the
// selected option) or the request is gone.
function answerShown(id) {
  if (document.querySelector('[data-session-id]')?.getAttribute('data-session-id') !== id) return false
  const card = document.querySelector('[aria-label="Approval request"]')
  return !card || !!card.querySelector('button[disabled]')
}

function stopShown(id) {
  if (document.querySelector('[data-session-id]')?.getAttribute('data-session-id') !== id) return false
  const turns = document.querySelectorAll('[data-turn-status]')
  return ['stopping', 'interrupted'].includes(turns[turns.length - 1]?.getAttribute('data-turn-status'))
}

export async function controls({ service, binary, root, fixtures, index }) {
  const app = new MeasuredApp({
    service,
    binary,
    root,
    id: `controls-${index}`,
    scenario: 'measure-stream',
    workspace: await fixtures.workspace()
  })
  await mkdir(app.control, { recursive: true })
  await writeFile(join(app.control, 'measure-stream.json'), JSON.stringify(CONTROLS_STREAM))
  // The provider confirms Stop as soon as it arrives.
  await writeFile(join(app.control, 'interrupt-terminal'), 'release\n')
  const sessions = []
  const actions = []
  let streamsRunningAtClicks
  await app.measure(async () => {
    const browser = app.browser
    await composerReady(browser)
    // Use separate Projects to keep the measurement fixture consistent across revisions.
    const folders = []
    for (let session = 1; session <= 3; session++) {
      folders.push(await fixtures.workspace(`controls-${session}`))
      await app.seedProject(folders.at(-1))
    }
    for (let session = 1; session <= 3; session++) {
      if (session > 1) await app.newSession()
      await app.chooseProject(basename(folders[session - 1]))
      await composerReady(browser)
      await browser.$('textarea[aria-label="Message"]').setValue(`Measured stream ${session}`)
      await browser.$('button[aria-label="Send"]').click()
      await until(async () => (await app.latestStatus()) === 'working', `stream ${session} working`)
      sessions.push(await browser.$('[data-session-id]').getAttribute('data-session-id'))
    }
    await app.gate('measure-approval')
    await app.waitForPeer('approval', 3)
    const select = async (id) => {
      await browser.$(`[data-session-row-id="${id}"] [role="button"]`).click()
      await until(() => browser.execute(inSession, id), `Session ${id} selected`)
    }
    streamsRunningAtClicks = !(await app.peerJournal()).some((record) =>
      ['terminal', 'measure-stream-emitted'].includes(record.stage)
    )
    for (const [answer, id] of [
      [1, sessions[1]],
      [2, sessions[2]]
    ]) {
      await select(id)
      const card = browser.$('[aria-label="Approval request"]')
      await card.waitForDisplayed({ timeout: 15000 })
      const button = card.$('button[aria-label="Run once"]')
      await button.waitForEnabled({ timeout: 15000 })
      await armWatch(browser, `answer-${answer}`, answerShown, [id])
      await button.click()
      const shown = await watched(browser, `answer-${answer}`)
      actions.push({ name: `answer.${answer}`, kind: 'answerRequest', sessionId: id, shown })
    }
    await select(sessions[0])
    const stop = browser.$('button[aria-label="Stop the agent"]')
    await stop.waitForEnabled({ timeout: 15000 })
    await armWatch(browser, 'stop', stopShown, [sessions[0]])
    await stop.click()
    actions.push({ name: 'stop', kind: 'interrupt', sessionId: sessions[0], shown: await watched(browser, 'stop') })
    await until(async () => (await app.latestStatus()) === 'interrupted', 'stopped Session interrupted')
    await app.gate('continue')
    await app.waitForPeer('terminal', 3)
  })
  const events = hostEvents(app.events)
  const turnOf = Object.fromEntries(
    app.probe.commands
      .filter((command) => command.kind === 'startSession')
      .map((command) => {
        const durable = events.first('command.durable', { commandId: command.commandId })
        return [durable?.sessionId, durable?.turnId]
      })
  )
  const metrics = {}
  const clicks = app.probe.clicks
  for (const action of actions) {
    const command = app.probe.commands.find(
      (entry) => entry.kind === action.kind && entry.sentAt >= action.shown.armedAt
    )
    const click = clicks.filter((entry) => entry.at >= action.shown.armedAt && entry.at <= command?.sentAt).at(-1)
    const durable = command && events.first('command.durable', { commandId: command.commandId })
    const confirmed = events.first(
      action.kind === 'interrupt' ? 'turn.stop.providerConfirmed' : 'request.answer.providerConfirmed',
      { turnId: turnOf[action.sessionId] }
    )
    const set = (name, value) => {
      if (Number.isFinite(value)) metrics[`controls.${action.name}.${name}`] = value
    }
    set('clickToShownMs', action.shown.shownAt - click?.at)
    set('clickToDispatchMs', command?.sentAt - click?.at)
    set('clickToDurableMs', durable?.at - click?.at)
    set('durableToShownMs', action.shown.shownAt - durable?.at)
    set('clickToProviderConfirmedMs', confirmed?.at - click?.at)
    set('durableToProviderConfirmedMs', confirmed?.at - durable?.at)
    Object.assign(action, { click, command, durable, confirmed })
  }
  return {
    metrics: { ...metrics, ...lockMetrics(app.aggregates) },
    raw: {
      spec: CONTROLS_STREAM,
      sessions,
      streamsRunningAtClicks,
      actions,
      slowestLockSites: slowestLockSites(app.aggregates)
    }
  }
}
