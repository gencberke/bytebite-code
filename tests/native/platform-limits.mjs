/** Ends a suite whose cases otherwise passed but some could not run here. */
export function throwIfUnverified(results) {
  const unverified = results.filter((result) => result.status === 'unverified')
  if (!unverified.length) return
  throw Object.assign(new Error(unverified.map((result) => `${result.id}: ${result.unverified}`).join('; ')), {
    code: 'NATIVE_INPUT_UNVERIFIED'
  })
}
