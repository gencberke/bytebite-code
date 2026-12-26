import type { ConnectionRequest, DeviceView, RemoteView } from './remote-view'

const nothing = () => {}
const later = () => Date.now() + 102_000

export const sampleRemote: RemoteView = {
  stage: 'ready',
  busy: false,
  server: 'https://gateway.example.net',
  username: 'berke',
  suggestedName: 'Berke’s MacBook Air',
  enrollment: {
    busy: false,
    checkGoogle: nothing,
    beginGoogle: nothing,
    cancelGoogle: nothing,
    finishGoogle: nothing,
    enable: nothing
  },
  computer: {
    name: 'Mac Air',
    kind: 'laptop',
    online: true,
    status: 'Online · 1 device connected',
    allowed: true,
    allowBusy: false,
    allow: nothing,
    rename: nothing
  },
  startup: { on: true, busy: false, change: nothing },
  devices: [
    {
      id: 'server',
      name: 'Mac Server',
      kind: 'desktop',
      online: true,
      status: 'Online',
      open: nothing,
      connect: nothing,
      rename: nothing,
      remove: nothing
    },
    {
      id: 'windows',
      name: 'Windows',
      kind: 'desktop',
      online: true,
      status: 'Online · Not connected yet',
      connect: nothing,
      rename: nothing,
      remove: nothing
    },
    {
      id: 'phone',
      name: 'iPhone',
      kind: 'phone',
      online: false,
      status: 'Offline · Last seen 2 hours ago',
      allowed: ['read', 'operate', 'respond'],
      stopAccess: nothing,
      rename: nothing,
      remove: nothing
    }
  ],
  listed: true,
  requests: [],
  activity: [],
  saved: nothing,
  advance: nothing,
  refresh: nothing,
  signOut: nothing
}

export function waitingFor(id: string): DeviceView[] {
  return sampleRemote.devices.map((device) =>
    device.id === id
      ? { ...device, status: 'Online', waiting: { digits: '48271093', expires: later(), cancel: nothing } }
      : device
  )
}

export const sampleRequest = (): ConnectionRequest => ({
  id: 'request',
  name: 'iPhone',
  digits: '48271093',
  expires: later(),
  requested: ['read', 'operate', 'respond', 'terminal'],
  postponed: false,
  postpone: nothing,
  review: nothing,
  decide: nothing
})
