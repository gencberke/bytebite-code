import { useSyncExternalStore } from 'react'
import type { EditorOrigin, EditorSource } from '@/app-source/editor-source'
import { EditorAttemptNotice } from '@/components/attachments/attachment-details'
import { editorName, editorTarget } from '@/components/attachments/editor-attempt-wording'

/**
 * Feedback for the Session that owns the request, where it was made: beside the composer for the
 * conversation, above the file in the side panel for the viewer's Open in editor.
 */
export function SessionEditorNotice({
  source,
  sessionId,
  origin = 'conversation',
  filePath,
  onRetry
}: {
  source: EditorSource
  sessionId: string
  origin?: EditorOrigin
  /** In the side panel, only the request for the file shown. */
  filePath?: string
  onRetry(): void
}) {
  const attempt = useSyncExternalStore(source.subscribe, () => source.read(sessionId))
  if (!attempt || (attempt.origin ?? 'conversation') !== origin) return null
  if (filePath !== undefined && attempt.target.path !== filePath) return null
  const { path, line, column } = attempt.target
  const target = editorTarget(attempt.displayPath ?? path, line, column)
  return <EditorAttemptNotice view={{ ...attempt, target, editor: editorName(attempt.editor) }} onRetry={onRetry} />
}
