import { useEffectEvent, useLayoutEffect, useState } from 'react'
import type { PlatformSource } from '@/app-source/platform-source'
import type { RemotePeer } from '@/remote-source/peer'
import { createRemoteSessionSource, type RemoteSessionSource } from '@/remote-source/session-source'
import { createRemoteTools } from '@/remote-source/workspace-tools'
import { SessionController } from './session-controller'

const remotePlatform: PlatformSource = { chooseWorkspace: async () => null }

type Workspace = { identity: string; source: RemoteSessionSource; controller: SessionController }

export function useRemoteWorkspace(peer: RemotePeer, shown: boolean) {
  const identity = JSON.stringify([peer.accountId, peer.deviceId, peer.hostId, peer.grantId])
  const [workspace, show] = useState<Workspace>()
  const current = workspace?.identity === identity ? workspace : undefined

  // Only a different pairing owns a new controller. A cursor or connectivity change
  // updates the source in place, preserving the open session and mounted panes.
  const open = useEffectEvent(() => createRemoteSessionSource(peer, createRemoteTools))
  useLayoutEffect(() => {
    const source = open()
    const controller = new SessionController(source, remotePlatform)
    show({ source, controller, identity })
    return () => {
      controller.close()
      source.close()
    }
  }, [identity])
  useLayoutEffect(() => {
    current?.source.updatePeer(peer)
  }, [current, peer])
  useLayoutEffect(() => {
    current?.source.show(shown)
  }, [current, shown])
  return current
}
