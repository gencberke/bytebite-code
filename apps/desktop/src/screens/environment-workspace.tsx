import { useSyncExternalStore } from 'react'
import { EnvironmentListsContext, useEnvironmentLists, useListedWorkspace } from '@/app/environment-lists'
import type { RemoteClient } from '@/app/remote-client'
import type { SessionController } from '@/app/session-controller'
import type { RemoteDevices, RemoteSource } from '@/app-source/remote-source'
import { ConnectionRequests } from '@/components/remote/connection-request'
import { DevicesDialog } from '@/components/remote/devices-dialog'
import { EnvironmentContext, type EnvironmentMenu } from '@/components/remote/environment'
import { connectionRequests, useRemoteView } from './remote-access'
import { SessionScreen, useSessionWorkspace } from './session-screen'
import { ConnectedWorkspace } from './connected-workspace'

function IncomingRequests({ source }: { source: RemoteSource }) {
  const state = useSyncExternalStore(source.subscribe, source.read)
  return (
    <ConnectionRequests
      requests={connectionRequests(source, state)}
      busy={!!state.busy}
      unapproved={state.unapproved}
      onAcknowledge={source.acknowledge}
    />
  )
}

function Devices({ remote }: { remote: RemoteDevices }) {
  return <DevicesDialog view={useRemoteView(remote)} onClose={remote.client.dismiss} />
}

export function EnvironmentWorkspace({
  controller,
  client,
  saveDownload
}: {
  controller: SessionController
  client: RemoteClient
  saveDownload: (name: string, blob: Blob) => Promise<void>
}) {
  // Keep pane controllers and unsent drafts for this window. Only the
  // selected environment mounts screens, shortcuts and file viewers.
  const local = useSessionWorkspace(controller)
  const lists = useEnvironmentLists()
  useListedWorkspace('local', controller, local, lists)
  const state = useSyncExternalStore(client.subscribe, client.read)
  const { peer, peers, status } = state
  const remote = controller.platform.remote
  const devices = status?.snapshot?.devices ?? []
  const own = devices.find((device) => device.endpointId === status?.clientId)
  const ownName = own?.label ?? status?.label ?? 'This computer'
  const grants = status?.snapshot?.bindings.filter((b) => b.clientId === status.clientId) ?? []
  const hostOf = (id: string) => devices.find((d) => d.role === 'host' && d.endpointId === id && !d.suspended)
  const menu: EnvironmentMenu = {
    id: peer?.grantId ?? 'local',
    name: peer?.label ?? ownName,
    kind: peer ? hostOf(peer.hostId)?.kind : own?.kind,
    busy: !!state.busy,
    computers: [
      { id: 'local', name: ownName, kind: own?.kind, selected: !peer, online: true },
      ...grants.flatMap((b) => {
        const host = hostOf(b.hostId)
        return host
          ? [
              {
                id: b.requestId,
                name: host.label,
                kind: host.kind,
                selected: peer?.grantId === b.requestId,
                online: peers.find((p) => p.grantId === b.requestId)?.online ?? b.active
              }
            ]
          : []
      })
    ],
    error: state.error ?? status?.message ?? undefined,
    onShow: () => void client.refresh(),
    onSelect: (id) => {
      const binding = grants.find((b) => b.requestId === id)
      // A computer that went offline still shows what it last sent.
      if (id === 'local' || peers.some((p) => p.grantId === id)) client.choose(id === 'local' ? undefined : id)
      else if (binding) void client.show(binding.hostId, binding.requestId)
    },
    onManage: () => void client.open()
  }
  return (
    <EnvironmentListsContext.Provider value={lists}>
      <EnvironmentContext.Provider value={menu}>
        {!peer && <SessionScreen controller={controller} retainedWorkspace={local} />}
        {peers.map((item) => (
          <ConnectedWorkspace key={item.grantId} peer={item} shown={item === peer} saveDownload={saveDownload} />
        ))}
        {remote && (state.dialog || state.recovery) && <Devices remote={remote} />}
        {remote && <IncomingRequests source={remote.incoming} />}
      </EnvironmentContext.Provider>
    </EnvironmentListsContext.Provider>
  )
}
