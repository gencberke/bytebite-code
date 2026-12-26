export type PairLink = { code: string; hostId: string }

export function manualCode(input: string) {
  if (!/^[a-zA-Z0-9 -]+$/.test(input)) return null
  const code = input.replace(/[ -]/g, '').toUpperCase()
  return /^[0-9ABCDEFGHJKMNPQRSTVWXYZ]{12}$/.test(code) ? code : null
}

// Match exactly what the desktop encodes. In particular, URL normalization
// must not silently accept userinfo, dot segments, duplicates or encoded keys.
export function parsePairLink(input: string): PairLink | null {
  const prefix = location.origin + '/#pair='
  if (location.origin === 'null' || !input.startsWith(prefix)) return null
  const payload = input.slice(prefix.length)
  const match = /^([0-9ABCDEFGHJKMNPQRSTVWXYZ]{12})&host=([a-f0-9]{64})$/.exec(payload)
  if (!match?.[1] || !match[2] || match[0] !== payload) return null
  return { code: match[1], hostId: match[2] }
}
