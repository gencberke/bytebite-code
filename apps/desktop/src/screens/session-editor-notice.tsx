import { useSyncExternalStore } from 'react'
import type { EditorSource } from '@/app-source/editor-source'
import { EditorAttemptNotice } from '@/components/attachments/attachment-details'

/** Keep feedback beside the composer for the Session that owns the request. */
export function SessionEditorNotice({
  source,
  sessionId,
  onRetry
}: {
  source: EditorSource
  sessionId: string
  onRetry(): void
}) {
  const attempt = useSyncExternalStore(source.subscribe, () => source.read(sessionId))
  if (!attempt) return null
  const { path, line, column } = attempt.target
  const target = `${attempt.displayPath ?? path}${line === undefined ? '' : `:${line}`}${column === undefined ? '' : `:${column}`}`
  const editor =
    attempt.editor === 'vscode'
      ? 'VS Code'
      : attempt.editor === 'cursor'
        ? 'Cursor'
        : attempt.editor === 'system'
          ? 'System editor'
          : undefined
  return <EditorAttemptNotice view={{ ...attempt, target, editor }} onRetry={onRetry} />
}
