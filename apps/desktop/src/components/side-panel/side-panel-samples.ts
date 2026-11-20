// Fixed data for side panel fixtures.
import { filesByScope } from '@/components/changes-panel/changes-samples'
import type { PanelToolView } from './side-panel-view'

const files = filesByScope.all ?? []

/** Changes as the tool list shows it beside the Changes fixtures' Session. */
export const changesTool: PanelToolView = {
  id: 'changes',
  title: 'Changes',
  description: 'Files this session changed, by turn',
  summary: `${files.length} files`,
  counts: {
    additions: files.reduce((sum, file) => sum + file.additions, 0),
    deletions: files.reduce((sum, file) => sum + file.deletions, 0)
  }
}

export const workspaceChangesTool: PanelToolView = {
  id: 'changes',
  title: 'Changes',
  description: 'Uncommitted files in this workspace',
  summary: '5 files'
}

/** Tools the owner named for later (2026-11-20). Not offered: the app has no such capability yet. */
export const plannedTools: PanelToolView[] = [
  { id: 'browser', title: 'Browser', description: 'Pages the agent opens, beside the conversation', planned: true },
  { id: 'files', title: 'Files', description: "The workspace's files", planned: true }
]
