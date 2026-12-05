// How the Changes panel names the layer a changed file is in.

export const changeLayerLabels = { staged: 'Staged', unstaged: 'Unstaged', untracked: 'Untracked', conflict: 'Conflict' }

/** Headings that group the workspace's changed files by layer, in the order shown. */
export const changeLayerHeadings: Record<string, string> = {
  conflict: 'Conflicts',
  staged: 'Staged',
  unstaged: 'Unstaged',
  untracked: 'Untracked'
}
