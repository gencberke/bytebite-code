import type { RemoteHostAction, RemoteHostResult, RemoteHostStatus } from '@/generated/contracts'

export type RemoteTransport = {
  host(action: RemoteHostAction): Promise<RemoteHostResult>
  openClient(origin: string): Promise<void>
  openAuthorization(url: string): Promise<void>
}
export type RemoteState = {
  status?: RemoteHostStatus
  busy?: RemoteHostAction['kind']
  google?: 'available' | 'opening' | 'code'
  stale?: boolean
  error?: string
  registration?: { origin: string; username: string }
  recovery?: string
  invitation?: Extract<RemoteHostResult, { kind: 'invitation' }>
}

export interface RemoteSource {
  read(): RemoteState
  subscribe(listener: () => void): () => void
  submit(action: RemoteHostAction): Promise<void>
  checkGoogle(origin: string): Promise<void>
  beginGoogle(): Promise<void>
  cancelGoogle(keepServer?: boolean): void
  finishGoogle(origin: string, label: string, code: string): Promise<void>
  dismissRecovery(): void
  openClient(origin: string): Promise<void>
  clientOrigin(): string
}
