import { useEffect, useRef, useState, useSyncExternalStore } from 'react'
import type { RemoteDevices, RemoteState, StartupSource } from '@/app-source/remote-source'
import type { ClientState } from './remote-client'

/** The system owns this setting, so every change reads it back. */
function useStartup(source?: StartupSource) {
  const [on, setOn] = useState<boolean | null>(null)
  const [busy, setBusy] = useState(false)
  useEffect(() => {
    let current = true
    void source
      ?.read()
      .then((value) => current && setOn(value))
      .catch(() => {})
    return () => {
      current = false
    }
  }, [source])
  if (!source || on === null) return undefined
  return {
    on,
    busy,
    change: (next: boolean) => {
      setBusy(true)
      void source
        .change(next)
        .catch(() => {})
        .then(source.read)
        .then(setOn, () => {})
        .finally(() => setBusy(false))
    }
  }
}

/** Computers that signed in twice before devices had one identity join their two keys once. */
export function needsJoining(host: RemoteState, state: ClientState) {
  const devices = state.status?.snapshot?.devices
  if (!devices || host.busy || host.stale || host.status?.mode !== 'online') return false
  const accepting = devices.find((device) => device.endpointId === host.status?.hostId)
  const opening = devices.find((device) => device.endpointId === state.status?.clientId)
  return !!accepting?.deviceId && !!opening?.deviceId && accepting.deviceId !== opening.deviceId
}

/** Both directions of remote access, kept current while a view shows them. */
export function useRemoteDevices({ incoming, client, startup: source }: RemoteDevices) {
  const startup = useStartup(source)
  const host = useSyncExternalStore(incoming.subscribe, incoming.read)
  const state = useSyncExternalStore(client.subscribe, client.read)
  useEffect(() => client.watchDevices(), [client])
  const joining = needsJoining(host, state)
  const joined = useRef(false)
  useEffect(() => {
    if (!joining || joined.current) return
    joined.current = true
    void incoming.submit({ kind: 'allow' })
  }, [joining, incoming])
  return { host, state, startup }
}
