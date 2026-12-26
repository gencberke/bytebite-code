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
  readonly change?: { from: string; sessionIds: readonly string[] }
  readonly scopes: readonly RemoteScope[]
  readonly agent: (call: RemoteAgentCall) => Promise<RemoteAgentReply>
  readonly io: (call: RemoteIoCall) => Promise<RemoteIoReply>
}
