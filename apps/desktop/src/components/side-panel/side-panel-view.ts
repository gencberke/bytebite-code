/** A tool the side panel shows beside a Session. Changes is the only one the app has. */
export type PanelToolId = 'changes' | 'browser' | 'files'

export type PanelToolView = {
  id: PanelToolId
  title: string
  description: string
  /** What the tool holds now ("3 files"), once it is known. */
  summary?: string
  counts?: { additions: number; deletions: number }
  /** Shown as a later tool, not offered (fixtures only). */
  planned?: boolean
}
