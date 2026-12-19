import { useEffect, useMemo, useState } from 'react'
import type { FileMentionItem, FileMentionsView, MentionPaths } from './composer-view'

export function fileTokenAt(draft: string, position: number) {
  let start = position
  while (start > 0 && !/\s/.test(draft[start - 1]!)) start--
  return draft[start] === '@' && start < position ? { start, query: draft.slice(start + 1, position) } : undefined
}

// A Markdown link in the prompt, following T3 Code's composerTrigger.ts.
// Encode the destination once, including literal percent signs and Markdown delimiters.
export function fileMention(path: string) {
  const label = path.slice(path.lastIndexOf('/') + 1).replace(/[\\[\]]/g, '\\$&')
  const destination = encodeURI(path).replace(/[()?#:]/g, (char) => '%' + char.charCodeAt(0).toString(16).toUpperCase())
  return `[${label}](${destination}) `
}

function matches(paths: MentionPaths, query: string) {
  const needle = query.toLowerCase()
  const groups: FileMentionItem[][] = [[], [], [], []]
  for (const folder of [false, true]) {
    for (const path of folder ? paths.folders : paths.files) {
      const lower = path.toLowerCase()
      if (!lower.includes(needle)) continue
      const split = path.lastIndexOf('/') + 1
      const name = lower.slice(lower.lastIndexOf('/') + 1)
      const rank = name === needle || lower === needle ? 0 : name.startsWith(needle) ? 1 : name.includes(needle) ? 2 : 3
      const group = groups[rank]!
      if (group.length < 80)
        group.push({
          kind: 'path',
          folder,
          path,
          id: 'path:' + path,
          token: path.slice(split),
          description: path.slice(0, split)
        })
    }
  }
  return groups.flat().slice(0, 80)
}

// One snapshot per menu opening. Filtering is local and a target change hides
// the previous list synchronously, including while the next read is pending.
export function useFileMentions(view: FileMentionsView | undefined, query: string | undefined) {
  const load = query === undefined ? undefined : view?.load
  const [attempt, setAttempt] = useState(0)
  const request = useMemo(() => ({ load, attempt }), [load, attempt])
  const [reply, setReply] = useState<{ request: typeof request; paths: MentionPaths | null }>()
  useEffect(() => {
    if (!load) {
      setReply(undefined)
      return
    }
    let current = true
    const finish = (paths: MentionPaths | null) => {
      if (current) setReply({ request, paths })
    }
    void load().then(finish, () => finish(null))
    return () => {
      current = false
    }
  }, [load, request])
  const paths = reply?.request === request ? reply.paths : undefined
  const items = useMemo(() => (paths && query !== undefined ? matches(paths, query) : []), [paths, query])
  if (!load) return { items, status: 'Choose a workspace to mention files.' }
  if (paths === undefined) return { items, status: 'Finding workspace files…' }
  if (!paths) return { items, status: 'Could not list workspace files.', onRetry: () => setAttempt(attempt + 1) }
  return {
    items,
    status: paths.partial
      ? 'Only part of the workspace was searched.'
      : items.length
        ? undefined
        : 'No matching files or folders.'
  }
}
