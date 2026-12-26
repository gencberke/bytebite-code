import type { RemoteClient } from '@/app/remote-client'
import type { RemoteHostAction, RemoteHostResult, RemoteHostStatus } from '@/generated/contracts'

export type RemoteTransport = { host(action: RemoteHostAction): Promise<RemoteHostResult> }
export type RemoteState = {
  status?: RemoteHostStatus
  busy?: RemoteHostAction['kind']
  stale?: boolean
  error?: string
  /** Why the last approval did not take effect. */
  unapproved?: string
  /** Requests set aside. They stay in the device list until they expire. */
  postponed?: readonly string[]
}

/** Connections other devices make to this computer. */
export interface RemoteSource {
  read(): RemoteState
  subscribe(listener: () => void): () => void
  submit(action: RemoteHostAction): Promise<void>
  postpone(requestId: string): void
  review(requestId: string): void
  acknowledge(): void
}

/** Opening ByteBite Code when its user signs in to the system. */
export interface StartupSource {
  /** Absent where this build cannot be opened at sign-in. */
  read(): Promise<boolean | null>
  change(on: boolean): Promise<void>
}

/** Both directions of remote access: what may open this computer and what it opens. */
export type RemoteDevices = { incoming: RemoteSource; client: RemoteClient; startup?: StartupSource }
