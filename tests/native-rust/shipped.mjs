// macOS only. Compare the two SHIPPED apps, without a test driver in either:
// the installed WebKit beta and the packaged Rust app. System input drives both
// through one script. Neither app is asked for its state and neither one's
// accessibility tree is read, because that changes the work both of them do.
import assert from 'node:assert/strict'
import { execFile, execFileSync, spawn } from 'node:child_process'
import { existsSync } from 'node:fs'
import { mkdir, mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises'
import { arch, cpus, loadavg, release, totalmem } from 'node:os'
import { join, resolve } from 'node:path'
import { createInterface } from 'node:readline'
import { parseArgs, promisify } from 'node:util'
import { setTimeout as sleep } from 'node:timers/promises'
import { cleanupStage, fileSha256 } from '../../scripts/process-staging.mjs'
import { sourceIdentity } from '../../scripts/source-identity.mjs'
import { compileCounters, helperLaunches, monitor } from './measurement-counters.mjs'
import { analyzeRun, summarizeShipped, table } from './shipped-results.mjs'
import * as route from './shipped-route.mjs'
import * as host from './shipped-host.mjs'

const run = promisify(execFile)
const text = { type: 'string' }
const flag = { type: 'boolean', default: false }
const { values } = parseArgs({
  options: {
    beta: { ...text, default: '/Applications/ByteBite Code.app' },
    native: text,
    generator: text,
    'scripted-codex': text,
    live: flag,
    codex: text,
    'codex-home': text,
    pairs: { ...text, default: '2' },
    first: { ...text, default: 'tauri' },
    'max-load': { ...text, default: '2.5' },
    'dry-run': flag
  }
})
assert.equal(process.platform, 'darwin', 'the shipped comparison reads macOS counters')
assert.match(values.pairs, /^[1-6]$/, 'expected 1 to 6 pairs')
assert.ok(Object.hasOwn(host.clients, values.first), 'expected --first tauri or --first gpui')
const pairCount = Number(values.pairs)
const maxLoad = Number(values['max-load'])
assert.ok(maxLoad > 0, 'expected a positive --max-load')
const turnsPlanned = pairCount * 2 * route.live.turnsPerLaunch
if (values.live) {
  assert.ok(turnsPlanned <= route.live.maxTurns, `--live allows ${route.live.maxTurns} turns, so at most 2 pairs`)
  assert.ok(!values['scripted-codex'], 'choose the scripted agent or --live')
}

const needed = ['native', 'generator', values.live ? 'codex' : 'scripted-codex', ...(values.live ? ['codex-home'] : [])]
const absent = needed.filter((name) => !values[name] || !existsSync(values[name]))
if (!values['dry-run']) assert.deepEqual(absent, [], 'supply these inputs')

// The folder that the sampler treats as the measured apps' own. The tools and
// the focus helper stay outside it, so they never count as an agent.
const stage = { root: await mkdtemp('/private/tmp/bbs-') }
const tools = join(stage.root, 'tools')
const measured = join(stage.root, 'run')
const trial = join(measured, 'trial')
let active
let interrupted = false
const onSignal = (signal) => {
  interrupted = signal
  active?.kill('SIGTERM')
}
for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.on(signal, onSignal)

function refusals(now) {
  const why = []
  if (!now.mayPostEvents)
    why.push('This terminal may not send input. Allow it in System Settings → Privacy & Security → Accessibility.')
  if (!now.unlocked) why.push('The screen is locked or asleep.')
  if (now.power !== 'AC Power') why.push('Connect the power adapter.')
  if (now.lowPower) why.push('Turn off Low Power Mode.')
  if (now.thermal !== 0) why.push('The Mac is thermally limited. Let it cool down.')
  if (now.voiceOver) why.push('Turn off VoiceOver. It changes how both apps draw.')
  if (now.displays !== 1) why.push('Use one display.')
  if (now.visible.width < route.viewport.width + 40 || now.visible.height < 600) why.push('The display is too small.')
  const copies = host.runningCopies()
  if (copies.length) why.push('Quit ByteBite Code first: ' + copies.join(', '))
  return why
}

/** The settings that must be the same in both runs of a pair. */
const fixedConditions = ['power', 'lowPower', 'display', 'scale', 'refreshHz', 'screen', 'visible']
fixedConditions.push('dark', 'reduceMotion', 'reduceTransparency')
const comparable = (now) => Object.fromEntries(fixedConditions.map((name) => [name, now[name]]))

async function quietMac(tool) {
  const until = Date.now() + 600000
  for (;;) {
    assert.ok(!interrupted, 'the run was interrupted')
    const now = host.conditions(tool)
    const [load] = loadavg()
    if (now.thermal === 0 && load <= maxLoad) return { ...now, load }
    assert.ok(Date.now() < until, `the Mac stayed busy or hot: load ${load.toFixed(1)}, thermal ${now.thermal}`)
    for (let waited = 0; waited < 10000; waited += 500) {
      assert.ok(!interrupted, 'the run was interrupted')
      await sleep(500)
    }
  }
}

/** Ask the staged Codex which models it offers. This starts no thread and no turn. */
async function assertModelOffered(agent, codexHome) {
  const env = { HOME: stage.root, PATH: '/usr/bin:/bin', CODEX_HOME: codexHome }
  const child = spawn(agent, ['app-server'], { env, stdio: ['pipe', 'pipe', 'ignore'] })
  const timer = setTimeout(() => child.kill('SIGKILL'), 30000)
  const send = (message) => child.stdin.write(JSON.stringify(message) + '\n')
  const models = []
  try {
    const clientInfo = { name: 'bytebite-measure', title: 'ByteBite measurement', version: '1' }
    send({ id: 'init', method: 'initialize', params: { clientInfo, capabilities: {} } })
    for await (const line of createInterface({ input: child.stdout })) {
      const { id, result, error } = JSON.parse(line)
      if (id === undefined) continue
      assert.ok(!error, 'Codex refused ' + id)
      if (id === 'init') send({ method: 'initialized' })
      else models.push(...result.data)
      if (id !== 'init' && !result.nextCursor) break
      send({ id: 'models', method: 'model/list', params: { limit: 100, cursor: result.nextCursor ?? null } })
    }
  } finally {
    clearTimeout(timer)
    child.kill('SIGTERM')
  }
  const model = models.find((entry) => entry.model === route.live.model)
  assert.ok(model, `Codex does not offer ${route.live.model} to this sign-in`)
  assert.ok(model.supportedReasoningEfforts.some((e) => e.reasoningEffort === route.live.effort))
}

let turnsSent = 0
function reserveTurn() {
  if (!values.live) return
  assert.ok(++turnsSent <= Math.min(turnsPlanned, route.live.maxTurns), 'live turn limit reached')
}

/** Read this launch's own private history. It never asks the app. */
function turnReader(database, DatabaseSync) {
  const db = new DatabaseSync(database, { readOnly: true })
  const turns = db.prepare(
    "SELECT id, status, header FROM paging_turns WHERE json_extract(header, '$.startedAtMs') >= ? ORDER BY json_extract(header, '$.startedAtMs')"
  )
  const items = db.prepare('SELECT kind, header FROM paging_items WHERE turn_id = ? ORDER BY position')
  const parts = db.prepare(
    "SELECT content FROM paging_text_parts WHERE text_id = (SELECT id FROM paging_texts WHERE owner_id = ? AND field = 'text') ORDER BY position"
  )
  const words = (item) =>
    parts
      .all(item.id)
      .map((row) => row.content)
      .join('') ||
    item.text?.preview ||
    ''
  const counts = (value) => {
    if (!value || typeof value !== 'object') return null
    if ('inputTokens' in value && 'outputTokens' in value) return value
    return Object.values(value).reduce((found, child) => found ?? counts(child), null)
  }
  return {
    close: () => db.close(),
    since(at) {
      return turns.all(at).map(({ id, status, header }) => {
        const turn = JSON.parse(header)
        const rows = items.all(id).map((row) => ({ kind: JSON.parse(row.kind), ...JSON.parse(row.header) }))
        const replies = rows.filter((row) => row.kind === 'assistantMessage')
        const asked = rows.find((row) => row.kind === 'userMessage')
        return {
          id,
          status: JSON.parse(status),
          startedAt: turn.startedAtMs,
          settledAt: turn.settledAtMs ?? null,
          firstOutputAt: replies[0]?.createdAtMs ?? null,
          characters: replies.reduce((total, row) => total + words(row).length, 0),
          prompt: asked ? words(asked) : null,
          model: turn.modelId?.preview,
          effort: turn.modelEffort?.preview,
          resolvedModel: turn.resolvedModel ?? null,
          tokens: counts(turn),
          reasoningCount: rows.filter((row) => row.kind === 'reasoning').length,
          otherItems: rows
            .filter((row) => !['assistantMessage', 'userMessage', 'reasoning'].includes(row.kind))
            .map((r) => r.kind),
          error: turn.error?.preview ?? null
        }
      })
    }
  }
}

const sampler = (tool) => async (pid, binary) =>
  JSON.parse((await run(tool, ['sample', String(pid), binary, measured + '/'], { timeout: 4000 })).stdout)
const hostStart = (samples) => samples.flatMap((s) => s.rows).find((r) => r.role === 'host' && r.startUs)?.startUs

async function measureApp({ app, record, setup, output }) {
  const { tool, counter, pristine, agent, DatabaseSync } = setup
  await mkdir(trial, { recursive: true })
  const control = values.live ? undefined : join(trial, 'control')
  if (control) {
    await mkdir(control)
    await writeFile(join(control, 'measure-stream.json'), JSON.stringify(route.scriptedReply))
    await writeFile(join(control, 'interrupt-terminal'), 'ready\n')
  }
  const codexHome = values.live ? setup.codexHome : join(trial, 'codex-home')
  if (!values.live) await mkdir(codexHome, { mode: 0o700 })
  const profile = await host.prepareProfile({
    ...{ app, root: trial, pristine, agent, codexHome, control },
    scenario: 'measure-stream'
  })
  assert.ok(!interrupted, 'the run was interrupted')
  const started = await host.launch({ tool, app, profile, root: trial })
  const { child, launchAt } = started
  active = child
  Object.assign(record, { pid: child.pid, launchAt, samples: [], sampleErrors: [], phases: [], pictures: [] })
  const sample = sampler(tool)
  const stopSampling = monitor(record, sample, child.pid, app.binary)
  const alive = () => assert.ok(!interrupted && child.exitCode === null && !child.signalCode, 'the run was interrupted')
  const startUs = () => hostStart(record.samples)
  const show = (mode) => counter.visibility(child.pid, app.binary, startUs(), mode)
  let reader

  const play = async (events) => {
    alive()
    const player = spawn(tool, ['play', String(child.pid), app.binary], { stdio: ['pipe', 'pipe', 'ignore'] })
    player.stdin.end(JSON.stringify(events))
    let answer = ''
    for await (const chunk of player.stdout) answer += chunk
    assert.ok(answer, 'input was refused')
    return { ...JSON.parse(answer), expected: events.length }
  }
  // Input between phases must arrive as well, or both apps show other screens.
  const act = async (events) => {
    const result = await play(events)
    assert.ok(!result.stopped, 'input stopped: ' + result.stopped)
  }
  const phase = async (name, { ms = route.lengths[name], settle = 0, expect = 'front', input, ...extra } = {}) => {
    await sleep(settle)
    alive()
    const row = { name, from: Date.now(), expect, ...extra }
    if (input) row.input = await play(input)
    await sleep(Math.max(0, row.from + ms - Date.now()))
    row.to = Date.now()
    record.phases.push(row)
    return row
  }
  // Pictures are evidence of the screen. They are taken between phases only.
  const picture = async (name) => {
    if (!setup.pictures) return
    const { id } = JSON.parse((await run(tool, ['window', String(child.pid), app.binary])).stdout)
    const file = `${record.number}-${app.client}-${name}.png`
    if (!id) return
    await run('/usr/sbin/screencapture', ['-x', '-o', '-l' + id, join(output, file)]).catch(() => {})
    record.pictures.push(file)
  }
  const send = async (name, prompt, finish) => {
    await act([route.command('n')])
    await sleep(2000)
    await act(route.keys(prompt, 40))
    await sleep(1000)
    const since = Date.now() - 500
    reserveTurn()
    const row = { name, from: Date.now(), expect: 'front', problems: [] }
    record.phases.push(row)
    row.input = await play([route.press('return')])
    assert.ok(!row.input.stopped, 'the message was not sent')
    const latest = () => reader.since(since).at(-1)
    const wait = async (ready, ms) => {
      for (const end = Date.now() + ms; Date.now() < end; await sleep(200)) {
        alive()
        if (ready(latest())) return true
      }
      return false
    }
    await finish({ wait, latest, row })
    await sleep(600)
    row.to = Date.now()
    row.turn = latest()
    assert.ok(row.turn, 'no turn was recorded')
    if (row.turn.prompt !== prompt) row.problems.push('the sent text differs')
    if (values.live && row.turn.otherItems.length)
      row.problems.push('the agent did other work: ' + row.turn.otherItems.join(', '))
    if (values.live) {
      const { model, effort, status } = row.turn
      // Stop before another turn is spent on the wrong model or a failure.
      assert.deepEqual([model, effort], [route.live.model, route.live.effort], 'the app chose another model')
      assert.notEqual(status, 'failed', 'the live turn failed; it is not retried')
      if (row.problems.length) record.liveStopped = row.problems.join('; ')
    }
    return row
  }

  try {
    const shown = await started.shown
    assert.ok(shown, 'no window appeared')
    record.windowMs = shown.at - launchAt
    record.window = shown.window
    await sleep(500)
    if (!record.samples.at(-1)?.active) await show('restore')
    await sleep(Math.max(0, launchAt + route.lengths.launch - Date.now()))
    record.phases.push({ name: 'launch', from: launchAt, to: Date.now(), expect: 'front', arrivesMs: 6000 })
    const pids = record.samples
      .at(-1)
      .rows.filter((r) => !r.missing)
      .map((r) => r.pid)
    await host.assertPrivate(pids, profile.database)
    const { window } = record
    assert.deepEqual([window.width, window.height], setup.windowSize, 'the window opened at another size')
    record.conditions = { ...comparable(host.conditions(tool)), width: window.width, height: window.height }
    reader = turnReader(profile.database, DatabaseSync)

    await act(route.park)
    await phase('newSession', { settle: route.settleMs })
    await picture('new-session')
    await phase('typing', { input: route.typing })
    await picture('typing')
    await act(route.clearDraft)
    await sleep(1000)
    await act([route.command('down')])
    await sleep(8000)
    await picture('conversation')
    await phase('hover', { input: route.hover })
    await phase('scroll', { settle: 1000, input: route.scroll })
    await picture('scrolled')
    await phase('sidebar', { settle: 1000, input: route.sidebar })
    await act(route.park)
    await phase('idle', { settle: route.settleMs })
    await picture('idle')

    const away = counter.hold(child.pid, app.binary, startUs(), route.lengths.unfocused + 8000)
    try {
      await phase('unfocused', { settle: route.settleMs, expect: 'behind' })
    } finally {
      await away
    }
    await show('restore')
    await sleep(2000)
    let hidden = false
    try {
      await show('hide')
      hidden = true
      await phase('hidden', { settle: route.settleMs, expect: 'hidden' })
      alive()
      const returned = { name: 'returned', from: Date.now(), expect: 'front', arrivesMs: 2500 }
      await show('restore')
      hidden = false
      await sleep(Math.max(0, returned.from + route.lengths.returned - Date.now()))
      returned.to = Date.now()
      record.phases.push(returned)
    } finally {
      if (hidden) await show('restore').catch(() => {})
    }
    await picture('returned')

    const reply = await send('reply', route.prompts.finished, async ({ wait, latest, row }) => {
      if (control) {
        const journal = join(control, 'peer.jsonl')
        const emitted = () =>
          existsSync(journal) && readFile(journal, 'utf8').then((s) => s.includes('measure-stream-emitted'))
        for (const end = Date.now() + 45000; !(await emitted()) && Date.now() < end; await sleep(100)) alive()
        await writeFile(join(control, 'continue'), '')
      }
      if (await wait((turn) => turn?.settledAt, route.live.turnMs)) {
        if (latest().status !== 'completed') row.problems.push('the reply ended as ' + latest().status)
      } else {
        row.problems.push('stopped at the time limit')
        await act(route.stop)
        assert.ok(await wait((turn) => turn?.settledAt, 15000), 'the turn did not stop')
      }
      if (control) await rm(join(control, 'continue'))
    })
    await picture('reply')
    if (record.liveStopped) return
    await phase('afterReply', { settle: route.settleMs })
    await phase('after60', { settle: Math.max(0, reply.to + 55000 - Date.now()) })
    await send('stoppedReply', route.prompts.stopped, async ({ wait, latest, row }) => {
      if (!(await wait((turn) => turn?.firstOutputAt || turn?.settledAt, 60000))) row.problems.push('no output')
      await sleep(route.lengths.stopAfter)
      await act(route.stop)
      assert.ok(await wait((turn) => turn?.settledAt, 15000), 'the turn did not stop')
      if (latest().status !== 'interrupted') row.problems.push('the reply ended as ' + latest().status)
    })
    await picture('stopped')
    if (record.liveStopped) return
    await phase('afterStop', { settle: route.settleMs })
  } finally {
    await stopSampling()
    reader?.close()
    record.ended = await host.quit({ tool, app, child, exit: started.exit, startUs: startUs() })
    active = undefined
    await sleep(1000)
    record.leftovers = await host.cleanupLeftovers(measured)
  }
  record.helpers = helperLaunches(record.samples)
}

/** One unscored start each, so neither app pays for a first read from disk. */
async function warmUp(app, { tool, pristine, agent }) {
  assert.ok(!interrupted, 'the run was interrupted')
  await mkdir(trial, { recursive: true })
  const codexHome = join(trial, 'codex-home')
  await mkdir(codexHome, { mode: 0o700 })
  const profile = await host.prepareProfile({ app, root: trial, pristine, agent, codexHome })
  assert.ok(!interrupted, 'the run was interrupted')
  const started = await host.launch({ tool, app, profile, root: trial })
  active = started.child
  let startUs
  try {
    const shown = await started.shown
    assert.ok(shown, 'no window appeared')
    startUs = hostStart([await sampler(tool)(started.child.pid, app.binary)])
    await sleep(route.lengths.warmup)
    await host.assertPrivate([started.child.pid], profile.database)
    return shown.window
  } finally {
    await host.quit({ tool, app, ...started, startUs })
    active = undefined
    await host.cleanupLeftovers(measured)
    await rm(trial, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 })
  }
}

async function main() {
  await mkdir(tools)
  await mkdir(measured)
  const counter = await compileCounters(tools)
  await counter.prepareHold()
  const tool = await host.compileTool(tools)
  const before = host.conditions(tool)
  const blocked = refusals(before)
  const apps = {}
  for (const [client, path] of Object.entries({ tauri: values.beta, gpui: values.native })) {
    if (!path || !existsSync(path)) continue
    const shipped = await host.inspectBundle(client, path)
    const folder = join(measured, 'apps', client)
    await mkdir(folder, { recursive: true })
    apps[client] = await host.stageBundle(shipped, folder)
  }
  const windowSize = [
    Math.min(route.viewport.width, before.visible.width),
    Math.min(route.viewport.height, before.visible.height)
  ]
  let pristine
  let seed
  if (!absent.includes('generator')) {
    pristine = join(stage.root, 'seed')
    const workspace = join(measured, 'workspace')
    await mkdir(workspace)
    const size = Object.entries(route.store).flatMap(([name, value]) => ['--' + name, String(value)])
    const { stdout } = await run(await realpath(values.generator), [
      '--out',
      pristine,
      '--workspace',
      workspace,
      ...size
    ])
    const file = join(pristine, 'history.sqlite3')
    seed = { generated: JSON.parse(stdout), ...(await host.seedSettings(file, values.live && route.live)) }
    seed.sha256 = await fileSha256(file)
  }
  let agent
  if (!absent.some((name) => ['codex', 'scripted-codex'].includes(name))) {
    const choice = values.live ? { codex: values.codex } : { scripted: values['scripted-codex'] }
    agent = await host.stageAgent(join(measured, 'agent'), choice)
  }
  const plan = {
    mode: values.live ? 'live' : 'scripted',
    pairs: pairCount,
    order: Array.from({ length: pairCount }, (_, i) => orderOf(i + 1)),
    liveTurns: values.live ? { planned: turnsPlanned, ...route.live } : 0,
    maxLoad,
    limits: route.limits,
    lengths: route.lengths,
    prompts: route.prompts,
    windowSize
  }
  const identity = { runner: sourceIdentity(), apps, agent, seed, conditions: before, load: loadavg() }
  if (values['dry-run']) {
    console.log(JSON.stringify({ plan, ...identity, missingInputs: absent, wouldRefuse: blocked }, null, 2))
    return
  }
  assert.deepEqual(blocked, [], 'the Mac is not ready')
  const codexHome = values.live ? await realpath(values['codex-home']) : undefined
  if (values.live) await assertModelOffered(agent.path, codexHome)

  const { DatabaseSync } = await import('node:sqlite')
  const pictures = before.mayCaptureScreen
  const setup = { tool, counter, pristine, agent: agent.path, codexHome, windowSize, pictures, DatabaseSync }
  const output = resolve('artifacts/native-rust', 'shipped-' + new Date().toISOString().replaceAll(':', '-'))
  await mkdir(output, { recursive: true })
  const save = (name, data) => writeFile(join(output, name), JSON.stringify(data, null, 2) + '\n')
  console.log('Evidence', output)
  const machine = {
    macos: execFileSync('/usr/bin/sw_vers', ['-productVersion'], { encoding: 'utf8' }).trim(),
    model: execFileSync('/usr/sbin/sysctl', ['-n', 'hw.model'], { encoding: 'utf8' }).trim(),
    kernel: release(),
    arch: arch(),
    cpu: cpus()[0].model,
    cores: cpus().length,
    memoryBytes: totalmem()
  }
  await save('run.json', { createdAt: new Date().toISOString(), machine, plan, ...identity, pictures })

  host.matchFrame(before)
  const sizes = {
    'size.bundleMiB': [apps.tauri.size.bytes, apps.gpui.size.bytes],
    'size.onDiskMiB': [apps.tauri.size.allocatedBytes, apps.gpui.size.allocatedBytes]
  }
  const fixed = Object.fromEntries(
    Object.entries(sizes).map(([key, [beta, candidate]]) => [
      key,
      { beta: beta / 1024 ** 2, candidate: candidate / 1024 ** 2 }
    ])
  )
  const pairs = []
  const report = async () => {
    const summary = summarizeShipped(pairs, fixed, { mode: plan.mode })
    const turns = pairs.flatMap((pair) =>
      ['tauri', 'gpui'].flatMap((client) =>
        (pair[client]?.phases ?? [])
          .filter((phase) => phase.turn)
          .map(({ name, turn }) => ({ pair: pair.number, client, name, turn }))
      )
    )
    const labels = Object.fromEntries(
      Object.entries(apps).map(([client, app]) => [client, host.clients[client].label + ' ' + app.version])
    )
    await save('summary.json', { ...summary, turns })
    await writeFile(join(output, 'summary.md'), table(summary, { labels, turns }))
    return summary
  }
  const [a, b] = [await warmUp(apps.tauri, setup), await warmUp(apps.gpui, setup)]
  assert.deepEqual([a.width, a.height], [b.width, b.height], 'the apps opened at different sizes')
  let liveAborted = false
  for (let number = 1; number <= pairCount && !liveAborted; number++) {
    const pair = { number, order: orderOf(number) }
    pairs.push(pair)
    for (const client of pair.order) {
      assert.ok(!interrupted, 'the run was interrupted')
      const quiet = await quietMac(tool)
      const why = refusals(quiet)
      assert.deepEqual(why, [], 'the Mac is not ready')
      const record = (pair[client] = { number, client, mode: plan.mode, before: quiet })
      console.log('Pair', number, host.clients[client].label)
      try {
        await measureApp({ app: apps[client], record, setup, output })
      } catch (error) {
        record.error = error.stack ?? String(error)
        throw error
      } finally {
        if (record.samples?.length) analyzeRun(record, route.limits)
        await save(number + '-' + client + '.json', record)
        await report()
      }
      await rm(trial, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 })
      if (record.liveStopped) {
        console.log('Stopped live run after excluded reply:', record.liveStopped)
        liveAborted = true
        break
      }
    }
  }
  const { verdicts, excluded } = await report()
  console.log('Wins', verdicts.win.length, 'Ties', verdicts.tie.length, 'Mixed', verdicts.mixed.length)
  console.log('Losses', verdicts.loss.length, verdicts.loss)
  if (excluded.length) {
    console.log('Excluded for both apps', excluded)
    process.exitCode = 2
  }
}

function orderOf(number) {
  const other = values.first === 'tauri' ? 'gpui' : 'tauri'
  return number % 2 ? [values.first, other] : [other, values.first]
}

try {
  await main()
} finally {
  if (active) active.kill('SIGKILL')
  await host.cleanupLeftovers(measured)
  if (!values['dry-run']) host.removeMeasuredDefaults()
  await cleanupStage(stage)
}
