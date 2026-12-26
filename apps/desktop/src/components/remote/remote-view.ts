export const permissions = {
  read: 'Read projects, sessions, messages and changes',
  operate: 'Start new sessions, send messages and stop turns',
  respond: 'Answer questions and decide approvals',
  fileRead: 'Browse and download workspace files',
  fileWrite: 'Upload and replace workspace files',
  terminal: 'Run an interactive shell',
  import: 'Review and import provider sessions in existing projects'
}
export type Permission = keyof typeof permissions
export type Enrollment = { origin: string; label: string; username: string; password: string; register: boolean }
export type Pairing = {
  id: string
  label: string
  key: string
  digits: string
  expires: number
  requested: Permission[]
  decide(approve: boolean, chosen: Permission[]): void
}
export type HostView = {
  mode: 'unknown' | 'off' | 'connecting' | 'online' | 'unavailable'
  enabled: boolean
  live: boolean
  busy?: string
  google?: 'available' | 'opening' | 'code'
  message?: string
  error?: string
  registration?: { origin: string; username: string }
  recovery?: string
  origin: string
  username?: string
  label?: string
  key?: string
  connected: number
  revocations: number
  invitation?: { code: string; url: string; expires: number }
  requests: Pairing[]
  paired: { id: string; label: string; connected: boolean; rights: Permission[]; revoke(): void }[]
  devices: { id: string; label: string; online: boolean; suspended: boolean; role: string; suspend(): void }[]
  activity: {
    id: string
    device: string
    label: string
    kind: string
    attached: boolean
    progress?: number
    stop(): void
  }[]
  checkGoogle(origin: string): void
  beginGoogle(): void
  cancelGoogle(keepServer?: boolean): void
  finishGoogle(origin: string, label: string, code: string): void
  dismissRecovery(): void
  enable(form: Enrollment): void
  disable(): void
  resume(): void
  signOut(): void
  invite(): void
  refresh(): void
}

export function hostLabel(view: HostView) {
  if (view.busy === 'disable') return 'Turning off…'
  if (view.busy === 'enable' || view.busy === 'googleEnable' || view.busy === 'resume') return 'Connecting…'
  if (view.mode === 'unknown') return 'Checking access…'
  if (view.mode === 'off') return 'Off'
  if (view.mode === 'connecting') return 'Connecting…'
  if (!view.live) return 'Offline'
  return view.connected ? `Online · ${view.connected} connected` : 'Online'
}
