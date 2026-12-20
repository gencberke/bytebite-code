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

const limit = 80

function matchRank(path: string, needle: string) {
  const start = path.lastIndexOf('/') + 1
  if (path === needle || (path.length - start === needle.length && path.endsWith(needle))) return 0
  if (path.startsWith(needle, start)) return 1
  return path.includes(needle, start) ? 2 : 3
}

function matches(paths: MentionPaths, lower: string[], needle: string) {
  // Rank by index and build only the rows that will be displayed.
  function item(i: number): FileMentionItem {
    const folder = i >= paths.files.length
    const path = folder ? paths.folders[i - paths.files.length]! : paths.files[i]!
    const split = path.lastIndexOf('/') + 1
    return {
      kind: 'path',
      folder,
      path,
      id: 'path:' + path,
      token: path.slice(split),
      description: path.slice(0, split)
    }
  }

  if (!needle) {
    const length = Math.min(limit, paths.files.length + paths.folders.length)
    return Array.from({ length }, (_, i) => item(i))
  }
  const groups: number[][] = [[], [], [], []]
  for (let i = 0; i < lower.length; i++) {
    const path = lower[i]!
    if (!path.includes(needle)) continue
    const group = groups[matchRank(path, needle)]!
    if (group.length < limit) group.push(i)
    if (groups[0]!.length === limit) break
  }
  return groups.flat().slice(0, limit).map(item)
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
  const needle = query?.toLowerCase()
  // Build on the first nonempty query and retain it for this snapshot,
  // including when the user backspaces to a bare @.
  const lower = useMemo(() => {
    let cached: string[] | undefined
    return () => (cached ??= paths?.files.concat(paths.folders).map((path) => path.toLowerCase()) ?? [])
  }, [paths])
  const items = useMemo(
    () => (paths && needle !== undefined ? matches(paths, needle ? lower() : [], needle) : []),
    [paths, lower, needle]
  )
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
