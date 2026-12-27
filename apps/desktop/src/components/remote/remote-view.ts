import { DesktopIcon, LaptopIcon, PhoneIcon } from '@/components/ui/icons'

export type DeviceKind = 'desktop' | 'laptop' | 'phone' | 'tablet' | 'browser'
export const permissions = {
  read: 'Read projects, sessions, messages and changes',
  operate: 'Start new sessions, send messages and stop turns',
  respond: 'Answer questions and decide approvals',
  fileRead: 'Browse and download workspace files',
  fileWrite: 'Upload and replace workspace files',
  terminal: 'Use a terminal',
  import: 'Review and import provider sessions in existing projects'
}
export type Permission = keyof typeof permissions
/** Sessions and requests. Files and terminal are a separate choice. */
export const usualPermissions: Permission[] = ['read', 'operate', 'respond']

export const deviceIcon = (kind?: DeviceKind) =>
  kind === 'phone' || kind === 'tablet' ? PhoneIcon : kind === 'laptop' ? LaptopIcon : DesktopIcon

export type Enrollment = { origin: string; label: string; username: string; password: string; register: boolean }
export type EnrollmentView = {
  busy: boolean
  error?: string
  google?: 'available' | 'opening' | 'code'
  checkGoogle(origin: string): void
  beginGoogle(): void
  cancelGoogle(): void
  finishGoogle(origin: string, label: string, code: string): void
  enable(form: Enrollment): void
}

/** Another device asks to use this computer. */
export type ConnectionRequest = {
  id: string
  name: string
  digits: string
  expires: number
  requested: Permission[]
  postponed: boolean
  postpone(): void
  review(): void
  decide(approve: boolean, chosen: Permission[], sessionControls?: boolean): void
}

export type DeviceView = {
  id: string
  name: string
  kind?: DeviceKind
  online: boolean
  status: string
  /** This device was signed out and has to sign in again. */
  signedOut?: boolean
  open?(): void
  connect?(rights: Permission[]): void
  /** What this computer may already do there. */
  granted?: Permission[]
  /** The request this computer sent and still waits for. */
  waiting?: { digits: string; expires: number; cancel(): void }
  /** What the device may do on this computer. */
  allowed?: Permission[]
  /** Host-local consent for Session management on this exact grant. */
  manage?: {
    hostName: string
    granted: boolean
    canGrant: boolean
    change(allow: boolean): void
  }
  stopAccess?(): void
  rename?(name: string): void
  remove(): void
}

export type RemoteView = {
  stage: 'loading' | 'signIn' | 'name' | 'add' | 'ready'
  busy: boolean
  error?: string
  /** Present when a saved sign-in cannot be used and blocks a new one. */
  reset?(): void
  recovery?: string
  server: string
  username?: string
  enrollment: EnrollmentView
  /** Offered as this computer's name before the first sign-in. */
  suggestedName: string
  computer: {
    name: string
    kind?: DeviceKind
    online: boolean
    status: string
    message?: string
    allowed: boolean
    /** Turning access off always works, even during another request. */
    allowBusy: boolean
    allow(on: boolean): void
    rename(name: string): void
  }
  /** Present where the system can open ByteBite Code at sign-in. */
  startup?: { on: boolean; busy: boolean; change(on: boolean): void }
  devices: DeviceView[]
  /** False until a directory answers: an empty list then says nothing. */
  listed: boolean
  requests: ConnectionRequest[]
  activity: {
    id: string
    device: string
    label: string
    kind: string
    attached: boolean
    progress?: number
    stop(): void
  }[]
  saved(): void
  advance(to?: 'add'): void
  refresh(): void
  signOut(): void
}

export const sessionManagementDescription =
  'Rename, pin, mark unread, fork, archive and restore sessions, choose harnesses for new sessions and select models, attach files to messages, edit or remove queued messages, resume or steer work, and stop subagents when archiving.'
