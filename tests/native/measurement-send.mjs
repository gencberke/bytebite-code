/**
 * GEN-62 send: ByteBite Code's own share of a send (click to the engine's durable
 * acceptance, including app preparation and the version probe), with the
 * provider process start and its first output reported apart. Three sends in
 * new Sessions per run; the first follows the startup provider check.
 */
import { writeFile, mkdir } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'
import { MeasuredApp, hostEvents, lockMetrics, slowestLockSites } from './measurement-app.mjs'
import { armWatch, composerReady, watched } from './measurement-page.mjs'

export const SENDS = 3

export async function send({ service, binary, root, fixtures, index }) {
  const app = new MeasuredApp({ service, binary, root, id: `send-${index}`, workspace: await fixtures.workspace() })
  await mkdir(app.control, { recursive: true })
  // The ordinary scripted Turn completes as soon as it may.
  await writeFile(join(app.control, 'continue'), 'release\n')
  await app.measure(async () => {
    await composerReady(app.browser)
    for (let sendIndex = 1; sendIndex <= SENDS; sendIndex++) {
      if (sendIndex > 1) {
        await app.newSession()
        await composerReady(app.browser)
      }
      await armWatch(app.browser, `send-${sendIndex}`, () => !!document.querySelector('[data-turn-status]'))
      await app.browser.$('textarea[aria-label="Message"]').setValue(`Measured send ${sendIndex}`)
      await app.browser.$('button[aria-label="Send"]').click()
      await watched(app.browser, `send-${sendIndex}`)
      await until(async () => (await app.latestStatus()) === 'completed', `send ${sendIndex} completed`, 60000)
    }
  })
  const events = hostEvents(app.events)
  const clicks = app.probe.clicks.filter((click) => click.label === 'Send')
  const commands = app.probe.commands.filter((command) => ['startSession', 'sendMessage'].includes(command.kind))
  const watches = app.probe.watches
  const metrics = {}
  const raw = { sends: [], slowestLockSites: slowestLockSites(app.aggregates) }
  for (let sendIndex = 1; sendIndex <= SENDS; sendIndex++) {
    const click = clicks[sendIndex - 1]
    const command = commands[sendIndex - 1]
    const where = { commandId: command?.commandId }
    const received = events.first('command.received', where)
    const probeStart = events.first('send.versionProbe.start', where)
    const probeEnd = events.first('send.versionProbe.end', where)
    const durable = events.first('command.durable', where)
    const started = durable?.turnId && events.first('send.provider.started', { turnId: durable.turnId })
    // The adapter's spawn line carries no Turn: the first spawn after this Turn's start.
    const spawned = started && events.first('send.provider.spawned', {}, started.at)
    const output = durable?.turnId && events.first('send.provider.firstOutput', { turnId: durable.turnId })
    const shown = watches?.[`send-${sendIndex}`]
    const set = (name, value) => {
      if (Number.isFinite(value)) metrics[`send.${sendIndex}.${name}`] = value
    }
    set('ownShareMs', durable?.at - click?.at)
    set('clickToDispatchMs', command?.sentAt - click?.at)
    set('dispatchToReceivedMs', received?.at - command?.sentAt)
    if (probeStart && probeEnd) {
      set('receivedToVersionProbeMs', probeStart.at - received?.at)
      set('versionProbeMs', probeEnd.at - probeStart.at)
      set('versionProbeToDurableMs', durable?.at - probeEnd.at)
    } else set('receivedToDurableMs', durable?.at - received?.at)
    set('durableToShownMs', shown?.shownAt - durable?.at)
    set('clickToShownMs', shown?.shownAt - click?.at)
    set('durableToProviderStartedMs', started?.at - durable?.at)
    set('providerProcessStartMs', spawned?.at - started?.at)
    set('providerFirstOutputMs', output?.at - spawned?.at)
    raw.sends.push({ click, command, received, probeStart, probeEnd, durable, started, spawned, output, shown })
  }
  return { metrics: { ...metrics, ...lockMetrics(app.aggregates) }, raw }
}
