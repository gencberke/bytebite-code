export const dashboardLayouts = ['overview', 'priorities', 'reading'] as const
export type DashboardLayout = (typeof dashboardLayouts)[number]

export type DashboardDisplay = {
  layout: DashboardLayout
  /** A full-page reader temporarily covers the chosen layout. Empty selects the first recent project. */
  focusProject?: string
  /** The project selected in the split reader or expanded in Priorities. */
  selectedProject?: string
}

// Keep the question's default context aligned with the visible recap, including after a project ages out.
export function dashboardProject({ layout, focusProject, selectedProject }: DashboardDisplay, ids: string[]) {
  if (focusProject !== undefined) return ids.includes(focusProject) ? focusProject : ids[0]
  if (layout === 'overview') return undefined
  if (selectedProject && ids.includes(selectedProject)) return selectedProject
  return layout === 'reading' ? ids[0] : undefined
}
