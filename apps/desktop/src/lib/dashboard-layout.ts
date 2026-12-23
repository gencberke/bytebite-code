export const dashboardLayouts = ['overview', 'reading'] as const
export type DashboardLayout = (typeof dashboardLayouts)[number]

export type DashboardDisplay = {
  layout: DashboardLayout
  /** The project in the reader, or the one Overview's questions are about. */
  selectedProject?: string
  /** Usage shows only the tightest limit. */
  usageFolded?: boolean
}

// Keep the question's default context aligned with the visible recap, including after a project ages out.
export function dashboardProject({ layout, selectedProject }: DashboardDisplay, ids: string[]) {
  if (selectedProject && ids.includes(selectedProject)) return selectedProject
  return layout === 'reading' ? ids[0] : undefined
}
