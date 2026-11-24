import type { WorkspaceFilesSource } from '@/app-source/workspace-files-source'
import type { WorkspaceChangesState } from '@/app-source/workspace-changes-source'
import type { FileTreeRowView, FileTreeState, FileChangeMark } from '@/components/files-panel/files-view'
import {
  folderLimit,
  folderReadFailed,
  loadingFiles,
  loadMore,
  pageReadFailed,
  retry,
  staleFolder,
  unavailableEntry,
  unavailableSymlink,
  unavailableWorkspace
} from '@/components/files-panel/files-wording'

export function workspaceTreeView(
  { folders, expanded, selected, unavailable }: ReturnType<WorkspaceFilesSource['tree']>,
  changes?: WorkspaceChangesState
): FileTreeState {
  const root = folders.get('')
  if (!root?.page) {
    if (unavailable && !root?.pending) return { kind: 'error', message: unavailableWorkspace }
    if (root?.error)
      return {
        kind: 'error',
        message:
          root.error === 'workspaceUnavailable'
            ? unavailableWorkspace
            : root.error === 'folderLimit'
              ? folderLimit
              : folderReadFailed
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
  const visit = (path: string, depth: number) => {
    const folder = folders.get(path)
    const entries = folder?.page?.entries ?? []
    const hasAction = Boolean(folder?.error || folder?.page?.nextCursor || (folder?.pending && !entries.length))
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
        position: index + 1,
        siblings: entries.length + Number(hasAction),
        children: initialError ? 'error' : open && child?.pending && !child.page ? 'loading' : undefined,
        errorMessage: initialError ? (initialError === 'folderLimit' ? folderLimit : folderReadFailed) : undefined,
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
    if (hasAction) {
      const failed = folder?.error
      const pending = folder?.pending
      const name = pending
        ? loadingFiles
        : failed
          ? `${folder.retryMore ? pageReadFailed : staleFolder} ${retry}`
          : loadMore
      rows.push({
        id: `\0${path}`,
        kind: 'file',
        name,
        depth,
        position: entries.length + 1,
        siblings: entries.length + 1,
        unavailable: pending ? loadingFiles : undefined,
        action: { folder: path, kind: failed ? 'retry' : 'more' }
      })
    }
  }
  visit('', 0)
  return rows.length ? { kind: 'ready', rows } : { kind: 'empty' }
}
