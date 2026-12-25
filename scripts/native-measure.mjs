// GEN-62 measurement runs on the staged release measurement build. This is not
// behavior acceptance: it records numbers against the budgets, on generated
// stores and scripted providers only, and never builds or restages the host.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { cp, lstat, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { arch, cpus, loadavg, release, totalmem } from 'node:os'
import { join, resolve } from 'node:path'
import { measureUsage, parseMeasureArguments, readMeasureStage } from './measurement-arguments.mjs'
import { formatSummary, readRun, summarize } from './measurement-summary.mjs'
import { sourceIdentity } from './source-identity.mjs'
import { runTool, toolEnvironment } from './toolchain.mjs'
import { busyWebdriverPorts, describeBusyPorts } from '../tests/native/webdriver-ports.mjs'
import { STORES, WORKLOADS, WORKLOAD_IDS } from '../tests/native/measurement-workloads.mjs'

let options
try {
  options = parseMeasureArguments(process.argv.slice(2), WORKLOAD_IDS)
} catch (error) {
  console.error(`${error.message}\n${measureUsage(WORKLOAD_IDS)}`)
  process.exit(2)
}

async function printSummary(directory) {
  const records = await readRun(directory)
  if (!records.length) throw new Error(`${directory} holds no workload records`)
  const summary = summarize(records)
  await writeFile(join(directory, 'summary.json'), JSON.stringify(summary, null, 2))
  console.log(formatSummary(summary))
  console.log(`\nRecords: ${directory}`)
}

if (options.summary) {
  await printSummary(resolve(options.summary))
  process.exit(0)
}

const latest = resolve('artifacts/native-build/latest-stage.txt')
let stage
try {
  const root = process.env.BYTEBITE_CODE_MEASURE_STAGE || (await readFile(latest, 'utf8')).trim()
  stage = { root, ...(await readMeasureStage(root)) }
} catch (error) {
  console.error(
    `${error.code === 'ENOENT' ? `No staged build: ${latest} is missing` : error.message}\n` +
      'Build one with: pnpm native:build --release --stage --measure'
  )
  process.exit(2)
}
// Another native run (possibly in another checkout) holds the WebDriver ports: wait for it.
const busy = await busyWebdriverPorts()
if (busy.length) {
  console.error(`Measurement not started: ${describeBusyPorts(busy)}`)
  process.exit(1)
}

const env = toolEnvironment({ CARGO_TARGET_DIR: resolve('target/measure') })
const generatorArguments = [
  'build',
  '--release',
  '-p',
  'bytebite-code-engine',
  '--features',
  'measure',
  '--bin',
  'bytebite-code-measure-store'
]
console.log('Building the generated-store tool')
const build = runTool('cargo', generatorArguments, { stdio: 'inherit', env })
if (build.status !== 0) process.exit(build.status ?? 1)
const generator = resolve('target/measure/release/bytebite-code-measure-store')
const sha256 = async (path) =>
  createHash('sha256')
    .update(await readFile(path))
    .digest('hex')

const run = resolve('artifacts/measure', new Date().toISOString().replaceAll(':', '-'))
await mkdir(run, { recursive: true })
// Short private paths: the runtime's Unix sockets must fit macOS limits.
const scratch = await mkdtemp(join(process.platform === 'darwin' ? '/private/tmp' : '/tmp', 'bytebite-code-measure-'))
await mkdir(join(scratch, 'tmp'))
process.env.TMPDIR = `${join(scratch, 'tmp')}/`

const command = (file, args) => {
  try {
    return execFileSync(file, args, { encoding: 'utf8' }).trim()
  } catch {
    return null
  }
}
const machine = {
  platform: process.platform,
  arch: arch(),
  osRelease: release(),
  macos: command('/usr/bin/sw_vers', ['-productVersion']),
  model: command('/usr/sbin/sysctl', ['-n', 'hw.model']),
  cpu: cpus()[0]?.model,
  cpus: cpus().length,
  memoryBytes: totalmem(),
  node: process.version,
  // Other work on the machine shows here; a busy machine makes noisy numbers.
  loadAverageAtStart: loadavg()
}

const storeCache = new Map()
const fixtures = {
  // Disposable workspace folders; one Turn may be active per folder.
  async workspace(name = 'workspace') {
    const folder = join(scratch, name)
    await mkdir(join(folder, '.codex'), { recursive: true })
    await writeFile(join(folder, 'fixture.txt'), 'BYTEBITE_CODE fixture 42\n')
    return folder
  },
  async store(name) {
    if (!storeCache.has(name)) {
      const spec = STORES[name]
      const directory = join(scratch, 'stores', name)
      const args = [
        ...['--out', directory, '--workspace', await fixtures.workspace()],
        ...['--sessions', spec.sessions, '--turns', spec.turns, '--items', spec.items],
        ...['--text-bytes', spec.textBytes, '--seed', spec.seed]
      ]
      const output = execFileSync(generator, args.map(String), { encoding: 'utf8' })
      storeCache.set(name, { directory, spec, summary: JSON.parse(output) })
    }
    return storeCache.get(name)
  }
}

const record = {
  createdAt: new Date().toISOString(),
  purpose: 'GEN-62 measurement run; not evidence of behavior',
  stage: stage.root,
  identity: stage.identity,
  runnerSource: sourceIdentity(),
  storeGenerator: { binary: generator, sha256: await sha256(generator), command: ['cargo', ...generatorArguments] },
  machine,
  options: { workloads: options.workloads, runs: options.runs },
  // Measurement-only window conditions (GEN-228); each workload asserts and records what applied.
  conditions: Object.fromEntries(
    [
      'BYTEBITE_CODE_MEASURE_TRANSLUCENCY',
      'BYTEBITE_CODE_MEASURE_MODE',
      'BYTEBITE_CODE_MEASURE_MOTION',
      'BYTEBITE_CODE_MEASURE_SCENE',
      'BYTEBITE_CODE_MEASURE_BACKDROP',
      'BYTEBITE_CODE_MEASURE_WINDOW_MATERIAL',
      'BYTEBITE_CODE_MEASURE_WINDOW_SHADOW',
      'BYTEBITE_CODE_MEASURE_WINDOW_BACKGROUND',
      'BYTEBITE_CODE_MEASURE_WINDOW_OPAQUE',
      'BYTEBITE_CODE_MEASURE_PAGE',
      'BYTEBITE_CODE_MEASURE_FRAMES',
      'BYTEBITE_CODE_MEASURE_WINDOW_SIZE',
      'BYTEBITE_CODE_MEASURE_REPLY',
      'BYTEBITE_CODE_MEASURE_IDLE_SECONDS',
      'BYTEBITE_CODE_MEASURE_BRACKET_SECONDS',
      'BYTEBITE_CODE_MEASURE_WORKING_SECONDS'
    ]
      .filter((name) => process.env[name] !== undefined)
      .map((name) => [name, process.env[name]])
  )
}
await writeFile(join(run, 'run.json'), JSON.stringify(record, null, 2))

// WebDriver's own log goes to the run folder, not the console.
process.env.WDIO_LOG_PATH ??= join(run, 'webdriver.log')
const service = await import('@wdio/tauri-service')
let failed = false
for (const id of options.workloads) {
  const workload = WORKLOADS[id]
  const result = {
    workload: id,
    measures: workload.measures,
    parts: workload.parts.map((pattern) => pattern.source),
    identity: {
      stage: stage.root,
      source: stage.identity.source,
      // A build whose source changed while it compiled matches no single commit.
      sourceChangedDuringBuild: stage.identity.sourceChangedDuringBuild === true,
      profile: stage.identity.profile,
      features: stage.identity.features
    },
    machine,
    stores: {},
    runs: []
  }
  for (let index = 1; index <= options.runs; index++) {
    console.log(`Measuring ${id}, run ${index} of ${options.runs}`)
    const started = Date.now()
    const entry = {
      run: index,
      // The OS file cache is never flushed: the first run of a workload is the
      // first launch in this series, later runs are warm.
      condition: index === 1 ? 'first in series (OS caches not flushed)' : 'warm',
      loadAverage: loadavg(),
      startedAt: new Date(started).toISOString()
    }
    try {
      const root = join(scratch, 'windows', `${id}-${index}`)
      await mkdir(root, { recursive: true })
      const { metrics, raw } = await workload.run({ service, binary: stage.host, root, fixtures, index })
      Object.assign(entry, { status: 'passed', metrics, raw })
    } catch (error) {
      failed = true
      console.error(error)
      Object.assign(entry, { status: 'failed', error: error.stack ?? String(error) })
    }
    entry.durationMs = Date.now() - started
    result.runs.push(entry)
    // Keep each window's logs, screenshots and peer journal; not its store copy or sockets.
    await cp(join(scratch, 'windows', `${id}-${index}`), join(run, 'windows', `${id}-${index}`), {
      recursive: true,
      filter: async (source) => !/\/store(\/|$)/.test(source) && !(await lstat(source)).isSocket()
    }).catch((error) => console.error(`Could not keep the window records of ${id} run ${index}`, error))
  }
  for (const name of workload.stores) {
    const store = storeCache.get(name)
    if (store) result.stores[name] = { spec: store.spec, summary: store.summary }
  }
  await writeFile(join(run, `${id}.json`), JSON.stringify(result, null, 2))
}
await rm(scratch, { recursive: true, force: true })
await printSummary(run)
process.exit(failed ? 1 : 0)
