/** The selected excerpt is a snapshot. A later workspace change cannot change its contents. */
export type ReviewComment = {
  path: string
  layer: string
  sectionIndex: number
  label: string
  diff: string
  comment: string
}

export function reviewComment(value: unknown): ReviewComment | undefined {
  if (!value || typeof value !== 'object') return
  const { path, layer, sectionIndex, label, diff, comment } = value as Partial<ReviewComment>
  // Git uses slash-delimited relative paths. A backslash can be part of a POSIX file name.
  if (
    typeof path !== 'string' ||
    !path ||
    path.length > 2048 ||
    /[\r\n\0]/.test(path) ||
    path.split('/').some((part) => !part || part === '.' || part === '..') ||
    typeof layer !== 'string' ||
    !['staged', 'unstaged', 'untracked', 'conflict'].includes(layer) ||
    typeof sectionIndex !== 'number' ||
    !Number.isSafeInteger(sectionIndex) ||
    sectionIndex < 0 ||
    typeof label !== 'string' ||
    !/^[+−]?[1-9]\d{0,15}(?:–[+−]?[1-9]\d{0,15})?$/.test(label) ||
    typeof comment !== 'string' ||
    !comment.trim() ||
    comment.length > 16_000 ||
    typeof diff !== 'string' ||
    diff.length > 32_000 ||
    !/^@@ -\d+,\d+ \+\d+,\d+ @@\n[ +-]/.test(diff)
  )
    return
  return Object.freeze({ path, layer, sectionIndex, label, diff, comment })
}

/** Keep literal paths, Markdown and source code inside a fence longer than
 * any embedded run, following T3's formatReviewCommentFence. */
function snapshot(value: ReviewComment) {
  const { path, layer, sectionIndex, label, comment, diff } = value
  const note = comment.replace(/\r\n?|\n/g, '\n    ')
  const body = `${path} (${layer}, section ${sectionIndex + 1}, ${label})\n    ${note}\n\n${diff}`
  let width = 3
  for (const run of body.matchAll(/`+/g)) width = Math.max(width, run[0].length + 1)
  const fence = '`'.repeat(width)
  return `${fence}\n${body}\n${fence}`
}

export function messageWithComments(text: string, comments?: ReviewComment[]) {
  if (!comments?.length) return text
  return [text, 'Review comments', ...comments.map(snapshot)].filter(Boolean).join('\n\n')
}
