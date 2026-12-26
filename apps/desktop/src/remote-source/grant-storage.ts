import type { RemoteDirectorySnapshot } from '../generated/contracts'
import type { RemotePeer } from './peer'

type Grant = Pick<RemotePeer, 'accountId' | 'hostId' | 'deviceId' | 'grantId'>

// Composer keys encode their draft scope as a JSON string. Sidebar keys
// append that same scope directly. Local desktop keys use neither prefix.
export function clearRemoteStorage(grant?: Grant) {
  const root = 'bytebite.remote.'
  const scope = grant && JSON.stringify([grant.accountId, grant.hostId, grant.deviceId, grant.grantId])
  const drafts = scope ? root + JSON.stringify(scope) + ':' : root
  try {
    const storage = window.localStorage
    for (let index = storage.length - 1; index >= 0; index--) {
      const key = storage.key(index)
      if (key && (key.startsWith(drafts) || key === root + 'sidebar.' + scope)) storage.removeItem(key)
    }
  } catch {
    // A restricted webview must still be able to disconnect and sign out.
  }
  try {
    // The final element of the ticket key is the Session ID. Keep all
    // tickets belonging to another computer or to a later pairing.
    const tickets = grant
      ? root +
        'transfer.' +
        JSON.stringify([grant.accountId, grant.deviceId, grant.hostId, grant.grantId]).slice(0, -1) +
        ','
      : root
    const storage = window.sessionStorage
    for (let index = storage.length - 1; index >= 0; index--) {
      const key = storage.key(index)
      if (key?.startsWith(tickets)) storage.removeItem(key)
    }
  } catch {
    // Private tabs may block session storage independently.
  }
}

// An inactive lease can recover. Only an authoritative replacement snapshot
// or confirmed device denial (null) retires a known grant's drafts.
export function clearRemovedGrants(
  previous: RemoteDirectorySnapshot | null,
  deviceId: string,
  next: RemoteDirectorySnapshot | null
) {
  if (!previous || (next && previous.accountId !== next.accountId)) return
  for (const binding of previous.bindings) {
    if (binding.clientId !== deviceId) continue
    if (
      next?.bindings.some(
        (b) => b.hostId === binding.hostId && b.clientId === deviceId && b.requestId === binding.requestId
      )
    )
      continue
    clearRemoteStorage({
      accountId: previous.accountId,
      deviceId,
      hostId: binding.hostId,
      grantId: binding.requestId
    })
  }
}
