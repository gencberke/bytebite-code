import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { test } from 'node:test'
import { deviceEnergy } from '../native/measurement-macos.mjs'
import { parseMeasureArguments, readMeasureStage } from '../../scripts/measurement-arguments.mjs'
import { formatSummary, stats, summarize } from '../../scripts/measurement-summary.mjs'
import { executableName } from '../../scripts/toolchain.mjs'

const workloads = ['startup', 'send', 'controls']

test('documented measurement invocations are accepted', () => {
  assert.deepEqual(parseMeasureArguments([], workloads), { workloads, runs: 1, summary: undefined })
  assert.deepEqual(parseMeasureArguments(['--workload', 'send', '--runs', '5'], workloads), {
    workloads: ['send'],
    runs: 5,
    summary: undefined
  })
  assert.equal(parseMeasureArguments(['--summary', 'artifacts/measure/x'], workloads).summary, 'artifacts/measure/x')
})

test('unknown, merged, repeated or out-of-range arguments are refused by name', () => {
  assert.throws(() => parseMeasureArguments(['--workloads', 'send'], workloads), /Unknown argument '--workloads'/)
  assert.throws(() => parseMeasureArguments(['--workload send'], workloads), /Unknown argument '--workload send'/)
  assert.throws(() => parseMeasureArguments(['--workload'], workloads), /--workload needs a value$/)
  assert.throws(() => parseMeasureArguments(['--workload', '--runs'], workloads), /needs a value, not '--runs'/)
  assert.throws(() => parseMeasureArguments(['--workload', 'paint'], workloads), /Unknown workload 'paint'/)
  assert.throws(() => parseMeasureArguments(['--runs', '0'], workloads), /--runs needs a whole number/)
  assert.throws(() => parseMeasureArguments(['--runs', '2.5'], workloads), /--runs needs a whole number/)
  assert.throws(() => parseMeasureArguments(['--runs', '1', '--runs', '2'], workloads), /given more than once/)
  assert.throws(() => parseMeasureArguments(['--summary', 'x', '--runs', '2'], workloads), /takes no other argument/)
})

function stage(identity, binaryBytes = 'host') {
  const root = mkdtempSync(join(tmpdir(), 'bytebite-code-measure-stage-'))
  mkdirSync(join(root, 'bin'))
  const staged = join(root, 'bin', executableName('bytebite-code-desktop'))
  writeFileSync(staged, binaryBytes)
  const sha256 = createHash('sha256').update('host').digest('hex')
  writeFileSync(join(root, 'identity.json'), JSON.stringify({ stage: { binaries: [{ staged, sha256 }] }, ...identity }))
  return root
}

test('only a staged release build with the measure feature and matching hashes is used', async () => {
  const measured = { profile: 'release', features: { 'bytebite-code-desktop': ['acceptance', 'measure'] } }
  const roots = [
    stage(measured),
    stage({ ...measured, profile: 'debug' }),
    stage({ ...measured, features: { 'bytebite-code-desktop': ['acceptance'] } }),
    stage(measured, 'rebuilt host')
  ]
  try {
    assert.equal(
      (await readMeasureStage(roots[0])).host,
      join(roots[0], 'bin', executableName('bytebite-code-desktop'))
    )
    await assert.rejects(readMeasureStage(roots[1]), /debug build; measurements need the release profile/)
    await assert.rejects(readMeasureStage(roots[2]), /lacks the host's measure feature/)
    await assert.rejects(readMeasureStage(roots[3]), /differs from its identity record/)
    await assert.rejects(readMeasureStage(join(roots[0], 'missing')), /no readable identity.json/)
  } finally {
    for (const root of roots) rmSync(root, { recursive: true, force: true })
  }
})

test('the summary gives median and range per budget, leaves failed runs out and ranks parts', () => {
  assert.deepEqual(stats([30, 10, 20, 40]), { n: 4, median: 25, min: 10, max: 40 })
  const record = {
    workload: 'controls',
    parts: ['^controls\\.[\\w.]+\\.clickToDurableMs$'],
    runs: [
      {
        run: 1,
        status: 'passed',
        metrics: { 'controls.stop.clickToShownMs': 80, 'controls.stop.clickToDurableMs': 60 }
      },
      {
        run: 2,
        status: 'passed',
        metrics: { 'controls.stop.clickToShownMs': 120, 'controls.stop.clickToDurableMs': 70 }
      },
      { run: 3, status: 'failed', error: 'window closed', metrics: { 'controls.stop.clickToShownMs': 9000 } }
    ]
  }
  const summary = summarize([record])
  const controls = summary.budgets.find((budget) => budget.what.startsWith('Stop or an answer'))
  assert.deepEqual(controls.measured, [
    {
      workload: 'controls',
      metric: 'controls.stop.clickToShownMs',
      n: 2,
      median: 100,
      min: 80,
      max: 120,
      verdict: 'mixed'
    }
  ])
  assert.deepEqual(
    summary.parts.map((row) => [row.metric, row.median]),
    [['controls.stop.clickToDurableMs', 65]]
  )
  assert.deepEqual(summary.failures, [{ workload: 'controls', run: 3, error: 'window closed' }])
  assert.match(formatSummary(summary), /smoke numbers, not a baseline/)
})

test('the runner refuses a merged argument before it reads any stage', () => {
  const directory = mkdtempSync(join(tmpdir(), 'bytebite-code-measure-arguments-'))
  try {
    const result = spawnSync(process.execPath, [resolve('scripts/native-measure.mjs'), '--workload startup'], {
      cwd: directory,
      encoding: 'utf8',
      timeout: 30_000
    })
    assert.equal(result.status, 2)
    assert.match(result.stderr, /Unknown argument '--workload startup'/)
    assert.match(result.stderr, /Usage: pnpm native:measure/)
  } finally {
    rmSync(directory, { recursive: true, force: true })
  }
})

test('system energy weights irregular power samples by their duration and rejects interrupted readings', () => {
  const readings = [
    { elapsedMs: 0, deviceSystemWatts: 2 },
    { elapsedMs: 500, counters: { deviceSystemWatts: 6 } },
    { elapsedMs: 2000, deviceSystemWatts: 10 }
  ]
  assert.deepEqual(deviceEnergy(readings), { deviceEnergyJ: 14, deviceMeanWatts: 7 })
  assert.deepEqual(deviceEnergy([readings[0]]), {})
  assert.deepEqual(deviceEnergy([readings[0], { elapsedMs: 500 }, readings[2]]), {})
  assert.deepEqual(deviceEnergy([readings[1], readings[0]]), {})
})
