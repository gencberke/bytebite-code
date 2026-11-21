export interface WorkspaceSource {
  readonly managedWorkspace: string
  /** The host explicitly seeded a plain workspace for a native fixture. */
  readonly fixtureFolder?: boolean
}
