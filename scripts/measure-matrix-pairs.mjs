import { isDeepStrictEqual } from 'node:util'
import { stats } from './measurement-summary.mjs'

// Independent launches. Pair orientation never changes the sign of B minus A.
export const pairOrder = ['AA', 'AA', 'AA', 'AB', 'BA', 'AB']

export function pairedMetrics(runs) {
  const first = runs[0]
  if (runs.length !== 12 || runs.some((r, i) => r.side !== pairOrder.join('')[i]))
    throw new Error('Incomplete pair order')
  for (const run of runs) {
    if (run.status !== 'passed' || run.measured?.sourceChangedDuringBuild !== false || !run.measured.source?.commit)
      throw new Error('Failed or unstable measurement')
    if (!run.conditions || !isDeepStrictEqual(run.conditions, first.conditions) || first.id !== run.id)
      throw new Error('Mismatched conditions')
    if (!isDeepStrictEqual(run.measured, runs.find((r) => r.side === run.side).measured))
      throw new Error('Stage changed within series')
  }
  const keys = new Set(runs.flatMap((r) => Object.keys(r.metrics)))
  if (!keys.size) throw new Error('No paired metrics')
  return [...keys].map((metric) => {
    const values = runs.map((r) => r.metrics[metric])
    if (!values.every(Number.isFinite)) throw new Error('Missing paired metric ' + metric)
    const differences = pairOrder.map((order, i) => (values[2 * i + 1] - values[2 * i]) * (order === 'BA' ? -1 : 1))
    const noise = Math.max(...differences.slice(0, 3).map(Math.abs))
    const deltas = differences.slice(3)
    const summary = stats(deltas)
    const direction = summary.min > 0 ? 'higher' : summary.max < 0 ? 'lower' : 'inconclusive'
    const result = Math.abs(summary.median) <= noise ? 'within noise' : direction
    return { metric, values, noise, deltas, ...summary, result }
  })
}
