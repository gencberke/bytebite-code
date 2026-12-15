import { readdir, readFile } from 'node:fs/promises'
import { join } from 'node:path'

// The budgets accepted before any optimization (structure revision, D-56). Each
// lists the metrics judged against it and those reported apart without a verdict.
export const BUDGETS = [
  {
    what: 'Cold start to a usable window, each large store (usable = later of first paint and renderer.connected)',
    limit: 1000,
    unit: 'ms',
    measured: [/^startup\.(history10x|sessions10x)\.launchToUsableMs$/],
    apart: [
      /^startup\.(base|migrating)\.launchToUsableMs$/,
      /^startup\.\w+\.launchToUsableUpperBoundMs$/,
      /^startup\.\w+\.storeOpenMs$/
    ]
  },
  {
    what: "ByteBite Code's own share of a send",
    limit: 300,
    unit: 'ms',
    measured: [/^send\.\d+\.ownShareMs$/],
    apart: [/^send\.\d+\.(versionProbeMs|providerProcessStartMs|providerFirstOutputMs)$/]
  },
  {
    what: 'Longest frame while streaming in a Session of 2,000 items',
    limit: 50,
    unit: 'ms',
    measured: [/^stream\.\w+\.longestFrameMs$/],
    apart: [/^stream\.\w+\.(framesOver50Ms|historyItems|maxResidentEntries|maxDrawnRows)$/]
  },
  {
    what: 'Stop or an answer shown as accepted, three Sessions streaming',
    limit: 100,
    unit: 'ms',
    measured: [/^controls\.[\w.]+\.clickToShownMs$/],
    apart: [/^controls\.[\w.]+\.(clickToDurableMs|durableToProviderConfirmedMs)$/]
  },
  { what: 'Engine lock hold, 99th percentile', limit: 5, unit: 'ms', measured: [/^lock\.holdP99Ms$/], apart: [] },
  {
    what: 'Engine lock hold, maximum',
    limit: 50,
    unit: 'ms',
    measured: [/^lock\.holdMaxMs$/],
    apart: [/^lock\.waitMaxMs$/]
  },
  {
    what: 'Memory after a 5 MiB output is shown and closed (last of 60 s / before; ReturnMs absent = not within 60 s)',
    limit: 1.1,
    unit: 'ratio',
    measured: [/^memory\.(host|webContent)LastRatio$/],
    apart: [
      /^memory\.(host|webContent)ReturnMs$/,
      /^memory\.(host|webContent)PeakBytes$/,
      /^memory\.retainedBytes(Before|After)$/
    ]
  }
]

/** Median and range; with few runs no percentile is claimed. */
export function stats(values) {
  const sorted = values.filter(Number.isFinite).sort((a, b) => a - b)
  if (!sorted.length) return { n: 0, median: null, min: null, max: null }
  const middle = Math.floor(sorted.length / 2)
  const median = sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2
  return { n: sorted.length, median, min: sorted[0], max: sorted.at(-1) }
}

const verdict = ({ n, min, max }, limit) => {
  if (!n) return 'unmeasured'
  if (max <= limit) return 'within'
  if (min > limit) return 'over'
  return 'mixed'
}

/** Every metric of a workload record, keyed by name, with one value per passed run. */
function series(record) {
  const values = {}
  for (const run of record.runs.filter((entry) => entry.status === 'passed'))
    for (const [key, value] of Object.entries(run.metrics ?? {})) (values[key] ??= []).push(value)
  return values
}

export function summarize(records) {
  const metrics = records.map((record) => ({ record, values: series(record) }))
  const rows = (patterns) =>
    metrics.flatMap(({ record, values }) =>
      Object.keys(values)
        .filter((key) => patterns.some((pattern) => pattern.test(key)))
        .sort()
        .map((key) => ({ workload: record.workload, metric: key, ...stats(values[key]) }))
    )
  const used = new Set()
  const budgets = BUDGETS.map((budget) => {
    const measured = rows(budget.measured).map((row) => ({ ...row, verdict: verdict(row, budget.limit) }))
    const apart = rows(budget.apart)
    for (const row of [...measured, ...apart]) used.add(`${row.workload} ${row.metric}`)
    return { what: budget.what, limit: budget.limit, unit: budget.unit, measured, apart }
  })
  const parts = metrics
    .flatMap(({ record, values }) =>
      Object.keys(values)
        .filter((key) => (record.parts ?? []).some((source) => new RegExp(source).test(key)))
        .map((key) => ({ workload: record.workload, metric: key, ...stats(values[key]) }))
    )
    .filter((row) => row.n)
    .sort((a, b) => b.median - a.median)
  const other = metrics.flatMap(({ record, values }) =>
    Object.keys(values)
      .filter((key) => !used.has(`${record.workload} ${key}`) && !/^(lock|commit)\./.test(key))
      .sort()
      .map((key) => ({ workload: record.workload, metric: key, ...stats(values[key]) }))
  )
  const failures = records.flatMap((record) =>
    record.runs
      .filter((run) => run.status !== 'passed')
      .map((run) => ({ workload: record.workload, run: run.run, error: run.error }))
  )
  const runs = Math.max(0, ...records.map((record) => record.runs.length))
  return { runs, budgets, parts, other, failures }
}

const number = (value, unit) => {
  if (value === null || value === undefined) return '-'
  if (unit === 'ratio') return value.toFixed(3)
  if (Math.abs(value) >= 1024 * 1024 && unit === 'bytes') return `${(value / 1024 / 1024).toFixed(1)} MiB`
  return Number.isInteger(value) ? String(value) : value.toFixed(1)
}
const unitOf = (metric) =>
  /Ratio$/.test(metric) ? 'ratio' : /Bytes(Before|After)?$/.test(metric) ? 'bytes' : /Ms$/.test(metric) ? 'ms' : ''

function table(headers, body) {
  const widths = headers.map((header, column) =>
    Math.max(header.length, ...body.map((row) => String(row[column]).length))
  )
  const line = (cells) => cells.map((cell, column) => String(cell).padEnd(widths[column])).join('  ')
  return [line(headers), line(widths.map((width) => '-'.repeat(width))), ...body.map(line)].join('\n')
}

const statCells = (row) => {
  const unit = unitOf(row.metric)
  return [row.n, number(row.median, unit), row.n ? `${number(row.min, unit)} - ${number(row.max, unit)}` : '-']
}

export function formatSummary(summary, { title = 'GEN-62 measurement' } = {}) {
  const out = [`${title}: ${summary.runs} run(s) per workload; median and range over runs, no percentiles across runs.`]
  if (summary.runs < 5) out.push('Fewer than five runs: smoke numbers, not a baseline.')
  for (const budget of summary.budgets) {
    out.push(
      '',
      `${budget.what} (budget ${budget.unit === 'ratio' ? `<= ${budget.limit}` : `${budget.limit} ${budget.unit}`})`
    )
    const body = [
      ...budget.measured.map((row) => [row.workload, row.metric, ...statCells(row), row.verdict]),
      ...budget.apart.map((row) => [row.workload, row.metric, ...statCells(row), 'apart'])
    ]
    out.push(body.length ? table(['workload', 'metric', 'n', 'median', 'range', 'verdict'], body) : '  not measured')
  }
  out.push('', 'Slowest measured parts (by median)')
  out.push(
    summary.parts.length
      ? table(
          ['rank', 'workload', 'part', 'n', 'median ms', 'range'],
          summary.parts.slice(0, 15).map((row, index) => [index + 1, row.workload, row.metric, ...statCells(row)])
        )
      : '  none'
  )
  if (summary.other.length) {
    out.push('', 'Other measurements')
    out.push(
      table(
        ['workload', 'metric', 'n', 'median', 'range'],
        summary.other.map((row) => [row.workload, row.metric, ...statCells(row)])
      )
    )
  }
  if (summary.failures.length) {
    out.push('', 'Failed runs (left out of every figure above)')
    for (const failure of summary.failures)
      out.push(`  ${failure.workload} run ${failure.run}: ${String(failure.error).split('\n')[0]}`)
  }
  return out.join('\n')
}

/** Read every workload record of a run folder. */
export async function readRun(directory) {
  const names = (await readdir(directory)).filter(
    (name) => name.endsWith('.json') && !['run.json', 'summary.json'].includes(name)
  )
  const records = []
  for (const name of names.sort()) {
    const record = JSON.parse(await readFile(join(directory, name), 'utf8'))
    if (record.workload && Array.isArray(record.runs)) records.push(record)
  }
  return records
}
