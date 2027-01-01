// macOS paired measurement only. No automatic builds, latest-stage selection,
// profile discovery, live providers or input sent to other applications.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { constants } from 'node:fs'
import { chmod, cp, mkdir, readFile, realpath, rm, writeFile } from 'node:fs/promises'
import { arch, cpus, loadavg, release, totalmem } from 'node:os'
import { basename, dirname, join, resolve } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { parseArgs } from 'node:util'
import { readMeasureStage } from '../../scripts/measurement-arguments.mjs'
import { cleanupStage, fileSha256, stageProcesses } from '../../scripts/process-staging.mjs'
import { sourceIdentity } from '../../scripts/source-identity.mjs'
import { STORES } from '../native/measurement-workloads.mjs'
import { busyWebdriverPorts, describeBusyPorts } from '../native/webdriver-ports.mjs'
import { compileCounters } from './measurement-counters.mjs'
import { hiddenSummary } from './measurement-hidden.mjs'
import { analyze, analyzeHidden, summarize } from './measurement-results.mjs'
import { previewRoute, preparePreview } from './measurement-preview.mjs'
import { paneRoute, preparePanes } from './measurement-panes.mjs'
import { analyzeEveryday, everydayRoute, prepareEveryday } from './measurement-everyday.mjs'
import { historyRoute, historySeed } from './measurement-history.mjs'
import {
  denseStream,
  gpui,
  protocol,
  route as baseline,
  stream as normalStream,
  tauri,
  verifyPeer
} from './measurement-workload.mjs'

const text = { type: 'string' }
const { values } = parseArgs({
  options: {
    stage: text,
    dense: { type: 'boolean', default: false },
    profile: { type: 'boolean', default: false },
    'with-frame-diagnostic': { type: 'boolean', default: false },
    'frame-diagnostic': { type: 'boolean', default: false },
    first: { ...text, default: 'tauri' },
    everyday: { type: 'boolean', default: false },
    history: { type: 'boolean', default: false },
    preview: { type: 'boolean', default: false },
    hidden: { type: 'boolean', default: false },
    panes: { type: 'boolean', default: false },
    candidate: text,
    generator: text,
    'beta-commit': text,
    pairs: { ...text, default: '2' },
    // JSON over the default appearance, such as {"translucency":"medium"}.
    appearance: text,
    'background-diagnostic': { type: 'boolean', default: false }
  }
})
assert.ok(
  [values.everyday, values.panes, values.history, values.preview, values.dense].filter(Boolean).length <= 1,
  'choose only one optional route'
)
assert.ok(['tauri', 'gpui'].includes(values.first), 'expected --first tauri or --first gpui')
assert.equal(process.platform, 'darwin', 'physical counters require macOS')
assert.match(values.pairs, /^(?:[1-9]|10)$/, 'expected 1 to 10 pairs')
assert.match(values['beta-commit'] ?? '', /^[a-f0-9]{40}$/, 'supply the pinned beta source SHA')
const stream = values.dense ? denseStream : normalStream
const targetPairs = Number(values.pairs)
const appearance = values.appearance && JSON.parse(values.appearance)
const diagnostic = values['background-diagnostic']
// Every optional route except --dense brings its own steps and evidence.
const ownRoute = values.everyday || values.panes || values.history || values.preview
const framesOnly = values['frame-diagnostic']
const appendFrames = values['with-frame-diagnostic']
assert.ok(!(appendFrames && framesOnly), 'choose one callback mode')
assert.ok(
  !(framesOnly || appendFrames) || (!diagnostic && !ownRoute),
  'callback diagnostics require the foreground stream route'
)
assert.ok(!(values.everyday && diagnostic), '--everyday needs the foreground')
assert.ok(!values.hidden || (values.preview && !diagnostic), '--hidden requires foreground --preview')
const report = (pairs) => {
  const result = summarize(pairs)
  if (values.hidden) result.hidden = hiddenSummary(pairs, summarize)
  return result
}
if (values.profile) {
  assert.ok(
    !diagnostic && !framesOnly && !appendFrames && !ownRoute,
    'Time Profiler requires a separate foreground stream run'
  )
}
const stage = await realpath(values.stage)
const candidate = await realpath(values.candidate)
const generator = await realpath(values.generator)
const { identity } = await readMeasureStage(stage)
assert.equal(identity.source.commit, values['beta-commit'])
assert.equal(identity.source.uncommittedFiles, 0, 'the beta measurement stage must come from clean source')
assert.equal(identity.sourceChangedDuringBuild, false)
assert.equal(identity.frontend.VITE_BYTEBITE_CODE_ACCEPTANCE, '1')
assert.ok(identity.features['bytebite-code-desktop'].includes('acceptance'))
assert.equal(identity.platform, process.platform)
assert.equal(identity.arch, arch())
assert.ok(['release', 'native-release'].includes(basename(dirname(candidate))), 'candidate must be a release build')
assert.equal(basename(candidate), 'bytebite-code-native')
assert.equal(basename(generator), 'bytebite-code-measure-store')
assert.equal(basename(dirname(generator)), 'release')
assert.ok((await readFile(candidate)).includes(protocol), 'candidate must be the release driver')
const expected = new Map(identity.stage.binaries.map((b) => [basename(b.staged), b.sha256]))
for (const binary of [candidate, generator]) expected.set(basename(binary), await fileSha256(binary))
const busy = await busyWebdriverPorts()
if (busy.length) throw new Error(describeBusyPorts(busy))
const runnerSource = sourceIdentity()
const binaries = ['bytebite-code-desktop', 'bytebite-code-launcher', 'bytebite-code-scripted-codex']
const local = await stageProcesses(
  [...binaries.map((name) => join(stage, 'bin', name)), candidate, generator],
  expected
)
const scratch = local.root
const root = join(scratch, 'trial')
const workspace = join(root, 'workspace')
const control = join(root, 'control')
const pristine = join(scratch, 'seed')
const command = (cmd, args) => execFileSync(cmd, args, { encoding: 'utf8', timeout: 60000 }).trim()
const route = values.everyday
  ? everydayRoute
  : values.history
    ? historyRoute
    : values.panes
      ? paneRoute
      : values.preview
        ? previewRoute
        : baseline
const longConversation = values.history || values.everyday
const spec = longConversation ? STORES.stream2000 : STORES.sessions10x

async function prepare(client, digest) {
  await mkdir(join(workspace, '.codex'), { recursive: true })
  await writeFile(join(workspace, 'fixture.txt'), 'BYTEBITE_CODE fixture 42\n')
  await mkdir(control)
  if (values.preview) await preparePreview(control, workspace)
  else if (values.everyday) await prepareEveryday(control)
  else if (!values.history) {
    if (values.panes) await preparePanes(control)
    else await writeFile(join(control, 'measure-stream.json'), JSON.stringify(stream))
    await writeFile(join(control, 'interrupt-terminal'), 'ready\n')
  }
  const store = join(root, 'store')
  // Fresh inodes, shared data blocks until the first write on APFS.
  await cp(pristine, store, { recursive: true, mode: constants.COPYFILE_FICLONE })
  await chmod(store, 0o700)
  assert.equal(await fileSha256(join(store, 'history.sqlite3')), digest)
  if (client === 'gpui') {
    await writeFile(join(store, '.bytebite-native-acceptance.lock'), '', { flag: 'wx', mode: 0o600 })
  }
  // Keep HOME, system preferences and Codex files disposable for both hosts.
  const home = join(root, 'home')
  await mkdir(home, { mode: 0o700 })
  Object.assign(process.env, { HOME: home, CFFIXED_USER_HOME: home, TMPDIR: scratch + '/' })
}

async function run() {
  const machine = {
    platform: process.platform,
    arch: arch(),
    os: release(),
    node: process.version,
    macos: command('/usr/bin/sw_vers', ['-productVersion']),
    model: command('/usr/sbin/sysctl', ['-n', 'hw.model']),
    cpu: cpus()[0].model,
    threads: cpus().length,
    memoryBytes: totalmem()
  }
  const counter = await compileCounters(scratch)
  for (const key of Object.keys(process.env)) {
    if (/^(BYTEBITE_CODE_|CODEX_|CLAUDE_|ANTHROPIC_|OPENAI_|OPENCODE_|DYLD_|WDIO_)/.test(key)) delete process.env[key]
  }
  process.env.WDIO_LOG_PATH = join(scratch, 'webdriver.log')
  const service = await import('@wdio/tauri-service')
  await mkdir(workspace, { recursive: true })
  const generated = JSON.parse(
    command(
      join(local.bin, basename(generator)),
      [
        '--out',
        pristine,
        '--workspace',
        workspace,
        '--sessions',
        spec.sessions,
        '--turns',
        spec.turns,
        '--items',
        spec.items,
        '--text-bytes',
        spec.textBytes,
        '--seed',
        spec.seed
      ].map(String)
    )
  )
  assert.equal(generated.sessions, spec.sessions)
  assert.equal(generated.turns, spec.sessions * spec.turns)
  assert.equal(generated.items, spec.sessions * spec.turns * spec.items)
  if (values.everyday) await counter.prepareHold()
  const seed = longConversation ? await historySeed(join(pristine, 'history.sqlite3')) : undefined
  if (appearance) {
    const db = new DatabaseSync(join(pristine, 'history.sqlite3'))
    db.prepare(
      'INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value'
    ).run('appearance', JSON.stringify(appearance))
    db.exec('PRAGMA wal_checkpoint(TRUNCATE)')
    db.close()
  }
  const digest = await fileSha256(join(pristine, 'history.sqlite3'))
  // Both routes use private clones of one immutable generated input.
  // Each writes its own manifest and summary. They share no app process.
  const trial = { machine, counter, service, generated, seed, digest }
  await measure(trial, framesOnly)
  if (appendFrames) await measure(trial, true)
}

async function measure({ machine, counter, service, generated, seed, digest }, frameDiagnostic) {
  const output = resolve('artifacts/native-rust', new Date().toISOString().replaceAll(':', '-'))
  const save = (path, data) => writeFile(join(output, path), JSON.stringify(data, null, 2) + '\n')
  await mkdir(output, { recursive: true })
  console.log('Evidence', output)
  await save('run.json', {
    createdAt: new Date().toISOString(),
    machine,
    targetPairs: values.profile ? 0 : targetPairs,
    profile: values.profile,
    first: values.first,
    frameDiagnostic,
    runnerSource,
    identity,
    diagnostic,
    measureHidden: values.hidden,
    stagedBinaries: local.binaries,
    protocol,
    route,
    stream: route === baseline ? stream : undefined,
    store: { spec, generated, sha256: digest },
    appearance: appearance ?? 'default',
    cachePolicy: 'Fresh process and store copy per run. OS caches not flushed.',
    candidateSource: 'Runner checkout at measurement time. Build provenance must be verified separately.'
  })
  // Recording changes the workload. Never include this run in a pair.
  if (values.profile) {
    await prepare('gpui', digest)
    const binary = join(local.bin, 'bytebite-code-native')
    const record = { client: 'gpui', route, stream, binary, samples: [], sampleErrors: [], marks: [] }
    try {
      await gpui({ binary, root, counter, record, trace: join(output, 'window.trace') })
      await verifyPeer(root, record)
    } finally {
      await save('profile.json', record)
    }
    return
  }
  const pairs = []
  for (let number = 1; number <= targetPairs; number++) {
    const betaFirst = (number % 2 === 1) === (values.first === 'tauri')
    const order = betaFirst ? ['tauri', 'gpui'] : ['gpui', 'tauri']
    const pair = { number, order }
    pairs.push(pair)
    for (const client of order) {
      await prepare(client, digest)
      const binary = join(local.bin, client === 'tauri' ? binaries[0] : basename(candidate))
      const record = {
        number,
        client,
        route,
        stream: route === baseline ? stream : undefined,
        historySeed: seed,
        binary,
        diagnostic,
        measureHidden: values.hidden,
        loadAverage: loadavg(),
        frameDiagnostic,
        startedAt: new Date().toISOString(),
        samples: [],
        sampleErrors: [],
        marks: [],
        status: 'failed'
      }
      pair[client] = record
      console.log('Pair', number, client)
      try {
        const workload = client === 'tauri' ? tauri : gpui
        await workload({ binary, root, scratch, service, counter, record })
        await verifyPeer(root, record)
        if (values.everyday) analyzeEveryday(record)
        else analyze(record)
        if (values.hidden) analyzeHidden(record)
      } catch (error) {
        record.status = 'failed'
        record.error = error.stack ?? String(error)
        console.error(record.error)
      } finally {
        await save(number + '-' + client + '.json', record)
        await save('summary.json', report(pairs))
      }
      if (record.status === 'failed') throw new Error('Failed run; stopping before another launch')
      console.log(record.status, record.reasons)
      await rm(root, { recursive: true })
    }
  }
  const summary = report(pairs)
  if (values.hidden) {
    console.log('Matched app-hidden pairs', summary.hidden.counts.matched, 'of', targetPairs)
    if (summary.hidden.counts.matched !== targetPairs) process.exitCode = 2
  }
  await save('summary.json', summary)
  console.log('Matched pairs', summary.counts.matched, 'of', targetPairs)
  const losses = Object.entries(summary.metrics).filter(
    ([key, { verdict }]) => key.startsWith('app.') && verdict && !['win', 'tie'].includes(verdict)
  )
  for (const [key, { verdict, beta, candidate }] of losses)
    console.log(verdict.padEnd(15), key.padEnd(48), beta.median.toPrecision(3), candidate.median.toPrecision(3))
  if (frameDiagnostic) {
    assert.equal(summary.counts.matched, 0, 'diagnostic frames cannot score as resource runs')
    for (const pair of pairs) {
      for (const client of pair.order) {
        const record = pair[client]
        console.log(pair.number, client, record.cadence, record.launchEvidence)
        if (
          record.cadence?.status !== 'diagnostic' ||
          record.launchEvidence?.status !== 'diagnostic' ||
          record.reasons.length !== 1
        )
          process.exitCode = 2
      }
      if (JSON.stringify(pair.tauri.conditions) !== JSON.stringify(pair.gpui.conditions)) process.exitCode = 2
    }
  } else if (diagnostic) {
    assert.equal(summary.counts.matched, 0, 'background runs must never enter a paired score')
    console.log('Background diagnostic only. See individual raw records for process counts and footprint.')
  } else if (summary.counts.matched !== targetPairs) process.exitCode = 2
}

try {
  await run()
} finally {
  await cleanupStage(local)
}
