#!/usr/bin/env node
/**
 * Permanent, dynamic performance & ablation matrix runner for ByteBite Code.
 *
 * Wraps `scripts/native-measure.mjs` so every case runs on the real staged
 * release measurement build, checks desktop noise upfront, executes selected
 * groups/tags/cases, and produces a unified comparison report under
 * `artifacts/measure-matrix/<timestamp>/`.
 *
 * See `scripts/measure-matrix-lib.mjs` to add, edit, or retire cases.
 */
import { execFileSync, spawnSync } from 'node:child_process'
import { mkdir, readdir, readFile, writeFile } from 'node:fs/promises'
import { arch, cpus, loadavg, release, totalmem } from 'node:os'
import { join, resolve } from 'node:path'
import { isDeepStrictEqual } from 'node:util'
import {
  comparisonHeader,
  MATRIX_CASES,
  MATRIX_GROUPS,
  MATRIX_TAGS,
  MATRIX_USAGE,
  compareMatrices,
  detectDesktopNoise,
  formatMatrixReport,
  parseMatrixArguments
} from './measure-matrix-lib.mjs'
import { readMeasureStage } from './measurement-arguments.mjs'
import { pairedMetrics, pairOrder } from './measure-matrix-pairs.mjs'
import { stats } from './measurement-summary.mjs'
import { sourceIdentity } from './source-identity.mjs'
import { runTool, toolEnvironment } from './toolchain.mjs'

let options
try {
  options = parseMatrixArguments(process.argv.slice(2))
} catch (error) {
  console.error(`${error.message}\n\n${MATRIX_USAGE}`)
  process.exit(2)
}

if (options.list) {
  console.log(`Groups: all, ${MATRIX_GROUPS.join(', ')}`)
  console.log(`Tags:   ${MATRIX_TAGS.join(', ')}\n`)
  for (const entry of MATRIX_CASES) {
    const status = entry.enabled === false ? ' [disabled]' : ''
    console.log(`- ${entry.id}${status} (${entry.group}; workload=${entry.workload}; tags=${entry.tags.join(',')})`)
    console.log(`    ${entry.description}`)
    const envPairs = Object.entries(entry.env ?? {})
      .map(([k, v]) => `${k}=${v}`)
      .join(' ')
    if (envPairs) console.log(`    env: ${envPairs}`)
  }
  process.exit(0)
}

if (options.compare) {
  const [dirA, dirB] = options.compare.map((p) => resolve(p))
  const loadMatrix = async (dir) => JSON.parse(await readFile(join(dir, 'matrix.json'), 'utf8'))
  const [baseline, candidate] = await Promise.all([loadMatrix(dirA), loadMatrix(dirB)])
  const rows = compareMatrices(baseline, candidate)
  if (!rows.length) {
    console.log('No shared numeric metrics found between the two matrix runs.')
    process.exit(1)
  }
  console.log(`Comparing ${dirA} -> ${dirB}`)
  for (const line of comparisonHeader(baseline, candidate)) console.log(line)
  console.log('')
  for (const row of rows) {
    if (row.issue) {
      console.error(row.caseId, row.metric ?? '', row.issue)
      continue
    }
    const sign = row.delta >= 0 ? '+' : ''
    const pct = row.pct === null ? '' : ` (${sign}${row.pct.toFixed(1)}%)`
    console.log(
      `${row.caseId.padEnd(24)} ${row.metric.padEnd(46)} ${row.before.toFixed(2)} -> ${row.after.toFixed(2)}  ${sign}${row.delta.toFixed(2)}${pct}`
    )
  }
  process.exit(rows.some((r) => r.issue) ? 1 : 0)
}

if (options.dryRun) {
  if (options.paired) console.log('Independent launch pairs:', pairOrder.join(' '), options.paired)
  console.log(`Dry run (${options.selected.length} case(s), runs=${options.runs}, build=${options.build}):`)
  for (const entry of options.selected) {
    const env = {
      ...entry.env,
      ...(options.idleSeconds && entry.workload === 'idle-window'
        ? { BYTEBITE_CODE_MEASURE_IDLE_SECONDS: String(options.idleSeconds) }
        : {}),
      ...(options.bracketSeconds && entry.workload === 'idle-window'
        ? { BYTEBITE_CODE_MEASURE_BRACKET_SECONDS: String(options.bracketSeconds) }
        : {})
    }
    console.log(`- ${entry.id} -> workload=${entry.workload} env=${JSON.stringify(env)}`)
  }
  process.exit(0)
}

const baseEnv = toolEnvironment()

// Optional release measurement rebuild before running the matrix.
if (options.build) {
  console.log('Building and staging release measurement binary...')
  const build = runTool('pnpm', ['native:build', '--release', '--stage', '--measure'], {
    stdio: 'inherit',
    env: baseEnv
  })
  if (build.status !== 0) process.exit(build.status ?? 1)
}

const command = (file, args) => {
  try {
    return execFileSync(file, args, { encoding: 'utf8' }).trim()
  } catch {
    return null
  }
}

const psSnapshot = command('/bin/ps', ['-axo', 'pid=,pcpu=,comm=']) ?? ''
const noise = detectDesktopNoise(psSnapshot)
if (!noise.clean) {
  console.warn('\nWARNING: Desktop noise detected before measurement run:')
  for (const c of noise.contaminants) console.warn(`  - Contaminant: ${c.name} (pid ${c.pid}, ${c.cpu}% CPU)`)
  for (const h of noise.heavy) console.warn(`  - Heavy process: ${h.name} (pid ${h.pid}, ${h.cpu}% CPU)`)
  console.warn('Results will be recorded with noise metadata.\n')
}

const measureRoot = resolve('artifacts/measure')
const existingMeasureDirs = async () => {
  try {
    return new Set(await readdir(measureRoot))
  } catch {
    return new Set()
  }
}

const outDir = resolve('artifacts/measure-matrix', new Date().toISOString().replaceAll(':', '-'))
await mkdir(outDir, { recursive: true })

const matrix = {
  createdAt: new Date().toISOString(),
  source: sourceIdentity(),
  machine: {
    platform: process.platform,
    arch: arch(),
    osRelease: release(),
    macos: command('/usr/bin/sw_vers', ['-productVersion']),
    model: command('/usr/sbin/sysctl', ['-n', 'hw.model']),
    cpu: cpus()[0]?.model,
    cpus: cpus().length,
    memoryBytes: totalmem(),
    loadAverageAtStart: loadavg()
  },
  options: {
    runs: options.runs,
    idleSeconds: options.idleSeconds ?? null,
    bracketSeconds: options.bracketSeconds ?? null,
    cases: options.selected.map((c) => c.id)
  },
  noise,
  cases: []
}

async function runCase(entry, stage) {
  console.log(`\n=== Matrix case: ${entry.id} (${entry.description}) ===`)
  const beforeDirs = await existingMeasureDirs()
  const caseEnv = {
    ...baseEnv,
    ...entry.env,
    BYTEBITE_CODE_MEASURE_STAGE: stage,
    ...(options.idleSeconds && entry.workload === 'idle-window'
      ? { BYTEBITE_CODE_MEASURE_IDLE_SECONDS: String(options.idleSeconds) }
      : {}),
    ...(options.bracketSeconds && entry.workload === 'idle-window'
      ? { BYTEBITE_CODE_MEASURE_BRACKET_SECONDS: String(options.bracketSeconds) }
      : {})
  }
  const started = Date.now()
  const child = spawnSync(
    process.execPath,
    [resolve('scripts/native-measure.mjs'), '--workload', entry.workload, '--runs', String(options.runs)],
    { stdio: 'inherit', env: caseEnv }
  )
  const durationMs = Date.now() - started
  const afterDirs = await existingMeasureDirs()
  const created = [...afterDirs].filter((name) => !beforeDirs.has(name)).sort()
  const runDir = created.length === 1 ? join(measureRoot, created.at(-1)) : null

  const metrics = {}
  const incompleteMetrics = []
  let conditions
  // The build the workload actually ran, which can be older than this checkout.
  let measured = null
  let status = child.status === 0 ? 'passed' : 'failed'
  let error = child.status === 0 ? null : `native-measure exited with code ${child.status}`

  if (runDir) {
    try {
      const workloadRecord = JSON.parse(await readFile(join(runDir, `${entry.workload}.json`), 'utf8'))
      measured = workloadRecord.identity ?? null
      const { runs } = workloadRecord
      if (runs.length !== options.runs || runs.some((r) => r.status !== 'passed'))
        throw new Error(runs.find((r) => r.error)?.error ?? 'Incomplete run series')
      const meta = JSON.parse(await readFile(join(runDir, 'run.json'), 'utf8'))
      conditions = { env: meta.conditions }
      if (stage && (meta.stage !== stage || measured.stage !== stage)) throw new Error('Measured an unexpected stage')
      if (entry.workload === 'sidebar') {
        conditions.generator = meta.storeGenerator.sha256
        const profiles = runs.map(({ raw }) => ({
          power: raw.powerSource,
          appearance: raw.appearance.requested,
          displays: raw.phases.map(({ state }) => [state.width, state.height, state.dpr]),
          store: workloadRecord.stores.sessions10x.spec
        }))
        if (profiles.some((p) => JSON.stringify(p) !== JSON.stringify(profiles[0])))
          throw new Error('Sidebar conditions changed')
        conditions.profile = profiles[0]
      }
      for (const key of new Set(runs.flatMap((r) => Object.keys(r.metrics)))) {
        const values = stats(runs.map((r) => r.metrics[key]))
        if (values.n !== runs.length) {
          if (entry.workload === 'sidebar') throw new Error('Missing sidebar metric ' + key)
          incompleteMetrics.push(key)
        }
        if (values.n) metrics[key] = values.median
      }
      if (entry.workload === 'sidebar' && measured?.sourceChangedDuringBuild !== false)
        throw new Error('Missing or unstable sidebar identity')
      if (!Object.keys(metrics).length) throw new Error('No numeric measurements')
    } catch (readError) {
      status = 'failed'
      error = readError.message
    }
  }
  if (!runDir) {
    status = 'failed'
    error = 'No unique measurement directory'
  }
  return {
    conditions,
    incompleteMetrics,
    id: entry.id,
    group: entry.group,
    tags: entry.tags,
    workload: entry.workload,
    description: entry.description,
    env: entry.env ?? {},
    status,
    error,
    durationMs,
    measureRunDir: runDir,
    measured,
    metrics
  }
}

if (options.paired) {
  const stages = options.paired.map((dir) => resolve(dir))
  const pins = await Promise.all(stages.map(async (dir) => (await readMeasureStage(dir)).identity))
  if (pins.some((p) => p.sourceChangedDuringBuild !== false || !p.source?.commit))
    throw new Error('Unstable or missing stage source')
  const series = { ...matrix, stages, pins, order: pairOrder, runs: [] }
  const save = () => writeFile(join(outDir, 'pairs.json'), JSON.stringify(series, null, 2))
  console.log('Pair evidence:', outDir)
  for (const side of pairOrder.join('')) {
    const i = side === 'A' ? 0 : 1
    const pinned = (await readMeasureStage(stages[i])).identity
    if (JSON.stringify(pinned) !== JSON.stringify(pins[i])) throw new Error('Pinned stage changed')
    const result = await runCase(options.selected[0], stages[i])
    series.runs.push({ ...result, side })
    await save()
    if (result.status !== 'passed') throw new Error(result.error)
    if (JSON.stringify(result.measured.source) !== JSON.stringify(pins[i].source))
      throw new Error('Measured source differs from the pinned stage')
    if (!isDeepStrictEqual(result.conditions, series.runs[0].conditions)) throw new Error('Pair conditions changed')
  }
  series.metrics = pairedMetrics(series.runs)
  await save()
  console.table(
    series.metrics.map(({ metric, min, median, max, noise, result }) => ({ metric, min, median, max, noise, result }))
  )
  process.exit(0)
}

let anyFailed = false
for (const entry of options.selected) {
  const result = await runCase(entry)
  if (result.status !== 'passed') anyFailed = true
  matrix.cases.push(result)
  // Flush after each case so partial results survive interrupts.
  await writeFile(join(outDir, 'matrix.json'), JSON.stringify(matrix, null, 2))
}

const report = formatMatrixReport(matrix)
await writeFile(join(outDir, 'report.md'), report)
console.log(`\n${report}`)
console.log(`Matrix artifacts: ${outDir}`)
process.exit(anyFailed ? 1 : 0)
