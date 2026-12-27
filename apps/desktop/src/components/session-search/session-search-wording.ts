/** Says which computers could not be read while the others still answered. */
export function searchUnavailable(names: readonly string[]) {
  const unique = [...new Set(names)].filter(Boolean)
  if (!unique.length) return undefined
  const list = unique.length === 1 ? unique[0]! : `${unique.slice(0, -1).join(', ')} and ${unique.at(-1)}`
  return `Could not search ${list}.`
}
