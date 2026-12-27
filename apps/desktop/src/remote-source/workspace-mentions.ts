import type { SessionSource } from '../app-source/session-source'
import type { WorkspaceMentionIndex } from '../generated/contracts'
import type { Request } from './history-reader.ts'
import type { RemotePeer } from './peer'

function available(peer: RemotePeer) {
  return peer.online && peer.scopes.includes('fileRead') && peer.features?.includes('mentions') === true
}

function sameGrant(left: RemotePeer, right: RemotePeer) {
  return (
    left.accountId === right.accountId &&
    left.hostId === right.hostId &&
    left.deviceId === right.deviceId &&
    left.grantId === right.grantId
  )
}

function relative(path: string) {
  return (
    typeof path === 'string' &&
    path.length > 0 &&
    !path.startsWith('/') &&
    !/[\\:\0]/.test(path) &&
    !path.split('/').some((part) => !part || part === '.' || part === '..' || part.toLowerCase() === '.git')
  )
}

function validIndex(index: WorkspaceMentionIndex) {
  if (!index || !Array.isArray(index.files) || !Array.isArray(index.folders) || typeof index.partial !== 'boolean')
    return null
  if (!index.files.every(relative) || !index.folders.every(relative)) return null
  return index
}

/** Remote mentions follow the selected active Session's own workspace on the
 * host. The UI's workspace label is never sent as a directory. */
export function createRemoteMentions(
  getPeer: () => RemotePeer,
  request: Request
): NonNullable<SessionSource['readWorkspaceMentions']> {
  return async (sessionId, _workspace) => {
    if (!sessionId) return null
    const peer = getPeer()
    if (!available(peer)) return null
    const reply = await request({ kind: 'mentions', sessionId }, 'mentions')
    const current = getPeer()
    if (!sameGrant(peer, current) || !available(current)) return null
    if (reply.kind !== 'mentions') throw new Error('Unexpected response from the host computer.')
    return validIndex(reply.index)
  }
}
