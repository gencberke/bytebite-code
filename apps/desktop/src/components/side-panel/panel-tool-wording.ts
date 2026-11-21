// How the side panel's tool list words the Changes tool and what it holds.

export const changesToolWording = { title: 'Changes', description: 'Uncommitted files in this workspace' }

export const noGitSummary = 'No Git'

export function changedFilesSummary(files: number) {
  return files === 0 ? 'No changes' : files === 1 ? '1 file' : `${files} files`
}
