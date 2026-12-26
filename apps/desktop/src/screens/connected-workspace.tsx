import type { ReactNode } from 'react'
import { useRemoteWorkspace } from '@/app/use-remote-workspace'
import type { RemotePeer } from '@/remote-source/peer'
import { SessionScreen } from './session-screen'
import { RemoteSessionContext } from '@/components/remote/session-context'

/** A paired host provides the data behind the ordinary workspace. No local file
 * picker, local provider, or local work command can follow the selected host. */
export function ConnectedWorkspace({
  peer,
  initialSessionId,
  mobileAccount,
  mobileTabs,
  saveDownload
}: {
  peer: RemotePeer
  initialSessionId?: string
  mobileAccount?: ReactNode
  mobileTabs?: ReactNode
  saveDownload?: (name: string, blob: Blob) => Promise<void>
}) {
  const current = useRemoteWorkspace(peer)
  if (!current) return null
  return (
    <RemoteSessionContext.Provider value={{ peer, saveDownload }}>
      <SessionScreen
        key={current.identity}
        controller={current.controller}
        initialSessionId={initialSessionId}
        mobileAccount={mobileAccount}
        mobileTabs={mobileTabs}
      />
    </RemoteSessionContext.Provider>
  )
}
