import type { ClientState, RemoteClient } from '@/app/remote-client'
import { useRemoteDevices } from '@/app/use-remote-devices'
import type { RemoteDevices, RemoteSource, RemoteState } from '@/app-source/remote-source'
import type { ConnectionRequest, DeviceView, Permission, RemoteView } from '@/components/remote/remote-view'
import type { RemoteDirectoryDevice } from '@/generated/contracts'

const minute = 60_000
function lastSeen(at: number, now: number) {
  const minutes = Math.floor((now - at) / minute)
  if (minutes < 2) return 'Offline · Last seen just now'
  if (minutes < 60) return `Offline · Last seen ${minutes} minutes ago`
  const hours = Math.floor(minutes / 60)
  if (hours < 24) return `Offline · Last seen ${hours === 1 ? 'an hour' : `${hours} hours`} ago`
  const days = Math.floor(hours / 24)
  return `Offline · Last seen ${days === 1 ? 'yesterday' : `${days} days ago`}`
}

/** One entry per device: a computer has one key to accept connections and one to open others. */
function grouped(devices: RemoteDirectoryDevice[]) {
  const groups = new Map<string, RemoteDirectoryDevice[]>()
  for (const device of devices) {
    const id = device.deviceId ?? device.endpointId
    groups.set(id, [...(groups.get(id) ?? []), device])
  }
  return groups
}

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
      decide: (approve, chosen) =>
        void source.submit({ kind: 'decide', requestId, clientId, digits, approve, scopes: approve ? chosen : [] })
    }))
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
  const groups = grouped(devices)
  const mine = (device: RemoteDirectoryDevice) => device.endpointId === clientId || device.endpointId === hostId
  const own = devices.find(mine)
  const name = own?.label ?? status?.label ?? host.status?.label ?? status?.suggestedLabel ?? 'This computer'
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

  const others: DeviceView[] = [...groups.values()]
    .filter((keys) => !keys.some(mine))
    .map((keys) => {
      const target = keys.find((key) => key.role === 'host' && !key.suspended)
      const first = target ?? keys[0]!
      const online = keys.some((key) => key.online && !key.suspended)
      const signedOut = keys.every((key) => key.suspended)
      const binding = directory?.bindings.find(
        (item) => item.clientId === clientId && item.hostId === target?.endpointId
      )
      const pending = state.pending?.hostId === target?.endpointId ? state.pending : undefined
      const grant = host.status?.grants.find((item) => keys.some((key) => key.endpointId === item.clientId))
      const accepts = !!target?.online
      return {
        id: first.deviceId ?? first.endpointId,
        name: first.label,
        kind: first.kind,
        online,
        signedOut,
        status: signedOut
          ? 'Signed out'
          : !current
            ? 'Status unknown'
            : !online
              ? lastSeen(Math.max(...keys.map((key) => key.lastSeenMs)), now)
              : state.declined && state.declined === target?.endpointId
                ? 'Online · Declined or expired'
                : target && !accepts
                  ? 'Online · Connections are off on that computer'
                  : target && !binding && !pending
                    ? 'Online · Not connected yet'
                    : !target && (first.kind === 'desktop' || first.kind === 'laptop')
                      ? 'Online · Connections are off on that computer'
                      : 'Online',
        open:
          binding?.active && accepts
            ? () => void client.run({ kind: 'connect', hostId: binding.hostId, grantId: binding.requestId })
            : undefined,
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
    })
    .sort((a, b) => Number(!!a.signedOut) - Number(!!b.signedOut) || Number(b.online) - Number(a.online))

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
