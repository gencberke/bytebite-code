import type { WorkspaceFilesSource } from '@/app-source/workspace-files-source'
import type { WorkspaceChangesState } from '@/app-source/workspace-changes-source'
import type { FileTreeRowView, FileTreeState, FileChangeMark } from '@/components/files-panel/files-view'
import {
  folderLimit,
  folderReadFailed,
  loadingFiles,
  loadMore,
  pageReadFailed,
  staleFolder,
  unavailableEntry,
  unavailableSymlink,
  unavailableWorkspace
} from '@/components/files-panel/files-wording'

/** A row for a folder's listing: Load more, loading, or a failed read. */
type Listing = { kind: NonNullable<FileTreeRowView['action']>['kind']; name: string; retry?: boolean }

/**
 * `workspaceTreeView` for one panel, building the rows again only when something they show has
 * changed. The source changes its folders in place and announces every read, so a refresh of many
 * open folders would otherwise build every row once for each of them.
 */
export function workspaceTreeReader(): typeof workspaceTreeView {
  let shown: { reads: unknown[]; view: FileTreeState } | undefined
  return (tree, changes) => {
    const reads: unknown[] = [tree.selected, tree.unavailable, changes?.snapshot?.data, tree.folders.size]
    for (const [path, { page, pending, error, retryMore }] of tree.folders) {
      const more = !!page?.nextCursor
      // Reading again shows on the rows only where there are none yet, or more to load.
      reads.push(path, page?.entries, more, pending && (more || !page?.entries.length), error, retryMore)
    }
    reads.push(...tree.expanded)
    if (shown?.reads.length !== reads.length || !shown.reads.every((value, index) => Object.is(value, reads[index])))
      shown = { reads, view: workspaceTreeView(tree, changes) }
    return shown.view
  }
}

export function workspaceTreeView(
  { folders, expanded, selected, unavailable }: ReturnType<WorkspaceFilesSource['tree']>,
  changes?: WorkspaceChangesState
): FileTreeState {
  const root = folders.get('')
  if (!root?.page) {
    if (unavailable && !root?.pending) return { kind: 'error', message: unavailableWorkspace, retry: true }
    if (root?.error)
      return {
        kind: 'error',
        message:
          root.error === 'workspaceUnavailable'
            ? unavailableWorkspace
            : root.error === 'folderLimit'
              ? folderLimit
              : folderReadFailed,
        // A folder limit stays the same on another read.
        retry: root.error !== 'folderLimit'
      }
    return { kind: 'loading' }
  }

  const marks = new Map<string, FileChangeMark>()
  const changedFolders = new Set<string>()
  const data = changes?.snapshot?.data
  if (data?.kind === 'ready') {
    for (const file of data.files) {
      if (file.change !== 'deleted') marks.set(file.path, file.layer === 'untracked' ? 'untracked' : file.change)
      let slash = file.path.lastIndexOf('/')
      while (slash > 0) {
        changedFolders.add(file.path.slice(0, slash))
        slash = file.path.lastIndexOf('/', slash - 1)
      }
    }
  }

  const rows: FileTreeRowView[] = []
  const listing = (path: string, depth: number, at: number, of: number, row: Listing, id = `\0${path}`) =>
    rows.push({
      id,
      kind: 'file',
      name: row.name,
      depth,
      position: at,
      siblings: of,
      action: { folder: path, kind: row.kind },
      retry: row.retry
    })
  const visit = (path: string, depth: number) => {
    const folder = folders.get(path)
    const entries = folder?.page?.entries ?? []
    const error = folder?.error
    const limited = error === 'folderLimit'
    // A refresh that failed keeps the previous entries under its message; a failed page ends them.
    const stale: Listing | undefined =
      error && !folder.retryMore
        ? { kind: 'error', name: limited ? folderLimit : staleFolder, retry: !limited }
        : undefined
    const tail: Listing | undefined =
      folder?.pending && (folder.page?.nextCursor || !entries.length)
        ? { kind: 'loading', name: loadingFiles }
        : error && folder.retryMore
          ? { kind: 'error', name: limited ? folderLimit : pageReadFailed, retry: !limited }
          : folder?.page?.nextCursor
            ? { kind: 'more', name: loadMore }
            : undefined
    const first = Number(!!stale)
    const siblings = first + entries.length + Number(!!tail)
    if (stale) listing(path, depth, 1, siblings, stale, `\0${path}\0stale`)
    entries.forEach((entry, index) => {
      const isFolder = entry.kind === 'directory'
      const open = isFolder && expanded.has(entry.path)
      const child = folders.get(entry.path)
      const initialError = open && !child?.page ? child?.error : undefined
      rows.push({
        id: entry.path,
        name: entry.name,
        depth,
        kind: isFolder ? 'folder' : 'file',
        expanded: open,
        position: first + index + 1,
        siblings,
        children: initialError ? 'error' : open && child?.pending && !child.page ? 'loading' : undefined,
        errorMessage: initialError ? (initialError === 'folderLimit' ? folderLimit : folderReadFailed) : undefined,
        retry: initialError ? initialError !== 'folderLimit' : undefined,
        ignored: entry.ignored === 'ignored',
        selected: entry.path === selected,
        unavailable:
          entry.kind === 'symlink' ? unavailableSymlink : entry.kind === 'other' ? unavailableEntry : undefined,
        change: isFolder
          ? changedFolders.has(entry.path) || undefined
          : entry.kind === 'deleted'
            ? 'deleted'
            : marks.get(entry.path)
      })
      if (open && child?.page) visit(entry.path, depth + 1)
    })
    if (tail) listing(path, depth, siblings, siblings, tail)
  }
  visit('', 0)
  return rows.length ? { kind: 'ready', rows } : { kind: 'empty' }
}
