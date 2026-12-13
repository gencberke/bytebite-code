// The outcome rules of `pnpm check`, apart from the runner so they can be tested.
export const NATIVE_STEP = 'native-build-and-acceptance'

// Three outcomes. The native runner exits 3 when nothing failed but a case
// needs physical input no automatic run can give. That is reported by name
// and is neither a pass nor a failure.
export const stepStatus = (name, exitCode) =>
  exitCode === 0 ? 'passed' : name === NATIVE_STEP && exitCode === 3 ? 'needs a person' : 'failed'

export const overallStatus = (results) =>
  results.some((result) => result.status === 'failed')
    ? 'failed'
    : results.some((result) => result.status === 'needs a person')
      ? 'no failure, needs a person'
      : 'passed'

export function summaryLine(results, quick, skipped = []) {
  const names = (status) => results.filter((result) => result.status === status).map((result) => result.name)
  const failed = names('failed')
  const manual = names('needs a person')
  const left = skipped.length ? `; ${skipped.length} unaffected left out, --quick --all runs them` : ''
  const scope = quick ? ` (native app run not included${left})` : ''
  if (failed.length) return `${failed.length} of ${results.length} checks failed: ${failed.join(', ')}`
  if (manual.length)
    return `No check failed${scope}. ${results.length - manual.length} of ${results.length} passed; ${manual.join(', ')} still needs a person.`
  return `All ${results.length} checks passed${scope}.`
}
