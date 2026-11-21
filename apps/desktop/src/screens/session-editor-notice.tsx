import { useSyncExternalStore } from 'react'
import type { EditorSource } from '@/app-source/editor-source'
import { EditorAttemptNotice } from '@/components/attachments/attachment-details'
import { editorName, editorTarget } from '@/components/attachments/editor-attempt-wording'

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
  const target = editorTarget(attempt.displayPath ?? path, line, column)
  return <EditorAttemptNotice view={{ ...attempt, target, editor: editorName(attempt.editor) }} onRetry={onRetry} />
}
