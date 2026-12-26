import type { RemotePairRequest, RemoteScope } from '../contracts'

const endpoint = /^[a-f0-9]{64}$/

export function allowed(actual: RemoteScope[], requested: RemoteScope[]) {
  return actual.includes('read') && actual.every((s) => requested.includes(s)) && new Set(actual).size === actual.length
}

// Match the independently computed code shown on the native host.
export async function compare(pair: RemotePairRequest, deviceId: string, requested: RemoteScope[], hostId: string) {
  if (
    pair.hostId !== hostId ||
    pair.clientId !== deviceId ||
    !endpoint.test(deviceId) ||
    !endpoint.test(pair.hostId) ||
    !endpoint.test(pair.requestId) ||
    !Number.isSafeInteger(pair.expiresAtMs) ||
    !allowed(pair.scopes, requested) ||
    requested.length !== pair.scopes.length
  )
    return null
  const data = new TextEncoder().encode(['ByteBite pair v1', pair.hostId, deviceId, pair.requestId].join('\n'))
  const digest = await crypto.subtle.digest('SHA-256', data)
  const digits = String(new DataView(digest).getUint32(0, false) % 100000000).padStart(8, '0')
  return digits === pair.digits ? { ...pair, digits } : null
}
