import type {
  RemoteAgentCall,
  RemoteAgentReply,
  RemoteIoCall,
  RemoteIoReply,
  RemoteScope
} from '../generated/contracts'

export interface RemotePeer {
  readonly accountId: string
  readonly hostId: string
  readonly deviceId: string
  readonly grantId: string
  readonly label: string
  readonly online: boolean
  readonly cursor: string
  /** On reconnect the desktop watcher reads from the last displayed cursor. */
  readonly awaitingChanges?: boolean
  readonly change?: { from: string; sessionIds: readonly string[] }
  readonly scopes: readonly RemoteScope[]
  /** Capabilities negotiated with this host on protocol v2. */
  readonly features?: readonly string[]
  readonly agent: (call: RemoteAgentCall) => Promise<RemoteAgentReply>
  readonly io: (call: RemoteIoCall) => Promise<RemoteIoReply>
}

/** Operate predates model, queue and lifecycle actions. They require explicit consent. */
export function canManageSessions(peer: RemotePeer) {
  return (
    peer.online &&
    peer.scopes.includes('read') &&
    peer.scopes.includes('operate') &&
    !!peer.features?.includes('sessionControls')
  )
}

export function managementReason(peer: RemotePeer) {
  if (!peer.online) return 'Wait for ' + peer.label + ' to reconnect.'
  if (!peer.scopes.includes('operate')) return 'This connection is read-only. Request access to send messages first.'
  if (!peer.features?.includes('catalog')) return 'Update ByteBite Code on ' + peer.label + ' to use session controls.'
  if (!canManageSessions(peer))
    return (
      'On ' +
      peer.label +
      ', open Settings → Remote access → Your devices. Choose Allow managing sessions for this device.'
    )
}
