import { useSyncExternalStore } from 'react'
import type { RemoteSource, RemoteState } from '@/app-source/remote-source'
import type { HostView } from '@/components/remote/remote-view'

export function hostView(source: RemoteSource, state: RemoteState): HostView {
  const { status, stale, busy, invitation } = state
  const live = busy !== 'disable' && busy !== 'signOut' && !stale && status?.mode === 'online' && !!status.hostId
  const origin = status?.origin ?? ''
  const hostId = status?.hostId
  const enabled =
    !!stale ||
    busy === 'enable' ||
    busy === 'googleEnable' ||
    busy === 'resume' ||
    Boolean(status && status.mode !== 'off' && (hostId || status.mode === 'connecting'))
  return {
    mode: stale ? 'unknown' : (status?.mode ?? 'unknown'),
    enabled,
    live,
    busy,
    message: status?.message ?? undefined,
    error: state.error,
    registration: state.registration,
    recovery: state.recovery,
    origin,
    label: status?.label ?? undefined,
    username: status?.username ?? undefined,
    key: hostId ?? undefined,
    connected: live ? status.connected.length : 0,
    revocations: status?.pendingRevocations ?? 0,
    invitation:
      live && origin && invitation && invitation.hostId === hostId && !status.pending.length
        ? {
            code: invitation.code,
            expires: invitation.expiresAtMs,
            url: origin + '/#' + new URLSearchParams({ pair: invitation.code, host: invitation.hostId })
          }
        : undefined,
    requests: live
      ? status.pending
          .filter((item) => item.hostId === hostId)
          .map(({ requestId, clientId, label, digits, scopes, expiresAtMs }) => ({
            id: requestId,
            key: clientId,
            label,
            digits,
            requested: scopes,
            expires: expiresAtMs,
            decide: (approve, chosen) =>
              void source.submit({
                kind: 'decide',
                requestId,
                clientId,
                digits,
                approve,
                scopes: approve ? chosen : []
              })
          }))
      : [],
    paired: (status?.grants ?? []).map(({ clientId, label, scopes }) => ({
      id: clientId,
      label,
      rights: scopes,
      connected: live && status.connected.includes(clientId),
      revoke: () => void source.submit({ kind: 'revoke', clientId })
    })),
    devices: (status?.devices ?? [])
      .filter((device) => device.endpointId !== hostId)
      .map(({ endpointId, label, role, online, suspended }) => ({
        id: endpointId,
        label,
        role,
        online: live && online,
        suspended,
        suspend: () => void source.submit({ kind: 'suspend', endpointId })
      })),
    activity: (status?.activity ?? []).map(({ id, label, device, kind, attached, offset, size }) => ({
      id,
      label,
      kind,
      attached,
      device: status?.grants.find((grant) => grant.clientId === device)?.label ?? device,
      progress: size ? Math.floor((offset / size) * 100) : undefined,
      stop: () => void source.submit({ kind: 'stopActivity', id })
    })),
    google: state.google,
    checkGoogle: source.checkGoogle,
    beginGoogle: source.beginGoogle,
    cancelGoogle: source.cancelGoogle,
    finishGoogle: source.finishGoogle,
    dismissRecovery: source.dismissRecovery,
    enable: (form) => void source.submit({ kind: 'enable', ...form }),
    disable: () => void source.submit({ kind: 'disable' }),
    resume: () => void source.submit({ kind: 'resume' }),
    signOut: () => void source.submit({ kind: 'signOut' }),
    invite: () => void source.submit({ kind: 'invite' }),
    refresh: () => void source.submit({ kind: 'status' })
  }
}

export function useHostView(source: RemoteSource) {
  return hostView(source, useSyncExternalStore(source.subscribe, source.read))
}
