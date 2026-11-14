import type { ProjectAdoptionView } from './project-adoption-view'
export const conflictingMove: ProjectAdoptionView = {
  title: 'Review the project notes',
  source: '/managed/workspaces/session-12',
  projects: [{ id: 'ledger', name: 'Ledger API', root: '/projects/ledger-api' }],
  preview: {
    destination: '/projects/ledger-api',
    phase: 'preview',
    files: [
      { path: 'README.md', conflict: true },
      { path: 'notes.txt', conflict: false }
    ]
  }
}
export const movingSession: ProjectAdoptionView = {
  ...conflictingMove,
  preview: {
    ...conflictingMove.preview!,
    phase: 'moving',
    files: conflictingMove.preview!.files.map((file) => ({ ...file, choice: 'keep-destination' }))
  }
}
export const unavailableMove: ProjectAdoptionView = {
  ...conflictingMove,
  preview: {
    ...conflictingMove.preview!,
    files: [],
    blockedReason: 'This provider cannot continue the conversation at another workspace. Nothing has moved.'
  }
}
