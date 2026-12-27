import { useEffectEvent, useLayoutEffect, useState } from 'react'
import type { AttachmentDrops } from '@/app-source/attachment-source'
import type { PlatformSource } from '@/app-source/platform-source'
import type { RemotePeer } from '@/remote-source/peer'
import { createRemoteSessionSource, type RemoteSessionSource } from '@/remote-source/session-source'
import { createRemoteTools } from '@/remote-source/workspace-tools'
import { SessionController } from './session-controller'

const remotePlatform: PlatformSource = { chooseWorkspace: async () => null }

type Workspace = { identity: string; source: RemoteSessionSource; controller: SessionController }

export function useRemoteWorkspace(peer: RemotePeer, drops?: AttachmentDrops) {
  const identity = JSON.stringify([peer.accountId, peer.deviceId, peer.hostId, peer.grantId, [...peer.scopes].sort()])
  const [workspace, show] = useState<Workspace>()
  const current = workspace?.identity === identity ? workspace : undefined

  // New permissions or a different pairing own a new controller. A cursor or connectivity change
  // updates the source in place, preserving the open session and mounted panes.
  const open = useEffectEvent(() => createRemoteSessionSource(peer, createRemoteTools, drops))
  useLayoutEffect(() => {
    const source = open()
    source.show(false)
    const controller = new SessionController(source, remotePlatform)
    show({ source, controller, identity })
    return () => {
      controller.close()
      source.close()
    }
  }, [identity, drops])
  useLayoutEffect(() => {
    current?.source.updatePeer(peer)
  }, [current, peer])
  return current
}
