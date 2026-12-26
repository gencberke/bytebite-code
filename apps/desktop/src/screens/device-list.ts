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

/** Every device but this one: what stays online first, signed-out ones last. */
export function otherDevices(devices: RemoteDirectoryDevice[], own: readonly (string | undefined)[], now: number) {
  return [...grouped(devices).values()]
    .filter((keys) => !keys.some((key) => own.includes(key.endpointId)))
    .map((keys) => {
      const target = keys.find((key) => key.role === 'host' && !key.suspended)
      const first = target ?? keys[0]!
      const online = keys.some((key) => key.online && !key.suspended)
      const signedOut = keys.every((key) => key.suspended)
      const computer = !!target || first.kind === 'desktop' || first.kind === 'laptop'
      return {
        id: first.deviceId ?? first.endpointId,
        name: first.label,
        kind: first.kind,
        keys,
        first,
        target,
        online,
        signedOut,
        computer,
        presence: signedOut
          ? 'Signed out'
          : !online
            ? lastSeen(Math.max(...keys.map((key) => key.lastSeenMs)), now)
            : computer && !target?.online
              ? 'Online · Connections are off on that computer'
              : 'Online'
      }
    })
    .sort((a, b) => Number(a.signedOut) - Number(b.signedOut) || Number(b.online) - Number(a.online))
}
