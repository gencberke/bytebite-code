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
  assert.ok(appearance.selected.every((c) => c.group === 'appearance'))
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
  assert.match(md, /# Performance Matrix Report/)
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
