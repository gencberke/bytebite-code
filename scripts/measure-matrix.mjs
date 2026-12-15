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
import { arch, cpus, homedir, loadavg, release, totalmem } from 'node:os'
import { join, resolve } from 'node:path'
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
import { sourceIdentity } from './source-identity.mjs'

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
    process.exit(0)
  }
  console.log(`Comparing ${dirA} -> ${dirB}`)
  for (const line of comparisonHeader(baseline, candidate)) console.log(line)
  console.log('')
  for (const row of rows) {
    const sign = row.delta >= 0 ? '+' : ''
    const pct = row.pct === null ? '' : ` (${sign}${row.pct.toFixed(1)}%)`
    console.log(
      `${row.caseId.padEnd(24)} ${row.metric.padEnd(46)} ${row.before.toFixed(2)} -> ${row.after.toFixed(2)}  ${sign}${row.delta.toFixed(2)}${pct}`
    )
  }
  process.exit(0)
}

if (options.dryRun) {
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

const baseEnv = {
  ...process.env,
  PATH: `${homedir()}/.cargo/bin:${process.env.PATH}`
}

// Optional release measurement rebuild before running the matrix.
if (options.build) {
  console.log('Building and staging release measurement binary...')
  const build = spawnSync('pnpm', ['native:build', '--release', '--stage', '--measure'], {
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

let anyFailed = false
for (const entry of options.selected) {
  console.log(`\n=== Matrix case: ${entry.id} (${entry.description}) ===`)
  const beforeDirs = await existingMeasureDirs()
  const caseEnv = {
    ...baseEnv,
    ...entry.env,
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
  const runDir = created.length ? join(measureRoot, created.at(-1)) : null

  let metrics = {}
  // The build the workload actually ran, which can be older than this checkout.
  let measured = null
  let status = child.status === 0 ? 'passed' : 'failed'
  let error = child.status === 0 ? null : `native-measure exited with code ${child.status}`

  if (runDir) {
    try {
      const workloadRecord = JSON.parse(await readFile(join(runDir, `${entry.workload}.json`), 'utf8'))
      measured = workloadRecord.identity ?? null
      const passedRuns = (workloadRecord.runs ?? []).filter((r) => r.status === 'passed')
      if (!passedRuns.length) {
        status = 'failed'
        error = workloadRecord.runs?.[0]?.error ?? error ?? 'No passed runs'
      } else {
        // Compute median per metric across runs for this case.
        const byKey = new Map()
        for (const r of passedRuns) {
          for (const [k, v] of Object.entries(r.metrics ?? {})) {
            if (!Number.isFinite(v)) continue
            if (!byKey.has(k)) byKey.set(k, [])
            byKey.get(k).push(v)
          }
        }
        for (const [k, list] of byKey) {
          list.sort((a, b) => a - b)
          const mid = Math.floor(list.length / 2)
          metrics[k] = list.length % 2 ? list[mid] : (list[mid - 1] + list[mid]) / 2
        }
      }
    } catch (readError) {
      status = 'failed'
      error = readError.message
    }
  }
  if (status !== 'passed') anyFailed = true

  matrix.cases.push({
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
  })

  // Flush after each case so partial results survive interrupts.
  await writeFile(join(outDir, 'matrix.json'), JSON.stringify(matrix, null, 2))
}

const report = formatMatrixReport(matrix)
await writeFile(join(outDir, 'report.md'), report)
console.log(`\n${report}`)
console.log(`Matrix artifacts: ${outDir}`)
process.exit(anyFailed ? 1 : 0)
