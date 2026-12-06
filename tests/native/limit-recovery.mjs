// GEN-72: a Turn the scripted Codex peer stops at its usage limit, resumed once at the reset the
// peer reported (Resume at reset) and, for a second limit, by Resume. The peer's later Turns run as
// `ordinary`; removing its `limit-spent` mark makes the next Turn hit the limit again.
import assert from 'node:assert/strict'
import { mkdir, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'
import { inspect } from './durable-history.mjs'

const resetSeconds = 20
const continuationPrompt = 'Continue where you left off.'
const notices = (app) => app.browser.$$('[data-slot="limit-notice"]')
const latestNotice = async (app) => (await notices(app)).at(-1)
const stored = (app, id) => inspect(app).history.sessions.find((session) => session.id === id)
const statuses = (app, id) => stored(app, id)?.turns.map(({ status }) => status) ?? []
const starts = async (app) =>
  (await app.records()).filter((row) => row.direction === 'out' && row.message?.method === 'turn/start')

export async function prepareLimitRecovery(app) {
  await mkdir(app.control, { recursive: true })
  await writeFile(join(app.control, 'limit-reset-seconds'), String(resetSeconds))
  // Ordinary Turns finish as soon as they start.
  await writeFile(join(app.control, 'continue'), 'release\n')
}

async function waitForContinuation(app, id, count, timeout) {
  const calls = await until(
    async () => {
      const value = await starts(app)
      return value.length >= count ? value : undefined
    },
    `provider receives ${count} Turns`,
    timeout
  )
  assert.equal(calls.length, count, 'exactly one continuation started')
  assert.match(JSON.stringify(calls.at(-1).message.params.input), new RegExp(continuationPrompt))
}

export async function limitRecovery(app, capture) {
  const { browser } = app
  await app.setup()
  await app.send('Refactor the ledger settlement module.')
  // Read the id alone: the timeline is still changing, so a full identity read can race it.
  const id = await browser.$('[data-session-id]').getAttribute('data-session-id')
  await until(async () => (await notices(app)).length === 1, 'usage-limit notice')
  const first = await latestNotice(app)
  await first.$('button=Resume at reset').waitForDisplayed()
  const shown = await first.getText()
  assert.match(shown, /Usage limit reached/)
  assert.match(shown, /Resets at (?:\w{3} \d{1,2}, )?\d{1,2}:\d{2}/)
  assert.doesNotMatch(shown, /GMT|UTC/)
  assert.doesNotMatch(await browser.$('[data-turn-id]').getText(), /Turn failed/, 'no failure notice beside it')
  const icon = browser.$(`[data-session-row-id="${id}"] [data-slot="session-state-icon"]`)
  assert.equal(await icon.getText(), 'Usage limit reached')
  assert.deepEqual(statuses(app, id), ['failed'])
  await capture('limit-notice')

  // Resume at reset arms the Session; it continues by itself once at the reset.
  await first.$('button=Resume at reset').click()
  await first.$('button=Cancel').waitForDisplayed()
  assert.match(await first.getText(), /Resumes at /)
  await capture('limit-armed')
  await waitForContinuation(app, id, 2, (resetSeconds + 45) * 1000)
  await until(() => statuses(app, id).join() === 'failed,completed', 'automatic continuation completed')
  const continued = stored(app, id).turns.at(-1)
  const actions = ['Resume', 'Resume now', 'Resume at reset', 'Cancel']
  await until(
    async () => !(await first.$$('button').map((button) => button.getText())).some((label) => actions.includes(label)),
    'earlier limit notice offers no actions'
  )
  await until(
    async () => !(await icon.isExisting()) || (await icon.getText()) !== 'Usage limit reached',
    'row no longer marked limited'
  )
  // The automatic continuation says so in its opening.
  const opening = browser.$(`[data-turn-id="${continued.id}"]`)
  assert.match(await opening.getText(), /Resumed automatically after the usage limit reset\./)
  app.result.assertions.push(
    `Resume at reset continued once at the reported reset (${resetSeconds}s) with the fixed prompt; Turn ${continued.id} completed.`
  )
  await capture('limit-continued')

  // A second limit: Resume continues at once and the sidebar mark clears.
  await rm(join(app.control, 'limit-spent'))
  await browser.$('textarea[aria-label="Message"]').setValue('Run the migration check.')
  await browser.$('button[aria-label="Send"]').click()
  await until(async () => (await notices(app)).length === 2, 'second usage-limit notice')
  const second = await latestNotice(app)
  await second.$('button=Resume').waitForDisplayed()
  await second.$('button=Resume').click()
  await waitForContinuation(app, id, 4, 20000)
  await until(() => statuses(app, id).join() === 'failed,completed,failed,completed', 'manual continuation completed')
  await until(async () => !(await icon.isExisting()) || (await icon.getText()) !== 'Usage limit reached', 'row mark')
  app.result.assertions.push('Resume continued a second limited Turn at once; each limit started one continuation.')
}
