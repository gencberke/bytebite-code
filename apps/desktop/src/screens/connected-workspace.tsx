import type { ReactNode } from 'react'
import { useRemoteWorkspace } from '@/app/use-remote-workspace'
import type { RemotePeer } from '@/remote-source/peer'
import type { SessionController } from '@/app/session-controller'
import { useListedWorkspace } from '@/app/environment-lists'
import { SessionScreen, useSessionWorkspace } from './session-screen'
import { RemoteSessionContext } from '@/components/remote/session-context'

/** A paired host provides the data behind the ordinary workspace. No local file
 * picker, local provider, or local work command can follow the selected host. */
export function ConnectedWorkspace({
  peer,
  shown = true,
  obscured,
  initialSessionId,
  mobileTabs,
  saveDownload
}: {
  peer: RemotePeer
  /** Its Sessions stay in the list while another computer is on screen. */
  shown?: boolean
  obscured?: boolean
  initialSessionId?: string
  mobileTabs?: ReactNode
  saveDownload?: (name: string, blob: Blob) => Promise<void>
}) {
  const current = useRemoteWorkspace(peer)
  if (!current) return null
  return (
    <RemoteSessionContext.Provider value={{ peer, saveDownload }}>
      <ListedWorkspace
        key={current.identity}
        id={peer.grantId}
        shown={shown}
        obscured={obscured}
        controller={current.controller}
        initialSessionId={initialSessionId}
        mobileTabs={mobileTabs}
      />
    </RemoteSessionContext.Provider>
  )
}

function ListedWorkspace({
  id,
  shown,
  obscured,
  controller,
  initialSessionId,
  mobileTabs
}: {
  id: string
  shown: boolean
  obscured?: boolean
  controller: SessionController
  initialSessionId?: string
  mobileTabs?: ReactNode
}) {
  // Panes and unsent drafts last as long as the connection's place in the list.
  const workspace = useSessionWorkspace(controller)
  useListedWorkspace(id, controller, workspace)
  if (!shown) return null
  return (
    <SessionScreen
      controller={controller}
      retainedWorkspace={workspace}
      obscured={obscured}
      initialSessionId={initialSessionId}
      mobileTabs={mobileTabs}
    />
  )
}
