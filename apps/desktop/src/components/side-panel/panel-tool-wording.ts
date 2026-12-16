// Wording shared by the tab strip, Open page and older design fixtures.

export const changesToolWording = { title: 'Changes', description: 'Uncommitted files in this workspace' }

export const noGitSummary = 'No Git'
export const changesUnavailableSummary = 'Changes unavailable'
export const changesLoadingSummary = 'Loading changes…'
export const newTabTitle = 'New tab'
export const subagentsTitle = 'Subagents'

export function changedFilesSummary(files: number, truncated = false) {
  if (truncated) return files > 0 ? `At least ${files} ${files === 1 ? 'file' : 'files'}` : 'Incomplete changes'
  return files === 0 ? 'No changes' : files === 1 ? '1 file' : `${files} files`
}
