import { useSyncExternalStore } from 'react'
import {
  EnvironmentListsContext,
  useEnvironmentLists,
  useListedWorkspace,
  useComputerSelection
} from '@/app/environment-lists'
import type { RemoteClient } from '@/app/remote-client'
import type { SessionController } from '@/app/session-controller'
import type { AttachmentDrops } from '@/app-source/attachment-source'
import type { RemoteDevices } from '@/app-source/remote-source'
import { DevicesDialog } from '@/components/remote/devices-dialog'
import { EnvironmentContext, type EnvironmentMenu } from '@/components/remote/environment'
import { IncomingRequests, useRemoteView } from './remote-access'
import { SessionScreen, useSessionWorkspace } from './session-screen'
import { useRemoteWorkspace } from '@/app/use-remote-workspace'
import type { RemotePeer } from '@/remote-source/peer'
import type { SessionWorkspace } from './session-workspace'

/** A connection owns data and a controller, never a second desktop screen. */
function PairedComputer({
  peer,
  workspace,
  drops
}: {
  peer: RemotePeer
  workspace: SessionWorkspace
  drops?: AttachmentDrops
}) {
  const current = useRemoteWorkspace(peer, drops)
  useListedWorkspace(peer.grantId, current?.controller, workspace)
  return null
}

function Devices({ remote }: { remote: RemoteDevices }) {
  return <DevicesDialog view={useRemoteView(remote)} onClose={remote.client.dismiss} />
}

export function EnvironmentWorkspace({
  controller,
  client,
  saveDownload,
  drops
}: {
  drops?: AttachmentDrops
  controller: SessionController
  client: RemoteClient
  saveDownload: (name: string, blob: Blob) => Promise<void>
}) {
  const local = useSessionWorkspace(controller)
  const lists = useEnvironmentLists()
  useListedWorkspace('local', controller, local, lists)
  const state = useSyncExternalStore(client.subscribe, client.read)
  const { peers, status } = state
  useSyncExternalStore(local.view.subscribe, local.view.read)
  const currentId = local.computer(local.active())
  const peer = peers.find((item) => item.grantId === currentId)
  useComputerSelection(client, lists, local, state.peer?.grantId ?? 'local')
  const remote = controller.platform.remote
  const devices = status?.snapshot?.devices ?? state.known?.devices ?? []
  const clientId = status?.clientId ?? peers[0]?.deviceId
  const own = devices.find((device) => device.endpointId === clientId)
  const ownName = own?.label ?? status?.label ?? 'This computer'
  // Cached device metadata can name a pane, but only surviving peers belong in a disconnected menu.
  const grants = status?.snapshot?.bindings.filter((b) => b.clientId === clientId)
  const listed = grants ?? peers.map(({ hostId, grantId, online }) => ({ hostId, requestId: grantId, active: online }))
  const hostOf = (id: string) => devices.find((d) => d.role === 'host' && d.endpointId === id && !d.suspended)
  const menu: EnvironmentMenu = {
    id: peer?.grantId ?? 'local',
    name: peer?.label ?? ownName,
    kind: peer ? hostOf(peer.hostId)?.kind : own?.kind,
    offline: !!peer && !!status?.available && hostOf(peer.hostId)?.online === false,
    busy: !!state.busy,
    computers: [
      { id: 'local', name: ownName, kind: own?.kind, selected: !peer, online: true },
      ...listed.flatMap((b) => {
        const host = hostOf(b.hostId)
        const linked = peers.find((p) => p.grantId === b.requestId)
        const name = grants ? host?.label : linked?.label
        return name
          ? [
              {
                id: b.requestId,
                name,
                kind: host?.kind,
                selected: peer?.grantId === b.requestId,
                online: linked?.online ?? b.active
              }
            ]
          : []
      })
    ],
    error: state.error ?? status?.message ?? undefined,
    onShow: () => void client.refresh(),
    onSelect: (id) => {
      const binding = grants?.find((b) => b.requestId === id)
      // A computer that went offline still shows what it last sent.
      if (id === 'local' || peers.some((p) => p.grantId === id)) void local.openAt(id)
      else if (binding) void client.show(binding.hostId, binding.requestId)
    },
    onManage: () => void client.open()
  }
  return (
    <EnvironmentListsContext.Provider value={lists}>
      <EnvironmentContext.Provider value={menu}>
        <SessionScreen
          controller={controller}
          retainedWorkspace={local}
          obscured={!!(state.dialog || state.recovery)}
          peers={peers}
          saveDownload={saveDownload}
        />
        {peers.map((item) => (
          <PairedComputer key={item.grantId} peer={item} workspace={local} drops={drops} />
        ))}
        {remote && (state.dialog || state.recovery) && <Devices remote={remote} />}
        {remote && <IncomingRequests source={remote.incoming} />}
      </EnvironmentContext.Provider>
    </EnvironmentListsContext.Provider>
  )
}
