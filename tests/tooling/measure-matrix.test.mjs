import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  MATRIX_CASES,
  compareMatrices,
  detectDesktopNoise,
  comparisonHeader,
  formatMatrixReport,
  parseMatrixArguments
} from '../../scripts/measure-matrix-lib.mjs'

test('measure-matrix parses groups, tags, case lists, dry-run, list and compare strictly', () => {
  const all = parseMatrixArguments([])
  assert.equal(all.selected.length, MATRIX_CASES.filter((c) => c.enabled !== false).length)
  assert.equal(all.runs, 1)

  const appearance = parseMatrixArguments(['--group', 'appearance', '--runs', '3', '--idle-seconds', '20'])
  assert.ok(appearance.selected.length > 0 && appearance.selected.every((c) => c.group === 'appearance'))
  assert.equal(appearance.runs, 3)
  assert.equal(appearance.idleSeconds, 20)

  const picked = parseMatrixArguments(['--case', 'idle-off-full,markdown-panel-off', '--dry-run'])
  assert.deepEqual(
    picked.selected.map((c) => c.id),
    ['idle-off-full', 'markdown-panel-off']
  )
  assert.equal(picked.dryRun, true)

  const byTag = parseMatrixArguments(['--tag', 'translucency'])
  assert.ok(byTag.selected.length > 0 && byTag.selected.every((c) => c.tags.includes('translucency')))

  const listed = parseMatrixArguments(['--list'])
  assert.equal(listed.list, true)

  const cmp = parseMatrixArguments(['--compare', 'artifacts/a', 'artifacts/b'])
  assert.deepEqual(cmp.compare, ['artifacts/a', 'artifacts/b'])

  assert.throws(() => parseMatrixArguments(['--unknown']), /Unknown argument/)
  assert.throws(() => parseMatrixArguments(['--group appearance']), /Unknown argument/)
  assert.throws(() => parseMatrixArguments(['--group', 'nonexistent']), /Unknown group/)
  assert.throws(() => parseMatrixArguments(['--case', 'missing-case']), /Unknown case/)
  assert.throws(() => parseMatrixArguments(['--runs', '0']), /--runs needs/)
  assert.throws(() => parseMatrixArguments(['--compare', 'only-one']), /--compare needs two/)
  assert.throws(() => parseMatrixArguments(['--compare', 'a', 'b', '--build']), /cannot be combined/)
  assert.throws(() => parseMatrixArguments(['--list', '--group', 'appearance']), /--list takes no other/)
})

test('detectDesktopNoise flags screen capture, Computer Use and heavy unrelated processes', () => {
  const clean = detectDesktopNoise('100 12.0 /System/Library/WindowServer\n200 1.2 /usr/bin/bytebite-code-desktop\n')
  assert.equal(clean.clean, true)

  const noisy = detectDesktopNoise(
    [
      '101 2.0 /usr/libexec/replayd',
      '102 0.5 /Applications/SkyComputerUseService',
      '103 48.2 /Applications/Google Chrome Helper',
      '104 35.0 /System/Library/WindowServer'
    ].join('\n')
  )
  assert.equal(noisy.clean, false)
  assert.deepEqual(
    noisy.contaminants.map((c) => c.name),
    ['replayd', 'SkyComputerUseService']
  )
  assert.deepEqual(
    noisy.heavy.map((h) => h.name),
    ['Google Chrome Helper']
  )
})

test('compareMatrices and formatMatrixReport produce clear deltas and tables', () => {
  const runA = {
    createdAt: '2026-11-25T10:00:00Z',
    source: { commit: '11111111aaaa', uncommittedFiles: 0 },
    machine: { model: 'Mac14,2', macos: '27.2.1', cpus: 8 },
    noise: { clean: true, contaminants: [], heavy: [] },
    cases: [
      {
        id: 'idle-off-full',
        workload: 'idle-window',
        status: 'passed',
        metrics: {
          'idle.closedBefore.deviceGpuPercent': 2,
          'idle.closedAfter.deviceGpuPercent': 2,
          'idle.open.deviceGpuPercent': 3,
          'idle.delta.deviceGpuPercent': 1,
          'idle.open.hostCpuMsPerSec': 10,
          'idle.open.hostIdleWakeupsPerSec': 8
        }
      }
    ]
  }
  const runB = {
    ...runA,
    cases: [
      {
        ...runA.cases[0],
        metrics: { ...runA.cases[0].metrics, 'idle.open.hostIdleWakeupsPerSec': 1 }
      }
    ]
  }
  const diffs = compareMatrices(runA, runB)
  const wakeDiff = diffs.find((d) => d.metric === 'idle.open.hostIdleWakeupsPerSec')
  assert.equal(wakeDiff.before, 8)
  assert.equal(wakeDiff.after, 1)
  assert.equal(wakeDiff.delta, -7)

  const md = formatMatrixReport(runB)
  assert.match(md, /`idle-off-full`/)
  assert.match(md, /2\.0% -> 3\.0% \(\+1\.0%\)/)
})

test('formatMatrixReport names the build each case measured and flags a stale or mixed stage', () => {
  const checkout = { commit: '22222222bbbb', uncommittedFiles: 0, uncommittedSha256: 'x' }
  const old = { commit: '11111111aaaa', uncommittedFiles: 3, uncommittedSha256: 'y' }
  const base = {
    createdAt: '2026-11-26T01:00:00Z',
    source: checkout,
    machine: {},
    noise: { clean: true, contaminants: [], heavy: [] }
  }
  const run = (id, source) => ({ id, workload: 'short-reply', status: 'passed', metrics: {}, measured: { source } })

  const current = formatMatrixReport({ ...base, cases: [run('a', checkout)] })
  assert.match(current, /Measured build:\*\* `22222222`/)
  assert.doesNotMatch(current, /NOT the checkout|MIXED/)

  const stale = formatMatrixReport({ ...base, cases: [run('a', old)] })
  assert.match(stale, /Measured build:\*\* `11111111`.*NOT the checkout above/)

  const mixed = formatMatrixReport({ ...base, cases: [run('a', old), run('b', checkout)] })
  assert.match(mixed, /MIXED/)
})

test("a comparison names both sides' measured builds and warns about an unstable one", () => {
  const source = { commit: '33333333cccc', uncommittedFiles: 0, uncommittedSha256: 'z' }
  const matrix = (unstable) => ({
    source,
    cases: [{ id: 'a', metrics: {}, measured: { source, sourceChangedDuringBuild: unstable } }]
  })
  const [baseline, candidate] = comparisonHeader(matrix(false), matrix(true))
  assert.match(baseline, /^Baseline: `33333333`/)
  assert.doesNotMatch(baseline, /WARNING/)
  assert.match(candidate, /WARNING: source changed during the build/)
  assert.match(formatMatrixReport({ ...matrix(true), machine: {}, noise: { clean: true } }), /matches no single commit/)
})

test('a comparison tells apart same-commit builds, names mixed builds by case and flags unknown stability', () => {
  const edit = (digest) => ({ commit: '44444444dddd', uncommittedFiles: 2, uncommittedSha256: digest })
  const run = (id, source, flag) => ({ id, metrics: {}, measured: { source, sourceChangedDuringBuild: flag } })
  const [baseline] = comparisonHeader(
    { source: edit('aaaa1111'), cases: [run('a', edit('aaaa1111'), false)] },
    { source: edit('bbbb2222'), cases: [] }
  )
  const [candidateLine] = comparisonHeader(
    { source: edit('bbbb2222'), cases: [run('a', edit('bbbb2222'), false)] },
    { source: edit('bbbb2222'), cases: [] }
  )
  assert.notEqual(baseline.replace('Baseline', ''), candidateLine.replace('Baseline', ''))
  assert.match(baseline, /digest aaaa1111/)

  const mixed = comparisonHeader(
    { source: edit('aaaa1111'), cases: [run('idle', edit('aaaa1111'), false), run('typing', edit('bbbb2222'), false)] },
    { source: edit('aaaa1111'), cases: [] }
  )
  assert.match(mixed[0], /WARNING: mixed builds/)
  assert.ok(mixed.some((line) => /digest aaaa1111\): idle$/.test(line)))
  assert.ok(mixed.some((line) => /digest bbbb2222\): typing$/.test(line)))

  const old = comparisonHeader(
    { source: edit('aaaa1111'), cases: [run('a', edit('aaaa1111'), undefined)] },
    { source: edit('aaaa1111'), cases: [] }
  )
  assert.match(old[0], /WARNING: build stability unknown/)
})

test('comparison names partial coverage instead of silently dropping unmatched measurements', () => {
  const sample = { id: 'sidebar', workload: 'sidebar', status: 'passed', metrics: { peak: 120, cpu: 25 } }
  const baseline = { cases: [sample, { ...sample, id: 'missing' }] }
  const candidate = {
    cases: [
      { ...sample, metrics: { peak: 90, tail: 5 } },
      { ...sample, id: 'added' }
    ]
  }
  const rows = compareMatrices(baseline, candidate)
  assert.equal(rows.find((r) => r.metric === 'peak').delta, -30)
  assert.deepEqual(
    rows
      .filter((r) => r.issue)
      .map((r) => r.metric ?? r.caseId)
      .sort(),
    ['added', 'cpu', 'missing', 'tail']
  )
  for (const changed of [
    { status: 'failed' },
    { workload: 'navigation' },
    { measured: { sourceChangedDuringBuild: true } },
    { env: { theme: 'light' } }
  ]) {
    const invalid = compareMatrices({ cases: [sample] }, { cases: [{ ...sample, ...changed }] })
    assert.ok(invalid.length && invalid.every((row) => row.issue))
  }
})

test('alternating paired comparison calibrates noise and rejects incomplete evidence', async () => {
  const { pairedMetrics, pairOrder } = await import('../../scripts/measure-matrix-pairs.mjs')
  const cli = parseMatrixArguments(['--case', 'sidebar-40', '--paired', 'a', 'b'])
  assert.deepEqual(cli.paired, ['a', 'b'])
  assert.throws(() => parseMatrixArguments(['--paired', 'a', 'b', '--group', 'sidebar']))
  assert.deepEqual(pairOrder, ['AA', 'AA', 'AA', 'AB', 'BA', 'AB'])
  const runs = pairOrder
    .join('')
    .split('')
    .map((side, i) => ({
      side,
      id: 'sidebar-40',
      status: 'passed',
      measured: { source: { commit: side }, sourceChangedDuringBuild: false },
      conditions: { power: 'AC Power' },
      metrics: {
        peak: [50, 51, 50, 52, 49, 50, 50, 40, 43, 50, 48, 40][i],
        noise: [10, 20, 10, 20, 10, 20, 10, 11, 11, 10, 10, 11][i],
        mixed: [1, 1, 1, 1, 1, 1, 10, 20, 10, 20, 10, 20][i]
      }
    }))
  const [peak, noise, mixed] = pairedMetrics(runs)
  assert.deepEqual(peak.deltas, [-10, -7, -8])
  assert.equal(peak.median, -8)
  assert.equal(peak.result, 'lower')
  assert.equal(noise.result, 'within noise')
  assert.equal(mixed.result, 'inconclusive')
  assert.throws(() => pairedMetrics(runs.slice(1)))
  for (const patch of [
    { status: 'failed' },
    { metrics: {} },
    { conditions: { power: 'Battery' } },
    { measured: { source: { commit: 'other' }, sourceChangedDuringBuild: false } }
  ]) {
    assert.throws(() => pairedMetrics([{ ...runs[0], ...patch }, ...runs.slice(1)]))
  }
})

test('sidebar growth uses separate cycle peaks and rejects missing process coverage', async () => {
  const { sidebarMetrics } = await import('../native/measurement-sidebar.mjs')
  const sample = (at, bytes) => ({
    at,
    ...Object.fromEntries(
      ['host', 'webContent', 'webkitGpu', 'network'].map((role, index) => [
        role,
        {
          pid: index + 1,
          footprintBytes: bytes,
          rssBytes: 10,
          cpuMs: at / 2,
          idleWakeups: 0
        }
      ])
    )
  })
  const phases = [10, 20, 30].map((bytes, index) => ({
    name: 'toggle' + (index + 1),
    start: 0,
    end: 1000,
    samples: [sample(0, 1), sample(500, bytes), sample(1000, 1)]
  }))
  const scrolls = phases.map((phase, i) => ({ ...phase, name: 'scroll' + (3 - i) }))
  const metrics = sidebarMetrics([...phases, ...scrolls])
  assert.equal(metrics['toggle.growthBytes'], 80)
  assert.equal(metrics['scroll.growthBytes'], -80)
  delete phases[1].samples[1].webkitGpu
  assert.throws(() => sidebarMetrics(phases), /webkitGpu/)
})

test('a metric present in only some runs cannot count as a comparable median', () => {
  const entry = { id: 'partial', workload: 'idle-window', status: 'passed', metrics: { cpu: 10, energy: 5 } }
  const rows = compareMatrices({ cases: [entry] }, { cases: [{ ...entry, incompleteMetrics: ['energy'] }] })
  assert.ok(rows.find((row) => row.metric === 'energy').issue)
  assert.equal(rows.find((row) => row.metric === 'cpu').delta, 0)
})

test('sidebar report preserves all toggle peaks, signed growth and recovery', () => {
  const report = formatMatrixReport({
    cases: [
      {
        id: 'sidebar-80',
        workload: 'sidebar',
        status: 'passed',
        conditions: { profile: { power: 'Battery Power' } },
        metrics: {
          'toggle1.peakBytes': 4 * 1024 ** 2,
          'toggle2.peakBytes': 8 * 1024 ** 2,
          'toggle3.peakBytes': 3 * 1024 ** 2,
          'scroll.growthBytes': 5 * 1024 ** 2,
          'toggle.growthBytes': -1024 * 1024,
          'recovery.tailBytes': 2 * 1024 ** 2
        }
      }
    ],
    source: { commit: 'abc', uncommittedFiles: 0 }
  })
  assert.match(report, /toggle1 .*4\.0 MiB/)
  assert.match(report, /toggle2 .*8\.0 MiB/)
  assert.match(report, /toggle3 .*3\.0 MiB/)
  assert.match(report, /5\.0 MiB.*-1\.0 MiB.*2\.0 MiB/)
})
