import { useEffect, useRef } from 'react'
import type { VisibleWorkspaceFiles, WorkspaceFilesSource } from './workspace-files-source'

export function useWorkspaceFiles(
  source: WorkspaceFilesSource | undefined,
  target: VisibleWorkspaceFiles | undefined,
  selected: string
) {
  const last = useRef<VisibleWorkspaceFiles>(undefined)
  const { sessionId, kind } = target ?? {}
  const { path, line, endLine, reveal, deleted } = target?.kind === 'file' ? target : {}
  useEffect(() => {
    const visible = !sessionId
      ? undefined
      : kind === 'files'
        ? ({ kind, sessionId } as const)
        : kind === 'file' && path
          ? ({ kind, sessionId, path, line, endLine, reveal, deleted } as const)
          : undefined
    const previous = last.current
    if (visible && previous?.sessionId !== visible.sessionId) {
      // Initial activation already loads an uncached target. Reopening a cached one refreshes it.
      if (
        visible.kind === 'files'
          ? source?.tree(visible.sessionId).folders.get('')?.page
          : source?.file(visible.sessionId, visible.path)?.result
      )
        source?.invalidateSession(visible.sessionId)
    }
    source?.setVisible(visible)
    last.current = visible
  }, [source, sessionId, kind, path, line, endLine, reveal, deleted])
  useEffect(() => {
    const focus = () => {
      source?.invalidateSession(selected)
    }
    window.addEventListener('focus', focus)
    return () => {
      window.removeEventListener('focus', focus)
    }
  }, [source, selected])
  useEffect(() => () => source?.setVisible(), [source])
}
