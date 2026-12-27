import { useSyncExternalStore } from 'react'
import type { ClientState, RemoteClient } from '@/app/remote-client'
import { useRemoteDevices } from '@/app/use-remote-devices'
import type { RemoteDevices, RemoteSource, RemoteState } from '@/app-source/remote-source'
import { ConnectionRequests } from '@/components/remote/connection-request'
import type { ConnectionRequest, DeviceView, Permission, RemoteView } from '@/components/remote/remote-view'
import type { RemoteDirectoryDevice } from '@/generated/contracts'
import { otherDevices } from './device-list'

/** Incoming requests. The digits and the asking key go back unchanged with the decision. */
export function connectionRequests(source: RemoteSource, state: RemoteState): ConnectionRequest[] {
  const { status, stale, postponed } = state
  if (stale || status?.mode !== 'online' || !status.hostId) return []
  return status.pending
    .filter((item) => item.hostId === status.hostId)
    .map(({ requestId, clientId, label, digits, scopes, expiresAtMs }) => ({
      id: requestId,
      name: label,
      digits,
      expires: expiresAtMs,
      requested: scopes,
      postponed: !!postponed?.includes(requestId),
      postpone: () => source.postpone(requestId),
      review: () => source.review(requestId),
      decide: (approve, chosen, sessionControls = false) =>
        void source.submit({
          kind: 'decide',
          requestId,
          clientId,
          digits,
          approve,
          scopes: approve ? chosen : [],
          ...(approve && sessionControls ? { sessionControls: true } : {})
        })
    }))
}

/** Devices asking to use this computer, over whatever screen is open. */
export function IncomingRequests({ source }: { source: RemoteSource }) {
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

function computerStatus({ status, stale, busy }: RemoteState) {
  if (busy === 'disable') return 'Turning off…'
  if (busy === 'allow' || busy === 'resume' || status?.mode === 'connecting') return 'Connecting…'
  if (stale) return 'Status unknown'
  if (status?.mode === 'unavailable' && status.hostId) return 'Not reachable · Trying again'
  if (status?.mode !== 'online') return 'Connections off'
  const count = new Set(status.connected).size
  return count ? `Online · ${count === 1 ? '1 device' : `${count} devices`} connected` : 'Online'
}

export function remoteView(
  incoming: RemoteSource,
  host: RemoteState,
  client: RemoteClient,
  state: ClientState,
  now = Date.now()
): RemoteView {
  const { status } = state
  const directory = status?.snapshot ?? state.known
  const hostId = host.status?.hostId ?? undefined
  const clientId = status?.clientId ?? undefined
  const signedIn = !!clientId || !!hostId
  // An old list still names the devices. It cannot say who is online.
  const current = clientId ? !!status?.snapshot : host.status?.mode === 'online' && !host.stale
  const devices = (directory?.devices ?? host.status?.devices ?? []).map((device) =>
    current ? device : { ...device, online: false }
  )
  const mine = (device: RemoteDirectoryDevice) => device.endpointId === clientId || device.endpointId === hostId
  const own = devices.find(mine)
  const name = own?.label ?? status?.label ?? host.status?.label ?? status?.suggestedLabel ?? 'This computer'
  const hostName = name
  const allowed =
    host.busy !== 'disable' &&
    (host.busy === 'allow' || host.busy === 'resume' || !!(hostId && host.status && host.status.mode !== 'off'))
  const busy = !!state.busy || !!host.busy
  const blocked = signedIn ? undefined : (status?.message ?? host.status?.message ?? undefined)
  const signOut = () => {
    if (hostId || host.status?.mode === 'unavailable') void incoming.submit({ kind: 'signOut' })
    void client.run({ kind: 'signOut' })
  }
  const setup = clientId ? state.setup : undefined

  const others: DeviceView[] = otherDevices(devices, [clientId, hostId], now).map(
    ({ id, name, kind, keys, first, target, online, signedOut, presence }) => {
      const binding = directory?.bindings.find(
        (item) => item.clientId === clientId && item.hostId === target?.endpointId
      )
      const pending = state.pending?.hostId === target?.endpointId ? state.pending : undefined
      const grant = host.status?.grants.find((item) => keys.some((key) => key.endpointId === item.clientId))
      const accepts = !!target?.online
      const controls = grant?.sessionControls === true
      const canManage = !!grant && grant.scopes.includes('operate')
      return {
        id,
        name,
        kind,
        online,
        signedOut,
        status:
          !signedOut && !current
            ? 'Status unknown'
            : presence !== 'Online'
              ? presence
              : state.declined && state.declined === target?.endpointId
                ? 'Online · Declined or expired'
                : target && !binding && !pending
                  ? 'Online · Not connected yet'
                  : 'Online',
        open: binding?.active && accepts ? () => void client.show(binding.hostId, binding.requestId) : undefined,
        connect:
          target && accepts
            ? (scopes: Permission[]) => void client.run({ kind: 'request', hostId: target.endpointId, scopes })
            : undefined,
        waiting: pending && {
          digits: pending.digits,
          expires: pending.expiresAtMs,
          cancel: client.cancelRequest
        },
        granted: binding?.scopes,
        allowed: allowed ? grant?.scopes : undefined,
        manage:
          grant && (canManage || controls)
            ? {
                hostName,
                granted: controls,
                canGrant: canManage,
                change: (allow) =>
                  void incoming.submit({
                    kind: 'setSessionControls',
                    clientId: grant.clientId,
                    requestId: grant.requestId,
                    allow
                  })
              }
            : undefined,
        stopAccess: grant ? () => void incoming.submit({ kind: 'revoke', clientId: grant.clientId }) : undefined,
        rename: signedOut
          ? undefined
          : (label: string) => void client.run({ kind: 'rename', endpointId: first.endpointId, label }),
        remove: () => {
          // End access here at once instead of waiting for the directory.
          if (grant) void incoming.submit({ kind: 'revoke', clientId: grant.clientId })
          void client.run({ kind: 'forget', endpointId: first.endpointId })
        }
      }
    }
  )

  const stage = signedIn ? (setup ?? 'ready') : status && host.status ? 'signIn' : 'loading'
  // Signed in without an answer from the directory: the list below is old or missing.
  const unreachable = signedIn && !current ? (status?.message ?? undefined) : undefined
  const signInError = stage === 'signIn' && !blocked ? state.error : undefined
  return {
    stage,
    busy,
    error: signInError ? undefined : (state.error ?? host.error ?? blocked ?? unreachable),
    reset: blocked ? signOut : undefined,
    recovery: state.recovery,
    server: status?.origin ?? host.status?.origin ?? client.server(),
    username: status?.username ?? host.status?.username ?? undefined,
    suggestedName: status?.suggestedLabel ?? 'My computer',
    enrollment: {
      busy: !!state.busy,
      error: signInError,
      google: state.google,
      cancelGoogle: client.cancelGoogle,
      checkGoogle: client.checkGoogle,
      beginGoogle: client.beginGoogle,
      enable: (form) => void client.run({ kind: 'enable', ...form }),
      finishGoogle: (origin, label, code) => void client.run({ kind: 'googleEnable', origin, label, code })
    },
    computer: {
      name,
      kind: own?.kind,
      online: !host.stale && host.status?.mode === 'online',
      status: computerStatus(host),
      message: host.status?.message ?? undefined,
      allowed,
      allowBusy: allowed ? false : busy,
      allow: (on) => void incoming.submit({ kind: on ? (hostId ? 'resume' : 'allow') : 'disable' }),
      rename: (label) => {
        const endpointId = clientId ?? hostId
        if (endpointId) void client.run({ kind: 'rename', endpointId, label })
      }
    },
    devices: others,
    listed: current,
    requests: connectionRequests(incoming, host).filter((request) => request.postponed),
    activity: (host.status?.activity ?? []).map(({ id, label, device, kind, attached, offset, size }) => ({
      id,
      label,
      kind,
      attached,
      device: devices.find((item) => item.endpointId === device)?.label ?? 'Another device',
      progress: size ? Math.floor((offset / size) * 100) : undefined,
      stop: () => void incoming.submit({ kind: 'stopActivity', id })
    })),
    saved: client.saved,
    advance: client.advance,
    refresh: () => {
      void incoming.submit({ kind: 'status' })
      void client.retry()
    },
    signOut
  }
}

export function useRemoteView(remote: RemoteDevices): RemoteView {
  const { host, state, startup } = useRemoteDevices(remote)
  return { ...remoteView(remote.incoming, host, remote.client, state), startup }
}
