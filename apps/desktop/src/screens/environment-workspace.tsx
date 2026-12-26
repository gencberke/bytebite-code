import { useSyncExternalStore } from 'react'
import type { RemoteClient } from '@/app/remote-client'
import type { SessionController } from '@/app/session-controller'
import { ConnectDialog, type ConnectView } from '@/components/remote/connect-dialog'
import { EnvironmentContext, type EnvironmentMenu } from '@/components/remote/environment'
import type { RemoteDirectoryBinding } from '@/generated/contracts'
import { SessionScreen, useSessionWorkspace } from './session-screen'
import { ConnectedWorkspace } from './connected-workspace'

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
  const state = useSyncExternalStore(client.subscribe, client.read)
  const { peer, status, pending } = state
  const directory = status?.snapshot
  const devices = directory?.devices ?? []
  const grants = directory?.bindings.filter((b) => b.clientId === status?.clientId) ?? []
  const nameOf = (id: string) => devices.find((d) => d.role === 'host' && d.endpointId === id && !d.suspended)?.label
  const select = (binding?: RemoteDirectoryBinding) => {
    if (!binding) void client.run({ kind: 'leave' })
    else if (binding.requestId !== peer?.grantId)
      void client.run({ kind: 'connect', hostId: binding.hostId, grantId: binding.requestId })
  }
  const origin = status?.origin ?? state.dialog ?? controller.platform.remote?.clientOrigin() ?? ''
  const menu: EnvironmentMenu = {
    name: peer?.label ?? 'This computer',
    busy: !!state.busy,
    computers: [
      { id: 'local', name: 'This computer', selected: !peer, online: true },
      ...grants.flatMap((b) => {
        const name = nameOf(b.hostId)
        return name ? [{ id: b.requestId, name, selected: peer?.grantId === b.requestId, online: b.active }] : []
      })
    ],
    error: state.error ?? status?.message ?? undefined,
    onShow: () => void client.refresh(),
    onSelect: (id) => {
      if (id === 'local') {
        if (peer) select()
        return
      }
      const binding = grants.find((b) => b.requestId === id)
      if (binding) select(binding)
    },
    onManage: () => void client.open(origin),
    onAccount: status?.clientId ? () => void client.open(origin) : undefined
  }
  const approved = pending && grants.find((g) => g.requestId === pending.requestId && g.hostId === pending.hostId)
  const view: ConnectView = {
    origin,
    available: !!status?.available,
    account: status?.clientId ?? undefined,
    label: status?.label ?? undefined,
    username: status?.username ?? undefined,
    message: state.error ?? status?.message ?? undefined,
    busy: !!state.busy,
    recovery: state.recovery,
    offer: pending
      ? {
          name: nameOf(pending.hostId) ?? 'Other computer',
          digits: pending.digits,
          approved: !!approved,
          online: !!approved?.active,
          rights: approved?.scopes ?? pending.scopes,
          open: () => {
            if (approved) select(approved)
          }
        }
      : undefined,
    enrollment: {
      busy: state.busy,
      google: state.google,
      cancelGoogle: client.cancelGoogle,
      checkGoogle: client.checkGoogle,
      beginGoogle: client.beginGoogle,
      enable: (form) => void client.run({ kind: 'enable', ...form }),
      finishGoogle: (origin, label, code) => void client.run({ kind: 'googleEnable', origin, label, code })
    },
    signOut: () => void client.run({ kind: 'signOut' }),
    dismiss: client.dismiss,
    saved: client.saved,
    redeem: (code, scopes) => void client.run({ kind: 'redeem', code, scopes })
  }
  return (
    <EnvironmentContext.Provider value={menu}>
      {peer ? (
        <ConnectedWorkspace peer={peer} saveDownload={saveDownload} />
      ) : (
        <SessionScreen controller={controller} retainedWorkspace={local} />
      )}
      {state.dialog !== undefined && <ConnectDialog view={view} />}
    </EnvironmentContext.Provider>
  )
}
