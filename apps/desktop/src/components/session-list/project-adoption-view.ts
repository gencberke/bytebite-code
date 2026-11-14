/** Pending M1 move presentation; source/engine types are mapped by the screen. */
export type ProjectAdoptionView = {
  title: string
  source: string
  projects: { id: string; name: string; root: string }[]
  preview?: {
    destination: string
    phase: 'preview' | 'moving' | 'moved' | 'failed'
    files: { path: string; conflict: boolean; choice?: 'keep-destination' | 'use-session' }[]
    error?: string
    blockedReason?: string
  }
}
